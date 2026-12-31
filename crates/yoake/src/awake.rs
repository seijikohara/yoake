//! The state of the app: the session, the rules, and what keeps the Mac awake.

use std::{any::Any, rc::Rc, time::Duration};

use futures_channel::mpsc;
use gpui_kit::{App, Context, Entity, EventEmitter, Global, Task};
use jiff::{
    SignedDuration, Timestamp,
    civil::{Date, Time},
};
use yoake_core::{
    Afterwards, Condition, EndReason, Entry, Event, Explanation, Keeper, Objection, Observation,
    Place, Power, Process, Record, Request, Rule, RunningApp, Screen, Session, StartRequest, State,
    Unfinished, Until, UntilRequest, explain, suggestions,
};
use yoake_macos::{Error, SleepTimers};

use crate::{
    settings::{self, Settings},
    system::{IconLoader, System},
};

/// The time between two observations while the panel is open.
const PANEL_INTERVAL: Duration = Duration::from_secs(2);
/// The time between two observations while the app waits for a process.
const PROCESS_INTERVAL: Duration = Duration::from_secs(3);
/// The time between two observations while the app measures the load or looks for
/// a command. Each observation needs energy.
const LOAD_INTERVAL: Duration = Duration::from_secs(10);
/// The time between two observations while an app matters. macOS reports the
/// start and the end of most apps, but not of an app without an icon in the Dock.
/// Its list can also still contain the app when it reports the end.
const APP_INTERVAL: Duration = MINUTE;
const MINUTE: Duration = Duration::from_secs(60);
/// The time until the app repeats a request that macOS rejected.
const RETRY_INTERVAL: Duration = MINUTE;
/// The time after which the app saves the unfinished work again. After a crash, the end
/// in the history is at most one interval too early.
const SAVE_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// The largest difference between the timer and the clock for [`SAVE_INTERVAL`].
const SAVE_TOLERANCE: Duration = Duration::from_secs(1);
/// The time in which the user can cancel the sleep after a session.
pub const SLEEP_DELAY: Duration = Duration::from_secs(15);
/// The longest delay of the timer for the sleep. After a longer time, the Mac
/// slept during the countdown and the user opened it.
const SLEEP_TOLERANCE: SignedDuration = SignedDuration::from_secs(5);

/// The global access to the state.
struct Shared(Entity<Awake>);

impl Global for Shared {}

/// Something that the user must know.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    /// A session ended without a command of the user.
    Ended(Record),
    /// The battery guard allows the Mac to sleep.
    HeldBack(Objection),
    /// The Mac sleeps after [`SLEEP_DELAY`].
    SleepsSoon,
    /// The Mac does not sleep after [`Self::SleepsSoon`].
    SleepCanceled,
    /// macOS rejected a request of the app. The notice appears once until macOS
    /// accepts a request or the user tries again.
    Rejected(Error),
}

impl EventEmitter<Notice> for Awake {}

/// A request to macOS that keeps the Mac awake until the app drops the value.
struct Block {
    screen: Screen,
    /// The text that `pmset -g assertions` shows.
    reason: String,
    _request: Box<dyn Any>,
}

/// Decides whether the Mac stays awake, and tells macOS.
pub struct Awake {
    keeper: Keeper,
    system: Box<dyn System>,
    block: Option<Block>,
    last: Observation,
    explanations: Vec<Explanation>,
    sleep_timers: SleepTimers,
    history: Vec<Entry>,
    /// The saved work of the app.
    unfinished: Option<Unfinished>,
    /// The session that ended with the last run of the app, and the last time of that
    /// run. The user can continue the session.
    interrupted: Option<(Session, Timestamp)>,
    is_panel_open: bool,
    /// The reason why macOS does not follow the current demand. An earlier request
    /// can still keep the Mac awake.
    rejection: Option<Error>,
    timer: Option<Task<()>>,
    /// The sleep after a session, and its planned time.
    sleep: Option<(Timestamp, Task<()>)>,
}

impl Awake {
    /// Creates the state. `last_run` is the work that the app could not finish before
    /// it ended.
    pub fn new(
        mut system: Box<dyn System>,
        history: Vec<Entry>,
        last_run: Option<Unfinished>,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = cx.global::<Settings>();
        let keeper = Keeper::new(settings.rules.clone(), settings.guard);
        cx.observe_global::<Settings>(|this, cx| {
            let settings = cx.global::<Settings>();
            this.keeper.set_guard(settings.guard);
            this.keeper.set_rules(settings.rules.clone());
            this.refresh(cx);
        })
        .detach();
        let last = observe(&mut *system);
        let mut this = Self {
            keeper,
            system,
            block: None,
            last,
            explanations: Vec::new(),
            sleep_timers: SleepTimers::default(),
            history,
            unfinished: last_run,
            interrupted: None,
            is_panel_open: false,
            rejection: None,
            timer: None,
            sleep: None,
        };
        if let Some(last_run) = &this.unfinished {
            let session = last_run.session.clone();
            this.interrupted = session.map(|session| (session, last_run.seen_at));
            // The last run can end between the save of the history and the removal of
            // its unfinished work.
            let mut entries = last_run.entries();
            entries.retain(|entry| !this.history.iter().any(|saved| saved.is_same_period(entry)));
            this.remember(entries);
        }
        cx.on_app_quit(|this, _| {
            this.save_unfinished(true);
            async {}
        })
        .detach();
        this.follow_changes(cx);
        this.refresh(cx);
        this
    }

    /// Observes the Mac again after each change that macOS reports.
    fn follow_changes(&self, cx: &Context<Self>) {
        let (sender, mut changes) = mpsc::unbounded();
        // macOS calls the function outside the updates of GPUI.
        self.system.follow_changes(Rc::new(move || {
            // The receiver exists until the app quits.
            let _ = sender.unbounded_send(());
        }));
        cx.spawn(async move |this, cx| {
            while changes.recv().await.is_ok() {
                // One event of the Mac can cause several reports.
                while changes.try_recv().is_ok() {}
                if this.update(cx, Self::refresh).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Makes the state available to all windows.
    pub fn share(entity: Entity<Self>, cx: &mut App) {
        cx.set_global(Shared(entity));
    }

    /// Returns the shared state.
    pub fn shared(cx: &App) -> Entity<Self> {
        cx.global::<Shared>().0.clone()
    }

    pub fn state(&self) -> &State {
        self.keeper.state()
    }

    pub fn session(&self) -> Option<&Session> {
        self.state().session.as_ref()
    }

    /// Returns whether macOS keeps the Mac awake now for a session or a rule.
    pub const fn is_awake(&self) -> bool {
        self.block.is_some()
    }

    /// Returns why macOS does not follow a session or a rule. While
    /// [`Self::is_awake`] is true, this concerns only the displays.
    pub const fn rejection(&self) -> Option<&Error> {
        self.rejection.as_ref()
    }

    /// Asks macOS again to keep the Mac awake.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        // The user needs an answer to each command.
        self.rejection = None;
        self.refresh(cx);
    }

    /// Returns the state of the Mac at the last observation.
    pub const fn observation(&self) -> &Observation {
        &self.last
    }

    pub const fn power(&self) -> Power {
        self.last.power
    }

    /// Returns why the battery guard allows the Mac to sleep, also if nothing
    /// keeps the Mac awake.
    pub fn objection(&self) -> Option<Objection> {
        self.keeper.objection()
    }

    /// Returns the commands that the user can wait for, the newest first.
    pub fn suggestions(&self) -> Vec<&Process> {
        suggestions(&self.last.processes)
    }

    /// Returns the apps that the user can select, with the apps in the Dock first.
    pub fn visible_apps(&self) -> Vec<RunningApp> {
        let apps = self.last.apps.iter();
        let mut apps: Vec<_> = apps
            .filter(|running| running.place != Place::Background)
            .cloned()
            .collect();
        // The order in each place stays alphabetical.
        apps.sort_by_key(|running| running.place);
        apps
    }

    /// Returns the other programs that keep the Mac awake. The list is current
    /// only while the panel is open.
    pub fn explanations(&self) -> &[Explanation] {
        &self.explanations
    }

    /// Returns the ended sessions and the ended periods of rules, the newest first.
    pub fn history(&self) -> &[Entry] {
        &self.history
    }

    /// Returns the session of the last run that the user can continue.
    pub fn interrupted(&self) -> Option<&Session> {
        self.interrupted.as_ref().map(|(session, _)| session)
    }

    /// Returns when macOS lets the Mac sleep. The value is current only while
    /// the panel is open.
    pub const fn sleep_timers(&self) -> SleepTimers {
        self.sleep_timers
    }

    /// Returns the function that draws the icons of apps on this Mac.
    pub fn icon_loader(&self) -> IconLoader {
        self.system.icon_loader()
    }

    /// Returns the remaining time of a session with a planned end.
    pub fn remaining(&self) -> Option<SignedDuration> {
        match self.session()?.until {
            Until::Time(end) => Some(end.duration_since(self.last.now.timestamp())),
            _ => None,
        }
    }

    /// Returns the elapsed part of a session with a planned end, from 0 to 1.
    pub fn progress(&self) -> Option<f32> {
        let session = self.session()?;
        let Until::Time(end) = session.until else {
            return None;
        };
        let total = end.duration_since(session.started_at).as_secs_f32();
        let elapsed = self.last.now.timestamp().duration_since(session.started_at);
        Some((elapsed.as_secs_f32() / total.max(1.)).clamp(0., 1.))
    }

    /// Returns the active rules.
    pub fn active_rules(&self, cx: &App) -> Vec<Rule> {
        let rules = &cx.global::<Settings>().rules;
        let active = &self.state().active_rules;
        rules
            .iter()
            .filter(|rule| active.contains(&rule.id))
            .cloned()
            .collect()
    }

    /// Starts a session with the settings of the user.
    pub fn start(&mut self, until: Until, cx: &mut Context<Self>) {
        let settings = cx.global::<Settings>();
        let (screen, afterwards) = (settings.screen, settings.afterwards);
        self.start_with(until, None, screen, afterwards, cx);
    }

    /// Starts a session that ends after some minutes. `None` has no end.
    pub fn start_for(&mut self, minutes: Option<u32>, cx: &mut Context<Self>) {
        let length = minutes.map(|minutes| SignedDuration::from_mins(minutes.into()));
        let until = length.map_or(Until::Stopped, |length| {
            Until::Time(self.system.now().timestamp() + length)
        });
        let settings = cx.global::<Settings>();
        let (screen, afterwards) = (settings.screen, settings.afterwards);
        self.start_with(until, length, screen, afterwards, cx);
    }

    /// Starts a session that ends the next time a clock shows `time`.
    pub fn start_until(&mut self, time: Time, cx: &mut Context<Self>) {
        if let Some(end) = next_time(&self.system.now(), time) {
            self.start(Until::Time(end), cx);
        }
    }

    /// Continues the session of the last run until its original end.
    pub fn continue_session(&mut self, cx: &mut Context<Self>) {
        self.limit_interrupted();
        let Some((session, _)) = self.interrupted.take() else {
            return;
        };
        let length = match session.until {
            Until::Time(end) if session.deadline.is_some() => {
                Some(end.duration_since(self.system.now().timestamp()))
            }
            _ => None,
        };
        let Session {
            until,
            screen,
            afterwards,
            ..
        } = session;
        self.start_with(until, length, screen, afterwards, cx);
    }

    /// Moves the end of the interrupted session if the clock went back since the last
    /// run. A session with a length must not become longer.
    fn limit_interrupted(&mut self) {
        let now = self.system.now().timestamp();
        if let Some((session, seen_at)) = &mut self.interrupted
            && session.deadline.is_some()
            && let Until::Time(end) = &mut session.until
            && now < *seen_at
        {
            *end -= seen_at.duration_since(now);
            *seen_at = now;
        }
    }

    /// Starts a session. `length` is `None` if the user did not select a length.
    fn start_with(
        &mut self,
        until: Until,
        length: Option<SignedDuration>,
        screen: Screen,
        afterwards: Afterwards,
        cx: &mut Context<Self>,
    ) {
        self.cancel_sleep(cx);
        self.interrupted = None;
        let replaced = self.keeper.start(Session {
            until,
            screen,
            afterwards,
            started_at: self.system.now().timestamp(),
            deadline: length.map(|length| self.system.uptime() + length),
            sleeps: Vec::new(),
        });
        self.remember(replaced.map(Entry::Session));
        self.retry(cx);
    }

    /// Adds time to a session with a planned end.
    pub fn add_minutes(&mut self, minutes: u32, cx: &mut Context<Self>) {
        self.keeper
            .change_session(|session| session.extend(SignedDuration::from_mins(minutes.into())));
        self.refresh(cx);
    }

    /// Changes what happens with the displays, now and in new sessions.
    pub fn set_screen(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.keeper
            .change_session(|session| session.screen = screen);
        settings::change(cx, |settings| settings.screen = screen);
        self.refresh(cx);
    }

    /// Changes what happens after this session and after new sessions.
    pub fn set_afterwards(&mut self, afterwards: Afterwards, cx: &mut Context<Self>) {
        self.keeper
            .change_session(|session| session.afterwards = afterwards);
        settings::change(cx, |settings| settings.afterwards = afterwards);
        self.refresh(cx);
    }

    /// Allows the Mac to sleep.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.cancel_sleep(cx);
        let record = self.keeper.stop(self.system.now().timestamp());
        self.remember(record.map(Entry::Session));
        self.refresh(cx);
    }

    /// Stops the session and the rules, or starts the session of the shortcut.
    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.is_awake() {
            self.stop(cx);
        } else {
            let minutes = cx.global::<Settings>().quick_minutes;
            self.start_for(minutes, cx);
        }
    }

    /// Runs the command of another program.
    ///
    /// Returns a message for the user if the command has no effect.
    pub fn handle_request(
        &mut self,
        request: Request,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let StartRequest {
            until,
            screen,
            afterwards,
        } = match request {
            Request::Stop => {
                self.stop(cx);
                return Ok(());
            }
            Request::Start(request) => request,
        };
        let now = self.system.now();
        let length = match until {
            UntilRequest::For(length) => Some(length),
            _ => None,
        };
        let until = match until {
            UntilRequest::Stopped => Until::Stopped,
            UntilRequest::For(length) => Until::Time(now.timestamp() + length),
            UntilRequest::Clock(time) => Until::Time(
                next_time(&now, time)
                    .ok_or_else(|| format!("The time {time} does not exist. Use another time"))?,
            ),
            UntilRequest::Process(number) => {
                let processes = self.system.processes();
                let process = processes
                    .iter()
                    .find(|process| process.id.number == number)
                    .ok_or_else(|| {
                        format!(
                            "You have no process with the number {number}. \
                             Use the number of a running process of your account"
                        )
                    })?;
                Until::ProcessEnds {
                    id: process.id,
                    name: process.title(),
                }
            }
            UntilRequest::App(identifier) => {
                let app = self
                    .system
                    .apps()
                    .into_iter()
                    .map(|running| running.app)
                    .find(|app| app.identifier == identifier)
                    .ok_or_else(|| format!("The app {identifier} does not run. Open it first"))?;
                Until::AppQuits(app)
            }
            UntilRequest::Quiet(minutes) => Until::Quiet { minutes },
        };
        let screen = screen.unwrap_or(cx.global::<Settings>().screen);
        self.start_with(until, length, screen, afterwards, cx);
        Ok(())
    }

    /// Updates the lists more often while the user looks at them.
    pub fn set_panel_open(&mut self, is_open: bool, cx: &mut Context<Self>) {
        self.is_panel_open = is_open;
        if is_open {
            // The function starts a program, so it is too slow for a timer.
            self.sleep_timers = self.system.sleep_timers();
        }
        self.refresh(cx);
    }

    /// Cancels the sleep that follows a session.
    pub fn cancel_sleep(&mut self, cx: &mut Context<Self>) {
        if self.sleep.take().is_some() {
            cx.emit(Notice::SleepCanceled);
            cx.notify();
        }
    }

    /// Cancels the sleep if the Mac slept during the countdown. The user opened
    /// the Mac a moment ago and needs it.
    fn cancel_late_sleep(&mut self, cx: &mut Context<Self>) {
        let now = self.system.now().timestamp();
        let is_late = self
            .sleep
            .as_ref()
            .is_some_and(|(planned, _)| now.duration_since(*planned) > SLEEP_TOLERANCE);
        if is_late {
            self.cancel_sleep(cx);
        }
    }

    /// Returns whether the Mac sleeps in some seconds.
    pub const fn sleeps_soon(&self) -> bool {
        self.sleep.is_some()
    }

    pub fn clear_history(&mut self, cx: &mut Context<Self>) {
        settings::clear_history(&mut self.history);
        cx.notify();
    }

    /// Reads the state of the Mac and applies the decision.
    ///
    /// The timer calls this function, and macOS calls it after a change.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.cancel_late_sleep(cx);
        self.last = observe(&mut *self.system);
        for event in self.keeper.observe(&self.last) {
            match event {
                Event::SessionEnded(record) => self.on_end(record, cx),
                Event::HeldBack(objection) => cx.emit(Notice::HeldBack(objection)),
                Event::RuleStarted(_) | Event::RuleEnded(_) => {}
            }
        }
        let ended_rules = self.keeper.take_ended_rules();
        self.remember(ended_rules.into_iter().map(Entry::Rule));
        self.limit_interrupted();
        self.interrupted
            .take_if(|(session, _)| !self.last.can_reach(&session.until));
        self.save_unfinished(false);
        self.apply(cx);
        if self.is_panel_open {
            let own_process = std::process::id().cast_signed();
            self.explanations = explain(&self.system.assertions(), own_process);
        }
        self.schedule(cx);
        cx.notify();
    }

    fn on_end(&mut self, record: Record, cx: &mut Context<Self>) {
        let sleeps = record.afterwards == Afterwards::Sleep;
        if sleeps {
            cx.emit(Notice::SleepsSoon);
        } else if !matches!(record.reason, EndReason::Battery(_)) {
            // The battery guard has its own notice.
            cx.emit(Notice::Ended(record.clone()));
        }
        self.remember(Some(Entry::Session(record)));
        if sleeps {
            let planned = self.last.now.timestamp() + SLEEP_DELAY;
            let task = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SLEEP_DELAY).await;
                let _ = this.update(cx, Self::sleep);
            });
            self.sleep = Some((planned, task));
        }
    }

    /// Lets the Mac sleep at the end of the countdown.
    fn sleep(&mut self, cx: &mut Context<Self>) {
        self.cancel_late_sleep(cx);
        if self.sleep.take().is_none() {
            return;
        }
        if let Err(error) = self.system.sleep_now() {
            cx.emit(Notice::SleepCanceled);
            cx.emit(Notice::Rejected(error));
        }
        cx.notify();
    }

    fn remember(&mut self, entries: impl IntoIterator<Item = Entry>) {
        for entry in entries {
            settings::add_to_history(&mut self.history, entry);
        }
    }

    /// Saves what keeps the Mac awake, because the app can end at any time. Without a
    /// change, the app saves only an old value again, unless `is_last` is true.
    fn save_unfinished(&mut self, is_last: bool) {
        let now = self.system.now().timestamp();
        let unfinished = self.keeper.unfinished(now);
        let is_saved = match (&self.unfinished, &unfinished) {
            (Some(saved), Some(current)) => {
                let is_old = time_to_save(saved, now) <= SAVE_TOLERANCE;
                saved.has_same_work(current) && !is_old && !is_last
            }
            (saved, current) => saved.is_none() && current.is_none(),
        };
        if !is_saved {
            settings::save_unfinished(unfinished.as_ref());
            self.unfinished = unfinished;
        }
    }

    /// Tells macOS whether the Mac must stay awake.
    fn apply(&mut self, cx: &mut Context<Self>) {
        let Some(screen) = self.state().demand else {
            self.block = None;
            self.rejection = None;
            return;
        };
        let reason = self.reason(cx);
        let block = self.block.as_ref().filter(|block| block.screen == screen);
        let has_same_screen = block.is_some();
        if block.is_some_and(|block| block.reason == reason) {
            self.rejection = None;
            return;
        }
        // The new request starts before the old one ends, so the Mac has no
        // chance to sleep between them. After an error, the old one continues.
        match self.system.keep_awake(screen, &reason) {
            Ok(request) => {
                self.block = Some(Block {
                    screen,
                    reason,
                    _request: request,
                });
                self.rejection = None;
            }
            Err(error) if has_same_screen => {
                // Only the text of the old request is wrong.
                log::warn!("{error}");
                self.rejection = None;
            }
            Err(error) => {
                if self.rejection.is_none() {
                    cx.emit(Notice::Rejected(error.clone()));
                }
                self.rejection = Some(error);
            }
        }
    }

    /// Returns the text that `pmset -g assertions` shows.
    fn reason(&self, cx: &App) -> String {
        let session = self.session().map(|session| describe(&session.until));
        let rules = self.active_rules(cx);
        session
            .or_else(|| rules.first().map(|rule| rule.condition.description()))
            .unwrap_or_default()
    }

    fn schedule(&mut self, cx: &mut Context<Self>) {
        let rules = &cx.global::<Settings>().rules;
        let wait = next_observation(self.state(), rules, &self.last, self.is_panel_open);
        let retry = self.rejection.is_some().then_some(RETRY_INTERVAL);
        let now = self.system.now().timestamp();
        let save = self
            .unfinished
            .as_ref()
            .map(|saved| time_to_save(saved, now));
        let wait = wait.into_iter().chain(retry).chain(save).min();
        self.timer = wait.map(|wait| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, Self::refresh);
            })
        });
    }
}

/// Returns the time until the app saves the unfinished work again.
fn time_to_save(saved: &Unfinished, now: Timestamp) -> Duration {
    // The clock can show an earlier time after a correction.
    let age = now.duration_since(saved.seen_at).unsigned_abs();
    SAVE_INTERVAL.saturating_sub(age)
}

/// Describes the end of a session, such as "Until cargo build ends".
pub fn describe(until: &Until) -> String {
    match until {
        Until::Stopped => "Until you stop it".to_owned(),
        Until::Time(end) => {
            let end = end.to_zoned_datetime(jiff::tz::TimeZone::system());
            format!("Until {}", yoake_core::clock(&end))
        }
        Until::ProcessEnds { name, .. } => format!("Until {name} ends"),
        Until::AppQuits(app) => format!("Until {} quits", app.name),
        Until::Quiet { minutes } => {
            format!("Until this Mac has had little work for {minutes} min")
        }
    }
}

/// Describes the rules, such as "While Xcode runs, and 1 more". Without a rule,
/// the function returns `None`.
pub fn describe_rules(rules: &[Rule]) -> Option<String> {
    let (first, others) = rules.split_first()?;
    let first = first.condition.description();
    Some(match others.len() {
        0 => first,
        count => format!("{first}, and {count} more"),
    })
}

/// Returns the message about a session that ended without a command of the user.
pub fn end_message(awake: &Awake, record: &Record, cx: &App) -> String {
    let fact = match &record.until {
        Until::Stopped => "Your session ended".to_owned(),
        Until::Time(end) => {
            let end = end.to_zoned_datetime(jiff::tz::TimeZone::system());
            format!("Your session ended at {}", yoake_core::clock(&end))
        }
        Until::ProcessEnds { name, .. } => format!("{name} ended"),
        Until::AppQuits(app) => format!("{} quit", app.name),
        Until::Quiet { minutes } => format!("This Mac had little work for {minutes} min"),
    };
    let rules = describe_rules(&awake.active_rules(cx)).filter(|_| awake.is_awake());
    match rules {
        Some(rules) => format!("{fact}. A rule still keeps this Mac awake: {rules}"),
        None => format!("{fact}. This Mac can sleep again"),
    }
}

/// Describes a period in the history, such as "Until cargo build ends".
pub fn describe_entry(entry: &Entry) -> String {
    match entry {
        Entry::Session(record) => describe(&record.until),
        Entry::Rule(record) => record.condition.description(),
    }
}

/// Describes why a session or the period of a rule ended.
pub const fn describe_end(reason: EndReason) -> &'static str {
    match reason {
        EndReason::Completed => "completed",
        EndReason::Stopped => "stopped",
        EndReason::Replaced => "replaced by another session",
        EndReason::Battery(_) => "ended to protect the battery",
        EndReason::Quit => "ended with Yoake",
        EndReason::Slept => "interrupted by sleep",
    }
}

/// Describes why the battery guard allows the Mac to sleep, such as "the charge
/// is below 20%".
pub fn describe_objection(objection: Objection) -> String {
    match objection {
        Objection::LowCharge(limit) => format!("the charge is below {limit}%"),
        Objection::LowPowerMode => "the low power mode is on".to_owned(),
        Objection::NoAdapter => "the power adapter is not connected".to_owned(),
    }
}

fn observe(system: &mut dyn System) -> Observation {
    Observation {
        now: system.now(),
        uptime: system.uptime(),
        sleep_time: system.sleep_time(),
        power: system.power(),
        processes: system.processes(),
        apps: system.apps(),
        external_displays: system.external_displays(),
        load: system.load(),
    }
}

/// Returns the next point in time at which a clock shows `time`.
///
/// A time that the clock skips at the change to the summer time is later by the
/// length of the change.
pub fn next_time(now: &jiff::ZonedDateTime, time: Time) -> Option<Timestamp> {
    let on = |day: Date| {
        day.to_datetime(time)
            .to_zoned_datetime(now.time_zone().clone())
            .ok()
    };
    let today = on(now.date())?;
    let next = if today > *now {
        today
    } else {
        // The clock can skip the time today, but not tomorrow.
        on(now.date().tomorrow().ok()?)?
    };
    Some(next.timestamp())
}

/// Returns the time until the next observation. `None` means that macOS reports
/// every change that is important now, so the app needs no energy.
fn next_observation(
    state: &State,
    rules: &[Rule],
    last: &Observation,
    is_panel_open: bool,
) -> Option<Duration> {
    let session = state.session.as_ref().and_then(|session| {
        match &session.until {
            Until::Time(end) => {
                // The remaining time in the menu bar changes every minute.
                let remaining = end.duration_since(last.now.timestamp()).unsigned_abs();
                let part = Duration::from_nanos(
                    u64::try_from(remaining.as_nanos() % MINUTE.as_nanos()).unwrap_or(0),
                );
                Some(if part.is_zero() { MINUTE } else { part })
            }
            Until::ProcessEnds { .. } => Some(PROCESS_INTERVAL),
            Until::Quiet { .. } => Some(LOAD_INTERVAL),
            Until::AppQuits(_) => Some(APP_INTERVAL),
            Until::Stopped => None,
        }
    });
    let rules = rules
        .iter()
        .filter(|rule| rule.is_enabled)
        .filter_map(|rule| match rule.condition {
            Condition::CommandRuns(_) | Condition::Busy { .. } => Some(LOAD_INTERVAL),
            Condition::Schedule(_) => Some(MINUTE),
            Condition::AppRuns(_) => Some(APP_INTERVAL),
            Condition::PowerAdapter | Condition::ExternalDisplay => None,
        });
    let panel = is_panel_open.then_some(PANEL_INTERVAL);
    rules.chain(session).chain(panel).min()
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext};
    use yoake_core::{BatteryGuard, PowerSource};

    use super::*;
    use crate::fixtures::{self, FakeMac};

    /// Creates the app state on a Mac without other programs.
    fn open(settings: Settings, cx: &mut TestAppContext) -> (FakeMac, Entity<Awake>) {
        let mac = FakeMac::new();
        let awake = cx.update(|cx| {
            cx.set_global(settings);
            mac.awake(cx)
        });
        (mac, awake)
    }

    fn notices(awake: &Entity<Awake>, cx: &mut TestAppContext) -> gpui_kit::Entity<Vec<Notice>> {
        cx.update(|cx| {
            let notices = cx.new(|_| Vec::new());
            let target = notices.clone();
            cx.subscribe(awake, move |_, notice: &Notice, cx| {
                target.update(cx, |list, _| list.push(notice.clone()));
            })
            .detach();
            notices
        })
    }

    #[gpui_kit::test]
    fn the_mac_stays_awake_only_during_a_session(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        assert!(mac.0.borrow().requests.is_empty());
        awake.update(cx, |awake, cx| awake.start_for(Some(60), cx));
        assert_eq!(mac.0.borrow().requests, [Screen::MayTurnOff]);
        awake.update(cx, |awake, cx| awake.set_screen(Screen::StaysOn, cx));
        assert_eq!(mac.0.borrow().requests, [Screen::StaysOn]);
        awake.update(cx, Awake::stop);
        assert!(mac.0.borrow().requests.is_empty());
    }

    #[gpui_kit::test]
    fn a_session_ends_at_its_time(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        let notices = notices(&awake, cx);
        awake.update(cx, |awake, cx| awake.start_for(Some(30), cx));
        awake.read_with(cx, |awake, _| {
            assert_eq!(awake.remaining(), Some(SignedDuration::from_mins(30)));
            assert_eq!(awake.progress(), Some(0.));
        });
        mac.advance(SignedDuration::from_mins(31));
        // The timer of the app also observes the Mac again.
        cx.executor().advance_clock(MINUTE);
        cx.run_until_parked();
        assert!(mac.0.borrow().requests.is_empty());
        cx.read(|cx| {
            assert!(matches!(notices.read(cx)[..], [Notice::Ended(_)]));
            let history = awake.read(cx).history();
            assert_eq!(history[0].reason(), EndReason::Completed);
        });
    }

    #[gpui_kit::test]
    fn a_change_of_the_clock_does_not_change_the_length(cx: &mut TestAppContext) {
        let starts: [fn(&mut Awake, &mut Context<Awake>); 2] = [
            |awake, cx| awake.start_for(Some(30), cx),
            |awake, cx| {
                let request = Request::from_url("yoake://start?for=30m").unwrap();
                awake.handle_request(request, cx).unwrap();
            },
        ];
        for start in starts {
            let (mac, awake) = open(Settings::default(), cx);
            awake.update(cx, start);
            mac.change_clock(SignedDuration::from_hours(-1));
            for minutes in 1..=30 {
                assert!(awake.read_with(cx, |awake, _| awake.is_awake()));
                mac.advance(SignedDuration::from_mins(1));
                cx.executor().advance_clock(MINUTE);
                cx.run_until_parked();
                awake.read_with(cx, |awake, _| {
                    let rest = SignedDuration::from_mins(30 - minutes);
                    let expected = (minutes < 30).then_some(rest);
                    assert_eq!(awake.remaining(), expected);
                });
            }
            assert!(!awake.read_with(cx, |awake, _| awake.is_awake()));
        }
    }

    #[gpui_kit::test]
    fn the_user_can_cancel_the_sleep_after_the_work(cx: &mut TestAppContext) {
        let settings = Settings {
            afterwards: Afterwards::Sleep,
            ..Settings::default()
        };
        let (mac, awake) = open(settings, cx);
        for is_canceled in [true, false] {
            let process = fixtures::processes().pop().unwrap();
            mac.0.borrow_mut().processes = vec![process.clone()];
            awake.update(cx, |awake, cx| {
                awake.start(
                    Until::ProcessEnds {
                        id: process.id,
                        name: process.title(),
                    },
                    cx,
                );
            });
            mac.0.borrow_mut().processes.clear();
            cx.executor().advance_clock(PROCESS_INTERVAL);
            cx.run_until_parked();
            assert!(awake.read_with(cx, |awake, _| awake.sleeps_soon()));
            assert_eq!(mac.0.borrow().sleeps, 0);
            if is_canceled {
                awake.update(cx, Awake::cancel_sleep);
            }
            cx.executor().advance_clock(SLEEP_DELAY);
            cx.run_until_parked();
            assert_eq!(mac.0.borrow().sleeps, usize::from(!is_canceled));
        }
    }

    /// Starts a session that ends with the first command, and lets the Mac sleep
    /// after it.
    fn wait_for_command(mac: &FakeMac, awake: &Entity<Awake>, cx: &mut TestAppContext) {
        let process = fixtures::processes().pop().unwrap();
        mac.0.borrow_mut().processes = vec![process.clone()];
        awake.update(cx, |awake, cx| {
            let until = Until::ProcessEnds {
                id: process.id,
                name: process.title(),
            };
            awake.start_with(until, None, Screen::MayTurnOff, Afterwards::Sleep, cx);
        });
    }

    fn end_command(mac: &FakeMac, cx: &mut TestAppContext) {
        mac.0.borrow_mut().processes.clear();
        cx.executor().advance_clock(PROCESS_INTERVAL);
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_canceled_sleep_removes_its_notice(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        let commands: [fn(&mut Awake, &mut Context<Awake>); 3] =
            [Awake::cancel_sleep, Awake::stop, |awake, cx| {
                awake.start_for(None, cx);
            }];
        for command in commands {
            let notices = notices(&awake, cx);
            wait_for_command(&mac, &awake, cx);
            end_command(&mac, cx);
            awake.update(cx, command);
            // A second command has no notice to remove.
            awake.update(cx, Awake::cancel_sleep);
            cx.read(|cx| {
                assert_eq!(
                    notices.read(cx)[..],
                    [Notice::SleepsSoon, Notice::SleepCanceled]
                );
            });
        }
        cx.executor().advance_clock(SLEEP_DELAY);
        cx.run_until_parked();
        assert_eq!(mac.0.borrow().sleeps, 0);
    }

    #[gpui_kit::test]
    fn the_mac_stays_awake_after_the_user_opens_it(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        let end = fixtures::in_minutes(30);
        awake.update(cx, |awake, cx| {
            awake.start_with(
                Until::Time(end),
                None,
                Screen::MayTurnOff,
                Afterwards::Sleep,
                cx,
            );
        });
        mac.sleep_for(SignedDuration::from_hours(8));
        cx.run_until_parked();
        awake.read_with(cx, |awake, _| {
            assert!(!awake.is_awake());
            assert!(!awake.sleeps_soon());
        });

        // The user closes the Mac during the countdown.
        wait_for_command(&mac, &awake, cx);
        end_command(&mac, cx);
        assert!(awake.read_with(cx, |awake, _| awake.sleeps_soon()));
        let notices = notices(&awake, cx);
        mac.sleep_for(SignedDuration::from_hours(8));
        cx.run_until_parked();
        assert!(!awake.read_with(cx, |awake, _| awake.sleeps_soon()));
        cx.read(|cx| assert_eq!(notices.read(cx)[..], [Notice::SleepCanceled]));

        // The countdown can end before macOS reports the end of the sleep.
        wait_for_command(&mac, &awake, cx);
        end_command(&mac, cx);
        mac.advance(SignedDuration::from_hours(8));
        cx.executor().advance_clock(SLEEP_DELAY);
        cx.run_until_parked();
        assert_eq!(mac.0.borrow().sleeps, 0);
    }

    fn display_rule() -> Rule {
        Rule {
            id: 1,
            condition: Condition::ExternalDisplay,
            screen: Screen::StaysOn,
            is_enabled: true,
        }
    }

    #[gpui_kit::test]
    fn a_rule_follows_the_displays_immediately(cx: &mut TestAppContext) {
        let settings = Settings {
            rules: vec![display_rule()],
            ..Settings::default()
        };
        let (mac, _) = open(settings, cx);
        // The clock does not advance, so no timer observes the Mac.
        for (count, requests) in [(0, &[] as &[Screen]), (1, &[Screen::StaysOn]), (0, &[])] {
            mac.connect_displays(count);
            cx.run_until_parked();
            assert_eq!(mac.0.borrow().requests, requests, "{count} displays");
        }
    }

    #[gpui_kit::test]
    fn the_history_contains_the_period_of_a_rule(cx: &mut TestAppContext) {
        let settings = Settings {
            rules: vec![display_rule()],
            ..Settings::default()
        };
        let (mac, awake) = open(settings, cx);
        let count = fixtures::history().len();
        assert!(awake.read_with(cx, |awake, _| awake.is_awake()));
        mac.advance(SignedDuration::from_mins(20));
        mac.connect_displays(0);
        cx.run_until_parked();
        awake.read_with(cx, |awake, _| {
            assert_eq!(awake.history().len(), count + 1);
            let entry = &awake.history()[0];
            let description = describe_entry(entry);
            assert_eq!(description, "While an external display is connected");
            assert_eq!(entry.reason(), EndReason::Completed);
            let length = entry.ended_at().duration_since(entry.started_at());
            assert_eq!(length, SignedDuration::from_mins(20));
        });
    }

    #[gpui_kit::test]
    fn the_history_does_not_count_the_sleep_of_the_mac(cx: &mut TestAppContext) {
        let settings = Settings {
            rules: vec![display_rule()],
            ..Settings::default()
        };
        let (mac, awake) = open(settings, cx);
        awake.update(cx, Awake::clear_history);
        awake.update(cx, |awake, cx| awake.start_for(None, cx));
        let started_at = mac.now().timestamp();
        mac.advance(SignedDuration::from_mins(20));
        // macOS reports a change before each sleep and after it.
        mac.report_change();
        cx.run_until_parked();
        mac.sleep_for(SignedDuration::from_hours(8));
        cx.run_until_parked();
        assert!(awake.read_with(cx, |awake, _| awake.is_awake()));
        mac.advance(SignedDuration::from_mins(10));
        mac.connect_displays(0);
        cx.run_until_parked();
        awake.update(cx, Awake::stop);
        awake.read_with(cx, |awake, _| {
            let entries = awake.history().iter();
            let entries: Vec<_> = entries
                .map(|entry| {
                    let length = entry.ended_at().duration_since(entry.started_at());
                    (describe_end(entry.reason()), length.as_mins())
                })
                .collect();
            let expected = [
                ("stopped", 8 * 60 + 30),
                ("completed", 10),
                ("interrupted by sleep", 20),
            ];
            assert_eq!(entries, expected);
            let total = yoake_core::time_awake(awake.history(), started_at, mac.now().timestamp());
            assert_eq!(total, SignedDuration::from_mins(30));
        });
    }

    #[gpui_kit::test]
    fn an_app_without_an_icon_still_runs(cx: &mut TestAppContext) {
        let app = fixtures::apps().remove(1).app;
        let rule = Rule {
            condition: Condition::AppRuns(app.clone()),
            ..display_rule()
        };
        let by_rule = Settings {
            rules: vec![rule],
            ..Settings::default()
        };
        for (settings, has_session) in [(by_rule, false), (Settings::default(), true)] {
            let (mac, awake) = open(settings, cx);
            if has_session {
                let until = Until::AppQuits(app.clone());
                awake.update(cx, |awake, cx| awake.start(until, cx));
            }
            let is_visible = |awake: &Awake| {
                let mut apps = awake.visible_apps().into_iter();
                apps.any(|running| running.app == app)
            };
            assert!(awake.read_with(cx, |awake, _| is_visible(awake)));
            mac.0.borrow_mut().apps[1].place = Place::Background;
            // macOS can report the end of the app before it updates its list.
            mac.report_change();
            cx.run_until_parked();
            awake.read_with(cx, |awake, _| {
                assert!(awake.is_awake());
                assert!(!is_visible(awake));
            });

            // No report follows.
            mac.0.borrow_mut().apps.remove(1);
            cx.executor().advance_clock(APP_INTERVAL);
            cx.run_until_parked();
            assert!(!awake.read_with(cx, |awake, _| awake.is_awake()));
        }
    }

    #[gpui_kit::test]
    fn the_apps_in_the_menu_bar_follow_the_apps_in_the_dock(cx: &mut TestAppContext) {
        let (_, awake) = open(Settings::default(), cx);
        let names = awake.read_with(cx, |awake, _| {
            let apps = awake.visible_apps().into_iter();
            apps.map(|running| running.app.name).collect::<Vec<_>>()
        });
        assert_eq!(names, ["Final Cut Pro", "Safari", "Xcode", "Beacon"]);
    }

    #[gpui_kit::test]
    fn a_rejected_request_does_not_count_as_awake(cx: &mut TestAppContext) {
        let by_rule = Settings {
            rules: vec![display_rule()],
            ..Settings::default()
        };
        for (settings, has_session) in [(by_rule, false), (Settings::default(), true)] {
            let (mac, awake) = open(Settings::default(), cx);
            let notices = notices(&awake, cx);
            mac.0.borrow_mut().rejects_requests = true;
            cx.update(|cx| cx.set_global(settings));
            if has_session {
                awake.update(cx, |awake, cx| awake.start_for(None, cx));
            }
            awake.update(cx, Awake::refresh);
            assert!(awake.read_with(cx, |awake, _| !awake.is_awake()));
            let rejection = awake.read_with(cx, |awake, _| awake.rejection().cloned());
            let rejection = Notice::Rejected(rejection.expect("macOS rejects the request"));
            let expect = |count: usize, cx: &mut TestAppContext| {
                cx.read(|cx| assert_eq!(*notices.read(cx), vec![rejection.clone(); count]));
            };
            expect(1, cx);
            // A command of the user has an answer each time.
            awake.update(cx, Awake::retry);
            expect(2, cx);

            // The app tries again without a command.
            mac.0.borrow_mut().rejects_requests = false;
            cx.executor().advance_clock(RETRY_INTERVAL);
            cx.run_until_parked();
            awake.read_with(cx, |awake, _| {
                assert!(awake.is_awake());
                assert_eq!(awake.rejection(), None);
                assert_eq!(awake.session().is_some(), has_session);
            });
            assert_eq!(mac.0.borrow().requests.len(), 1);
            expect(2, cx);
        }
    }

    #[gpui_kit::test]
    fn the_request_names_the_current_reason(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        let reasons = || mac.0.borrow().reasons.clone();
        awake.update(cx, |awake, cx| awake.start_for(Some(30), cx));
        assert_eq!(reasons(), ["Until 23:18"]);
        awake.update(cx, |awake, cx| awake.add_minutes(30, cx));
        assert_eq!(reasons(), ["Until 23:48"]);
        awake.update(cx, |awake, cx| awake.start_for(None, cx));
        assert_eq!(reasons(), ["Until you stop it"]);

        // The old request has the same effect, so the user need not know.
        let notices = notices(&awake, cx);
        mac.0.borrow_mut().rejects_requests = true;
        awake.update(cx, |awake, cx| awake.start_for(Some(30), cx));
        assert_eq!(reasons(), ["Until you stop it"]);
        assert!(awake.read_with(cx, |awake, _| awake.is_awake()));
        cx.read(|cx| assert_eq!(notices.read(cx)[..], []));
    }

    #[gpui_kit::test]
    fn a_rejected_change_keeps_the_earlier_request(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        let notices = notices(&awake, cx);
        awake.update(cx, |awake, cx| awake.start_for(None, cx));
        mac.0.borrow_mut().rejects_requests = true;
        awake.update(cx, |awake, cx| awake.set_screen(Screen::StaysOn, cx));
        assert_eq!(mac.0.borrow().requests, [Screen::MayTurnOff]);
        awake.read_with(cx, |awake, _| {
            assert!(awake.is_awake());
            assert!(awake.rejection().is_some());
        });
        cx.read(|cx| assert!(matches!(notices.read(cx)[..], [Notice::Rejected(_)])));

        mac.0.borrow_mut().rejects_requests = false;
        cx.executor().advance_clock(RETRY_INTERVAL);
        cx.run_until_parked();
        assert_eq!(mac.0.borrow().requests, [Screen::StaysOn]);
        assert!(awake.read_with(cx, |awake, _| awake.rejection().is_none()));
        awake.update(cx, Awake::stop);
        assert!(mac.0.borrow().requests.is_empty());
    }

    #[gpui_kit::test]
    fn stop_ends_a_rejected_session(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        mac.0.borrow_mut().rejects_requests = true;
        awake.update(cx, |awake, cx| {
            awake.start_for(None, cx);
            awake.stop(cx);
            assert_eq!(awake.rejection(), None);
            assert!(awake.session().is_none());
            assert!(awake.timer.is_none());
        });
    }

    #[gpui_kit::test]
    fn the_user_learns_that_macos_rejected_the_sleep(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        wait_for_command(&mac, &awake, cx);
        end_command(&mac, cx);
        let notices = notices(&awake, cx);
        mac.0.borrow_mut().rejects_requests = true;
        cx.executor().advance_clock(SLEEP_DELAY);
        cx.run_until_parked();
        cx.read(|cx| {
            assert!(matches!(
                notices.read(cx)[..],
                [Notice::SleepCanceled, Notice::Rejected(Error::Sleep(_))]
            ));
        });
    }

    #[gpui_kit::test]
    fn the_message_about_the_end_is_a_fact(cx: &mut TestAppContext) {
        let app = fixtures::apps().remove(1).app;
        let ends = [
            (Until::Stopped, "Your session ended"),
            (
                Until::Time(fixtures::in_minutes(42)),
                "Your session ended at 23:30",
            ),
            (fixtures::sessions().remove(0).until, "npm run build ended"),
            (Until::AppQuits(app), "Safari quit"),
            (
                Until::Quiet { minutes: 10 },
                "This Mac had little work for 10 min",
            ),
        ];
        let (mac, awake) = open(Settings::default(), cx);
        let message = |until: &Until, cx: &mut TestAppContext| {
            let record = Record {
                until: until.clone(),
                ..fixtures::sessions().remove(0)
            };
            awake.read_with(cx, |awake, cx| end_message(awake, &record, cx))
        };
        for (until, fact) in &ends {
            let expected = format!("{fact}. This Mac can sleep again");
            assert_eq!(message(until, cx), expected);
        }

        let mut rules = vec![display_rule()];
        let set_rules = |rules: &[Rule], cx: &mut TestAppContext| {
            let rules = rules.to_vec();
            cx.update(|cx| cx.global_mut::<Settings>().rules = rules);
        };
        set_rules(&rules, cx);
        assert_eq!(
            message(&ends[2].0, cx),
            "npm run build ended. A rule still keeps this Mac awake: \
             While an external display is connected"
        );
        rules.push(Rule {
            id: 2,
            condition: Condition::PowerAdapter,
            ..display_rule()
        });
        set_rules(&rules, cx);
        assert_eq!(
            message(&ends[2].0, cx),
            "npm run build ended. A rule still keeps this Mac awake: \
             While an external display is connected, and 1 more"
        );
        // The rules have no effect while the guard objects.
        mac.0.borrow_mut().power = Power {
            source: PowerSource::Battery,
            charge: Some(5),
            is_low_power_mode: false,
        };
        awake.update(cx, Awake::refresh);
        assert_eq!(
            message(&ends[2].0, cx),
            "npm run build ended. This Mac can sleep again"
        );
    }

    #[gpui_kit::test]
    fn the_battery_guard_reports_its_objection_once(cx: &mut TestAppContext) {
        let settings = Settings {
            guard: BatteryGuard {
                needs_adapter: true,
                ..BatteryGuard::default()
            },
            ..Settings::default()
        };
        let (mac, awake) = open(settings, cx);
        let notices = notices(&awake, cx);
        awake.update(cx, |awake, cx| awake.start_for(None, cx));
        mac.0.borrow_mut().power.source = PowerSource::Battery;
        awake.update(cx, Awake::refresh);
        awake.update(cx, Awake::refresh);
        assert!(mac.0.borrow().requests.is_empty());
        cx.read(|cx| {
            assert_eq!(
                notices.read(cx)[..],
                [Notice::HeldBack(Objection::NoAdapter)]
            );
        });
    }

    #[gpui_kit::test]
    fn a_command_of_another_program_names_an_existing_process(cx: &mut TestAppContext) {
        let (_, awake) = open(Settings::default(), cx);
        let request = |url| Request::from_url(url).unwrap();
        awake.update(cx, |awake, cx| {
            let missing = request("yoake://start?pid=99999");
            assert!(awake.handle_request(missing, cx).is_err());
            assert!(!awake.is_awake());
            let build = request("yoake://start?pid=611&screen=on");
            awake.handle_request(build, cx).unwrap();
            let session = awake.session().unwrap();
            assert_eq!(session.screen, Screen::StaysOn);
            assert_eq!(describe(&session.until), "Until cargo build ends");
            awake.handle_request(request("yoake://stop"), cx).unwrap();
            assert!(!awake.is_awake());
        });
    }

    #[gpui_kit::test]
    fn the_app_needs_no_timer_while_macos_reports_all_changes(cx: &mut TestAppContext) {
        let mut settings = Settings::default();
        let (_, awake) = open(settings.clone(), cx);
        assert!(awake.read_with(cx, |awake, _| awake.timer.is_none()));
        settings.add_rule(Rule {
            id: 0,
            condition: Condition::CommandRuns("cargo".to_owned()),
            screen: Screen::MayTurnOff,
            is_enabled: true,
        });
        cx.update(|cx| cx.set_global(settings));
        assert!(awake.read_with(cx, |awake, _| awake.timer.is_some()));
        assert!(awake.read_with(cx, |awake, _| awake.is_awake()));
    }

    #[test]
    fn a_time_of_the_past_is_on_the_next_day() {
        let now = fixtures::now();
        let hours = |time| {
            let end = next_time(&now, time).unwrap();
            end.duration_since(now.timestamp()).as_hours()
        };
        assert_eq!(hours(jiff::civil::time(23, 48, 0, 0)), 1);
        assert_eq!(hours(jiff::civil::time(21, 48, 0, 0)), 23);
    }

    #[test]
    fn a_time_that_the_clock_skips_moves_only_on_that_day() {
        let next = |now: &str| {
            let now: jiff::ZonedDateTime = now.parse().unwrap();
            let end = next_time(&now, jiff::civil::time(2, 30, 0, 0)).unwrap();
            let end = end.to_zoned_datetime(now.time_zone().clone());
            end.datetime().to_string()
        };
        assert_eq!(
            next("2026-03-08T01:00[America/New_York]"),
            "2026-03-08T03:30:00"
        );
        assert_eq!(
            next("2026-03-08T04:00[America/New_York]"),
            "2026-03-09T02:30:00"
        );
    }

    /// Ends the app without a chance to save, and starts it again after some time.
    fn restart(
        mac: &FakeMac,
        awake: Entity<Awake>,
        pause: SignedDuration,
        cx: &mut TestAppContext,
    ) -> Entity<Awake> {
        let last_run = awake.read_with(cx, |awake, _| awake.unfinished.clone());
        drop(awake);
        mac.advance(pause);
        // The time since the start of the Mac begins again.
        mac.0.borrow_mut().uptime = SignedDuration::from_mins(1);
        cx.update(|cx| mac.awake_after(last_run, cx))
    }

    fn interrupted(awake: &Entity<Awake>, cx: &TestAppContext) -> Option<String> {
        awake.read_with(cx, |awake, _| {
            awake.interrupted().map(|session| describe(&session.until))
        })
    }

    #[gpui_kit::test]
    fn the_user_can_continue_a_session_after_a_restart(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        awake.update(cx, |awake, cx| {
            let until = Until::Time(mac.now().timestamp() + SignedDuration::from_mins(60));
            let length = Some(SignedDuration::from_mins(60));
            awake.start_with(until, length, Screen::StaysOn, Afterwards::Sleep, cx);
        });
        let session = awake.read_with(cx, |awake, _| awake.session().cloned().unwrap());

        let awake = restart(&mac, awake, SignedDuration::from_mins(20), cx);
        assert!(!awake.read_with(cx, |awake, _| awake.is_awake()));
        assert!(mac.0.borrow().requests.is_empty());
        assert_eq!(interrupted(&awake, cx), Some(describe(&session.until)));
        awake.update(cx, Awake::continue_session);
        assert_eq!(interrupted(&awake, cx), None);
        awake.read_with(cx, |awake, _| {
            let continued = awake.session().unwrap();
            assert_eq!(continued.until, session.until);
            assert_eq!(continued.screen, Screen::StaysOn);
            assert_eq!(continued.afterwards, Afterwards::Sleep);
            assert_eq!(awake.remaining(), Some(SignedDuration::from_mins(40)));
        });
        // The length stays the same after a change of the clock.
        mac.change_clock(SignedDuration::from_hours(-1));
        awake.update(cx, Awake::refresh);
        awake.read_with(cx, |awake, _| {
            assert_eq!(awake.remaining(), Some(SignedDuration::from_mins(40)));
        });
    }

    #[gpui_kit::test]
    fn the_app_offers_only_a_session_that_can_reach_its_end(cx: &mut TestAppContext) {
        let process = fixtures::processes().pop().unwrap();
        let wait_for_process = Until::ProcessEnds {
            id: process.id,
            name: process.title(),
        };
        let quits = Until::AppQuits(fixtures::apps()[0].app.clone());
        let pause = SignedDuration::from_mins(20);
        for (until, is_offered) in [
            (wait_for_process, true),
            (quits, true),
            (Until::Time(fixtures::now().timestamp() + pause), false),
            (Until::Stopped, false),
            (Until::Quiet { minutes: 10 }, false),
        ] {
            let (mac, awake) = open(Settings::default(), cx);
            awake.update(cx, |awake, cx| awake.start(until.clone(), cx));
            let awake = restart(&mac, awake, pause, cx);
            let expected = is_offered.then(|| describe(&until));
            assert_eq!(interrupted(&awake, cx), expected, "{until:?}");

            // The offer ends with the program, and does not return.
            let state = mac.0.borrow().clone();
            mac.0.borrow_mut().processes.clear();
            mac.0.borrow_mut().apps.clear();
            awake.update(cx, Awake::refresh);
            mac.0.replace(state);
            awake.update(cx, Awake::refresh);
            assert_eq!(interrupted(&awake, cx), None);
        }
    }

    #[gpui_kit::test]
    fn another_session_replaces_the_offer(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        awake.update(cx, |awake, cx| awake.start_for(Some(60), cx));
        let awake = restart(&mac, awake, SignedDuration::from_mins(1), cx);
        assert!(interrupted(&awake, cx).is_some());
        awake.update(cx, |awake, cx| awake.start_for(None, cx));
        assert_eq!(interrupted(&awake, cx), None);
        awake.update(cx, Awake::stop);
        assert_eq!(interrupted(&awake, cx), None);
        // The user stopped the session, so the next start offers nothing.
        let awake = restart(&mac, awake, SignedDuration::from_mins(1), cx);
        assert_eq!(interrupted(&awake, cx), None);
    }

    #[gpui_kit::test]
    fn the_history_contains_the_work_that_ended_with_the_app(cx: &mut TestAppContext) {
        let rule = Rule {
            id: 1,
            condition: Condition::ExternalDisplay,
            screen: Screen::MayTurnOff,
            is_enabled: true,
        };
        let settings = Settings {
            rules: vec![rule],
            ..Settings::default()
        };
        let (mac, awake) = open(settings, cx);
        awake.update(cx, |awake, cx| awake.start_for(None, cx));
        let started_at = mac.now().timestamp();
        // No event of the Mac occurs, so only the timer saves the time.
        for _ in 0..3 {
            mac.advance(SignedDuration::from_mins(5));
            cx.executor().advance_clock(SAVE_INTERVAL);
            cx.run_until_parked();
        }
        mac.advance(SignedDuration::from_mins(4));

        let awake = restart(&mac, awake, SignedDuration::from_hours(1), cx);
        awake.read_with(cx, |awake, _| {
            let history = awake.history();
            assert_eq!(history.len(), fixtures::history().len() + 2);
            for entry in &history[..2] {
                assert_eq!(entry.reason(), EndReason::Quit);
                assert_eq!(entry.started_at(), started_at);
                let length = entry.ended_at().duration_since(started_at);
                assert_eq!(length, SignedDuration::from_mins(15));
            }
            assert!(matches!(history[1], Entry::Session(_)));
        });
        // The work of the last run appears once.
        let awake = restart(&mac, awake, SignedDuration::from_mins(1), cx);
        let sessions = awake.read_with(cx, |awake, _| {
            let is_new = |entry: &&Entry| {
                matches!(entry, Entry::Session(_)) && entry.reason() == EndReason::Quit
            };
            awake.history().iter().filter(is_new).count()
        });
        assert_eq!(sessions, 0);
    }

    /// Returns the time of the saved work.
    fn seen_at(awake: &Entity<Awake>, cx: &TestAppContext) -> Option<Timestamp> {
        awake.read_with(cx, |awake, _| {
            let unfinished = awake.unfinished.as_ref();
            unfinished.map(|unfinished| unfinished.seen_at)
        })
    }

    #[gpui_kit::test]
    fn the_app_saves_the_time_when_it_quits(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        assert_eq!(seen_at(&awake, cx), None);
        awake.update(cx, |awake, cx| awake.start_for(None, cx));
        assert_eq!(seen_at(&awake, cx), Some(mac.now().timestamp()));
        mac.advance(SignedDuration::from_mins(3));
        cx.update(|cx| cx.shutdown());
        assert_eq!(seen_at(&awake, cx), Some(mac.now().timestamp()));
    }

    #[gpui_kit::test]
    fn a_change_of_the_mac_does_not_delay_the_next_save(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        awake.update(cx, |awake, cx| awake.start_for(None, cx));
        let started_at = seen_at(&awake, cx);
        mac.advance(SignedDuration::from_mins(4));
        cx.executor().advance_clock(4 * MINUTE);
        mac.report_change();
        cx.run_until_parked();
        assert_eq!(seen_at(&awake, cx), started_at);
        mac.advance(SignedDuration::from_mins(1));
        cx.executor().advance_clock(MINUTE);
        cx.run_until_parked();
        assert_eq!(seen_at(&awake, cx), Some(mac.now().timestamp()));
    }

    #[gpui_kit::test]
    fn a_continued_session_does_not_become_longer(cx: &mut TestAppContext) {
        let (mac, awake) = open(Settings::default(), cx);
        awake.update(cx, |awake, cx| awake.start_for(Some(30), cx));
        // The clock was wrong, and macOS corrects it while the app does not run.
        mac.change_clock(SignedDuration::from_hours(-1));
        let awake = restart(&mac, awake, SignedDuration::ZERO, cx);
        let end = mac.now().timestamp() + SignedDuration::from_mins(30);
        let expected = describe(&Until::Time(end));
        assert_eq!(interrupted(&awake, cx), Some(expected));
        // The user sees the correction also after the start of the app.
        mac.change_clock(SignedDuration::from_hours(-1));
        awake.update(cx, Awake::continue_session);
        awake.read_with(cx, |awake, _| {
            assert_eq!(awake.remaining(), Some(SignedDuration::from_mins(30)));
            let session = awake.session().unwrap();
            assert_eq!(session.started_at, mac.now().timestamp());
        });
    }

    #[gpui_kit::test]
    fn the_work_of_the_last_run_appears_once(cx: &mut TestAppContext) {
        let settings = Settings {
            rules: vec![
                display_rule(),
                Rule {
                    id: 2,
                    condition: Condition::PowerAdapter,
                    ..display_rule()
                },
            ],
            ..Settings::default()
        };
        let (mac, awake) = open(settings, cx);
        awake.update(cx, |awake, cx| awake.start_for(None, cx));
        let last_run = awake.read_with(cx, |awake, _| awake.unfinished.clone().unwrap());
        // The app ended after it wrote the history, and before it removed the work.
        let mut history = fixtures::history();
        history.splice(0..0, last_run.entries());
        let count = history.len();
        let system = Box::new(mac.clone());
        let awake = cx.new(|cx| Awake::new(system, history, Some(last_run), cx));
        awake.read_with(cx, |awake, _| assert_eq!(awake.history().len(), count));
    }
}
