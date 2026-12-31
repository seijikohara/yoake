//! The decision whether the Mac stays awake.

use std::{collections::HashMap, mem};

use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};

use crate::{
    Afterwards, App, BatteryGuard, Condition, Load, Objection, Power, Process, ProcessId, Rule,
    RuleRecord, RunningApp, Screen, Session, Sleep, Unfinished, Until, load::RecentLoads,
};

/// The state of the Mac at one point in time.
#[derive(Clone, Debug, PartialEq)]
pub struct Observation {
    /// The time in the time zone of the user.
    pub now: ZonedDateTime,
    /// The time since the start of the Mac, including its sleep. A change of the
    /// clock has no effect on it.
    pub uptime: SignedDuration,
    /// The time that the Mac slept since its start.
    pub sleep_time: SignedDuration,
    /// The power supply.
    pub power: Power,
    /// The processes of the user.
    pub processes: Vec<Process>,
    /// The running apps, also without an icon in the Dock.
    pub apps: Vec<RunningApp>,
    /// The number of external displays.
    pub external_displays: usize,
    /// The load since the last observation with a load.
    pub load: Option<Load>,
}

impl Observation {
    /// Returns whether an end with a known time or with a running program is still
    /// in the future.
    pub fn can_reach(&self, until: &Until) -> bool {
        match until {
            Until::Time(end) => *end > self.now.timestamp(),
            Until::ProcessEnds { id, .. } => self.has_process(*id),
            Until::AppQuits(app) => self.has_app(app),
            Until::Stopped | Until::Quiet { .. } => false,
        }
    }

    fn has_process(&self, id: ProcessId) -> bool {
        self.processes.iter().any(|process| process.id == id)
    }

    /// Returns whether an app runs. The name of the app does not matter, because
    /// it changes with the language.
    pub(crate) fn has_app(&self, app: &App) -> bool {
        self.apps
            .iter()
            .any(|running| running.app.identifier == app.identifier)
    }
}

/// Decides whether the Mac stays awake.
///
/// A session is a command of the user. Rules work without a command. The Mac
/// stays awake while the session or at least one rule needs it, unless the
/// battery guard objects.
#[derive(Clone, Debug, Default)]
pub struct Keeper {
    rules: Vec<Rule>,
    guard: BatteryGuard,
    state: State,
    /// The rules that the user stopped while their condition was true.
    stopped_rules: Vec<u32>,
    /// The power supply in the last observation.
    power: Option<Power>,
    /// The sleep time in the last observation.
    sleep_time: Option<SignedDuration>,
    /// The objections that existed at the start of the session. The guard ignores
    /// the session because of each of them until the objection ends.
    ignored_objections: Vec<Objection>,
    /// Whether [`Event::HeldBack`] reported that the guard objects.
    is_objection_reported: bool,
    quiet_time: QuietTime,
    /// The loads since the start of the session.
    recent_loads: RecentLoads,
    /// How long the load has been below the limit of each rule with
    /// [`Condition::Busy`].
    quiet_times_of_rules: HashMap<u32, QuietTime>,
    /// The rules that keep the Mac awake now.
    working_rules: Vec<WorkingRule>,
    ended_rules: Vec<RuleRecord>,
}

/// A rule that keeps the Mac awake.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkingRule {
    /// The identifier of the rule.
    pub id: u32,
    /// The condition of the rule.
    pub condition: Condition,
    /// The time when the rule became active.
    pub started_at: Timestamp,
}

impl WorkingRule {
    fn end(self, now: Timestamp, reason: EndReason) -> RuleRecord {
        RuleRecord {
            condition: self.condition,
            started_at: self.started_at,
            // The clock can show an earlier time after a correction.
            ended_at: now.max(self.started_at),
            reason,
        }
    }
}

/// The time with a low load after which [`Condition::Busy`] becomes false. Most
/// work has short pauses, for example while it waits for the disk.
const BUSY_PAUSE: SignedDuration = SignedDuration::from_secs(60);
/// The longest time between two observations of a Mac that is awake. The Mac
/// slept during a longer time.
const LONGEST_INTERVAL: SignedDuration = SignedDuration::from_secs(60);
/// The shortest sleep that the history contains. The clocks for the sleep differ by
/// some microseconds without a sleep.
const SHORTEST_SLEEP: SignedDuration = SignedDuration::from_secs(1);
/// The shortest period of a rule before a sleep that the history contains. A closed Mac
/// can work many times for a short time, and each time would remove an older period.
const SHORTEST_PERIOD_BEFORE_SLEEP: SignedDuration = SignedDuration::from_secs(60);

/// Measures how long the load of the Mac has been low.
#[derive(Clone, Debug, Default)]
struct QuietTime {
    /// The time of the last observation.
    observed_at: Option<Timestamp>,
    total: SignedDuration,
}

impl QuietTime {
    /// Returns the time since the last observation, but not the time before `start`.
    /// The time is negative after a change of the clock.
    fn interval(&self, now: Timestamp, start: Timestamp) -> Option<SignedDuration> {
        self.observed_at
            .map(|observed_at| now.duration_since(observed_at.max(start)))
    }

    /// Adds the time since the last observation, but not the time before `start`.
    /// `is_quiet` is `None` if the load is unknown.
    fn observe(&mut self, now: Timestamp, is_quiet: Option<bool>, start: Timestamp) {
        let interval = self.interval(now, start);
        self.observed_at = Some(now);
        match is_quiet {
            Some(false) => self.total = SignedDuration::ZERO,
            // A person opened the Mac after its sleep, and needs it now.
            Some(true) if interval.is_some_and(|interval| interval > LONGEST_INTERVAL) => {
                self.total = SignedDuration::ZERO;
            }
            Some(true) => {
                self.total += interval.unwrap_or_default().max(SignedDuration::ZERO);
            }
            None => {}
        }
    }
}

/// The result of the last observation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// The session of the user.
    pub session: Option<Session>,
    /// The identifiers of the rules whose condition is true, without the rules
    /// that the user stopped.
    pub active_rules: Vec<u32>,
    /// The reason why the Mac can sleep although a session or a rule is active.
    /// The value is `None` while [`Self::demand`] has a value.
    pub objection: Option<Objection>,
    /// What the Mac must do now. `None` allows the Mac to sleep.
    pub demand: Option<Screen>,
}

/// A change that the user should know about.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The session ended.
    SessionEnded(Record),
    /// The condition of a rule became true.
    RuleStarted(u32),
    /// The condition of a rule became false.
    RuleEnded(u32),
    /// The battery guard allows the Mac to sleep from now on. The event appears
    /// once until all objections end, and after each [`Self::SessionEnded`] with
    /// [`EndReason::Battery`].
    HeldBack(Objection),
}

/// A session that ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// The planned end.
    pub until: Until,
    /// The time when the session started.
    pub started_at: Timestamp,
    /// The time when the session ended.
    pub ended_at: Timestamp,
    /// The times in the session in which the Mac slept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sleeps: Vec<Sleep>,
    /// The reason for the end.
    pub reason: EndReason,
    /// What happens after the session. The value is [`Afterwards::Nothing`] if
    /// the session did not reach its planned end, or if the end passed while the
    /// Mac slept.
    pub afterwards: Afterwards,
}

/// The reason why a session ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EndReason {
    /// The session reached its planned end.
    Completed,
    /// The user stopped the session.
    Stopped,
    /// The user started another session.
    Replaced,
    /// The battery guard objected.
    Battery(Objection),
    /// The app ended.
    Quit,
    /// The Mac slept. Only the period of a rule ends for this reason.
    Slept,
}

impl Keeper {
    /// Creates a keeper without a session.
    pub fn new(rules: Vec<Rule>, guard: BatteryGuard) -> Self {
        Self {
            rules,
            guard,
            ..Self::default()
        }
    }

    /// Starts a session. Returns the record of the session that it replaces.
    ///
    /// The battery guard never ends the session because of an objection that
    /// exists already at the start. A new objection ends the session, and also an
    /// objection that ended and appears again.
    pub fn start(&mut self, session: Session) -> Option<Record> {
        let replaced = self.end_session(session.started_at, EndReason::Replaced);
        self.ignored_objections = self.objections();
        self.quiet_time.total = SignedDuration::ZERO;
        self.recent_loads.clear();
        self.state.session = Some(session);
        self.update_demand();
        replaced
    }

    /// Changes the session without a new start time, for example to add time.
    /// Without a session, the function has no effect.
    pub fn change_session(&mut self, change: impl FnOnce(&mut Session)) {
        if let Some(session) = &mut self.state.session {
            change(session);
            self.update_demand();
        }
    }

    /// Allows the Mac to sleep. The function ends the session, and it stops each
    /// active rule until the condition of the rule becomes false.
    pub fn stop(&mut self, now: Timestamp) -> Option<Record> {
        let record = self.end_session(now, EndReason::Stopped);
        self.stopped_rules.append(&mut self.state.active_rules);
        self.update_demand();
        self.update_working_rules(now);
        record
    }

    /// Replaces the rules.
    ///
    /// A rule stays active or stopped only if its condition is the same. The next
    /// observation decides about all other rules.
    pub fn set_rules(&mut self, rules: Vec<Rule>) {
        let previous = mem::replace(&mut self.rules, rules);
        let is_unchanged = |id: &u32| {
            let condition_in = |rules: &[Rule]| {
                rules
                    .iter()
                    .find(|rule| rule.id == *id && rule.is_enabled)
                    .map(|rule| rule.condition.clone())
            };
            let condition = condition_in(&self.rules);
            condition.is_some() && condition == condition_in(&previous)
        };
        self.state.active_rules.retain(is_unchanged);
        self.stopped_rules.retain(is_unchanged);
        self.quiet_times_of_rules.retain(|id, _| is_unchanged(id));
        self.update_demand();
    }

    /// Replaces the battery guard.
    pub fn set_guard(&mut self, guard: BatteryGuard) {
        self.guard = guard;
        self.update_objections();
        self.update_demand();
    }

    /// Updates the state, and returns what changed.
    pub fn observe(&mut self, observation: &Observation) -> Vec<Event> {
        let mut events = Vec::new();
        let now = observation.now.timestamp();
        let is_first = self.power.replace(observation.power).is_none();
        if is_first {
            // Nobody knew the objections at the start of an earlier session.
            self.ignored_objections = self.objections();
        }
        self.update_objections();

        if let Some(session) = &mut self.state.session {
            session.follow_clock(now, observation.uptime);
        }
        self.observe_sleep(observation);
        let last_observation = self.quiet_time.observed_at;
        let end = self.end_of_session(observation);
        if end == Some(EndReason::Completed)
            && let Some(session) = &mut self.state.session
            && ended_during_sleep(session, last_observation, now)
        {
            // The user opened the Mac a moment ago, so it must not sleep again.
            session.afterwards = Afterwards::Nothing;
        }
        let record = end.and_then(|reason| self.end_session(now, reason));
        events.extend(record.map(Event::SessionEnded));
        self.observe_rules(observation, &mut events);
        self.update_demand();
        self.update_working_rules(now);

        let held_back = match end {
            Some(EndReason::Battery(objection)) => Some(objection),
            // The guard can hold rules back before it ends the session.
            _ => self.state.objection.filter(|_| !self.is_objection_reported),
        };
        if let Some(objection) = held_back {
            self.is_objection_reported = true;
            events.push(Event::HeldBack(objection));
        }
        events
    }

    /// Excludes the sleep since the last observation from the session, and ends the
    /// periods of the rules at its start. An active rule then starts another period.
    ///
    /// The app observes the Mac immediately after each sleep, so the sleep ended now.
    fn observe_sleep(&mut self, observation: &Observation) {
        let last = self.sleep_time.replace(observation.sleep_time);
        let Some(length) = last
            .map(|last| observation.sleep_time - last)
            .filter(|length| *length >= SHORTEST_SLEEP)
        else {
            return;
        };
        let now = observation.now.timestamp();
        let sleep = Sleep {
            started_at: now - length,
            ended_at: now,
        };
        if let Some(session) = &mut self.state.session {
            session.add_sleep(sleep);
        }
        let ended = self.working_rules.drain(..);
        let ended = ended.map(|working| working.end(sleep.started_at, EndReason::Slept));
        self.ended_rules.extend(ended.filter(|record| {
            record.ended_at.duration_since(record.started_at) >= SHORTEST_PERIOD_BEFORE_SLEEP
        }));
    }

    /// Returns what keeps the Mac awake now, or `None` if the app has no work.
    pub fn unfinished(&self, now: Timestamp) -> Option<Unfinished> {
        let has_work = self.state.session.is_some() || !self.working_rules.is_empty();
        has_work.then(|| Unfinished {
            session: self.state.session.clone(),
            rules: self.working_rules.clone(),
            seen_at: now,
        })
    }

    /// Returns the periods of rules that ended since the last call.
    pub fn take_ended_rules(&mut self) -> Vec<RuleRecord> {
        mem::take(&mut self.ended_rules)
    }

    /// Returns the result of the last observation, and of the commands after it.
    pub fn state(&self) -> &State {
        &self.state
    }

    /// Returns why the guard allows the Mac to sleep, also if nothing keeps the
    /// Mac awake. An objection that ends the session is more important than one
    /// that the session ignores.
    pub fn objection(&self) -> Option<Objection> {
        self.objection_to_session()
            .or_else(|| self.objections().first().copied())
    }

    /// Returns the first objection that the session does not ignore.
    fn objection_to_session(&self) -> Option<Objection> {
        self.objections().into_iter().find(|objection| {
            !self
                .ignored_objections
                .iter()
                .any(|ignored| ignored.has_same_setting(*objection))
        })
    }

    /// Returns all current objections of the guard. The list is empty before the
    /// first observation.
    fn objections(&self) -> Vec<Objection> {
        self.power
            .map(|power| self.guard.objections(power))
            .unwrap_or_default()
    }

    /// Lets the guard work normally again after an objection ends.
    fn update_objections(&mut self) {
        let current = self.objections();
        self.is_objection_reported &= !current.is_empty();
        self.ignored_objections
            .retain(|ignored| current.iter().any(|one| one.has_same_setting(*ignored)));
    }

    /// Returns the reason why the session ends now.
    fn end_of_session(&mut self, observation: &Observation) -> Option<EndReason> {
        let now = observation.now.timestamp();
        let Some(session) = &self.state.session else {
            self.quiet_time.observe(now, None, now);
            return None;
        };
        let interval = self.quiet_time.interval(now, session.started_at);
        let is_quiet = observation.load.map(|load| {
            match interval {
                Some(interval) if interval > LONGEST_INTERVAL => self.recent_loads.clear(),
                Some(interval) if interval.is_positive() => self.recent_loads.add(interval, load),
                // The load covers the time before the session.
                _ => {}
            }
            self.recent_loads.average().unwrap_or(load).is_quiet()
        });
        self.quiet_time.observe(now, is_quiet, session.started_at);
        let is_complete = match &session.until {
            Until::Stopped => false,
            Until::Time(end) => now >= *end,
            Until::ProcessEnds { id, .. } => !observation.has_process(*id),
            Until::AppQuits(app) => !observation.has_app(app),
            Until::Quiet { minutes } => {
                self.quiet_time.total >= SignedDuration::from_mins(i64::from(*minutes))
            }
        };
        if is_complete {
            return Some(EndReason::Completed);
        }
        self.objection_to_session().map(EndReason::Battery)
    }

    fn end_session(&mut self, now: Timestamp, reason: EndReason) -> Option<Record> {
        let session = self.state.session.take()?;
        Some(Record {
            until: session.until,
            started_at: session.started_at,
            // The clock can show an earlier time after a correction.
            ended_at: now.max(session.started_at),
            sleeps: session.sleeps,
            reason,
            afterwards: if reason == EndReason::Completed {
                session.afterwards
            } else {
                Afterwards::Nothing
            },
        })
    }

    fn observe_rules(&mut self, observation: &Observation, events: &mut Vec<Event>) {
        let previous = mem::take(&mut self.state.active_rules);
        for rule in self.rules.iter().filter(|rule| rule.is_enabled) {
            let was_active = previous.contains(&rule.id);
            let was_stopped = self.stopped_rules.contains(&rule.id);
            let mut is_met = rule.condition.is_met(observation);
            if matches!(rule.condition, Condition::Busy { .. }) {
                let quiet_time = self.quiet_times_of_rules.entry(rule.id).or_default();
                let is_quiet = observation.load.map(|_| !is_met);
                quiet_time.observe(observation.now.timestamp(), is_quiet, Timestamp::MIN);
                is_met |= (was_active || was_stopped) && quiet_time.total < BUSY_PAUSE;
            }
            if is_met && !was_stopped {
                self.state.active_rules.push(rule.id);
            }
            if !is_met {
                self.stopped_rules.retain(|id| *id != rule.id);
            }
            match (was_active, is_met && !was_stopped) {
                (false, true) => events.push(Event::RuleStarted(rule.id)),
                (true, false) => events.push(Event::RuleEnded(rule.id)),
                _ => {}
            }
        }
    }

    /// Records which rules keep the Mac awake, and which ones lost their effect.
    fn update_working_rules(&mut self, now: Timestamp) {
        let objection = self.objection();
        let state = &self.state;
        let works = |id: u32| objection.is_none() && state.active_rules.contains(&id);
        let is_unchanged = |working: &WorkingRule| {
            self.rules.iter().any(|rule| {
                rule.id == working.id && rule.is_enabled && rule.condition == working.condition
            })
        };
        let ended = self
            .working_rules
            .extract_if(.., |working| !works(working.id) || !is_unchanged(working));
        self.ended_rules.extend(ended.map(|working| {
            let reason = if !is_unchanged(&working) || self.stopped_rules.contains(&working.id) {
                EndReason::Stopped
            } else {
                objection
                    .filter(|_| state.active_rules.contains(&working.id))
                    .map_or(EndReason::Completed, EndReason::Battery)
            };
            working.end(now, reason)
        }));
        for rule in self.rules.iter().filter(|rule| works(rule.id)) {
            if !self
                .working_rules
                .iter()
                .any(|working| working.id == rule.id)
            {
                self.working_rules.push(WorkingRule {
                    id: rule.id,
                    condition: rule.condition.clone(),
                    started_at: now,
                });
            }
        }
    }

    /// Decides what the Mac must do.
    fn update_demand(&mut self) {
        let objection = self.objection();
        let session = self.state.session.as_ref();
        let screen_of_session = session
            .filter(|_| self.objection_to_session().is_none())
            .map(|session| session.screen);
        let screens_of_rules = self
            .rules
            .iter()
            .filter(|rule| objection.is_none() && self.state.active_rules.contains(&rule.id))
            .map(|rule| rule.screen);
        let demand = screens_of_rules.chain(screen_of_session).max();
        let is_active = session.is_some() || !self.state.active_rules.is_empty();
        self.state.objection = objection.filter(|_| is_active && demand.is_none());
        self.state.demand = demand;
    }
}

/// Returns whether the end of a session is so old that the Mac slept after it.
fn ended_during_sleep(
    session: &Session,
    last_observation: Option<Timestamp>,
    now: Timestamp,
) -> bool {
    let earliest_end = match session.until {
        Until::Time(end) => end,
        // The process still ran at the last observation.
        Until::ProcessEnds { .. } => last_observation.map_or(session.started_at, |observed_at| {
            observed_at.max(session.started_at)
        }),
        // The app rarely looks for the end of an app, so the last observation can
        // be old although the Mac was awake. Quiet time never contains sleep.
        Until::Stopped | Until::AppQuits(_) | Until::Quiet { .. } => return false,
    };
    now.duration_since(earliest_end) > LONGEST_INTERVAL
}

#[cfg(test)]
mod tests {
    use jiff::{ToSpan as _, civil::date, tz::TimeZone};

    use super::*;
    use crate::{Place, PowerSource, session::MOST_SLEEPS};

    const RULE: u32 = 7;
    const LOW: Event = Event::HeldBack(Objection::LowCharge(20));

    /// A Mac that the tests change between observations.
    struct Mac {
        keeper: Keeper,
        observation: Observation,
    }

    /// Returns the load of a Mac with ten cores.
    fn load(processors: f32) -> Load {
        Load {
            processors,
            cores: processors * 10.,
            ..Load::default()
        }
    }

    impl Mac {
        fn new(rules: Vec<Rule>) -> Self {
            let now = date(2026, 1, 5).at(12, 0, 0, 0);
            Self {
                keeper: Keeper::new(rules, BatteryGuard::default()),
                observation: Observation {
                    now: now.to_zoned_datetime(TimeZone::UTC).unwrap(),
                    uptime: SignedDuration::from_hours(5),
                    sleep_time: SignedDuration::from_hours(1),
                    power: Power {
                        source: PowerSource::Battery,
                        charge: Some(80),
                        is_low_power_mode: false,
                    },
                    processes: Vec::new(),
                    apps: Vec::new(),
                    external_displays: 0,
                    load: None,
                },
            }
        }

        fn now(&self) -> Timestamp {
            self.observation.now.timestamp()
        }

        fn start(&mut self, until: Until) -> Option<Record> {
            let started_at = self.now();
            self.keeper.start(Session {
                until,
                screen: Screen::MayTurnOff,
                afterwards: Afterwards::Sleep,
                started_at,
                deadline: None,
                sleeps: Vec::new(),
            })
        }

        /// Starts a session that has a length instead of an end.
        fn start_for(&mut self, length: SignedDuration) {
            self.start(Until::Time(self.now() + length));
            let deadline = self.observation.uptime + length;
            self.keeper
                .change_session(|session| session.deadline = Some(deadline));
        }

        /// Changes the clock without the passage of time.
        fn change_clock(&mut self, change: SignedDuration) {
            self.observation.now = &self.observation.now + change;
        }

        fn observe(&mut self) -> Vec<Event> {
            self.keeper.observe(&self.observation)
        }

        /// Observes the Mac after some seconds.
        fn after(&mut self, seconds: i64) -> Vec<Event> {
            self.observation.now = &self.observation.now + seconds.seconds();
            self.observation.uptime += SignedDuration::from_secs(seconds);
            self.observe()
        }

        /// Observes the Mac after it slept for some seconds.
        fn after_sleep(&mut self, seconds: i64) -> Vec<Event> {
            self.observation.sleep_time += SignedDuration::from_secs(seconds);
            self.after(seconds)
        }

        /// Observes the Mac every 5 seconds with the same load. Returns the
        /// seconds until the first event.
        fn seconds_to_end(&mut self, processors: f32, limit: i64) -> Option<i64> {
            const INTERVAL: i64 = 5;
            self.observation.load = Some(load(processors));
            (1..=limit / INTERVAL)
                .find(|_| !self.after(INTERVAL).is_empty())
                .map(|count| count * INTERVAL)
        }

        fn charge(&mut self, percent: u8) -> &mut Self {
            self.observation.power.charge = Some(percent);
            self
        }

        fn displays(&mut self, count: usize) -> &mut Self {
            self.observation.external_displays = count;
            self
        }

        fn stop(&mut self) -> Option<Record> {
            self.keeper.stop(self.now())
        }

        fn demand(&self) -> Option<Screen> {
            self.keeper.state().demand
        }
    }

    fn rule(condition: Condition) -> Rule {
        Rule {
            id: RULE,
            condition,
            screen: Screen::StaysOn,
            is_enabled: true,
        }
    }

    fn display_rule() -> Rule {
        rule(Condition::ExternalDisplay)
    }

    fn app(identifier: &str) -> App {
        App {
            identifier: identifier.to_owned(),
            name: "App".to_owned(),
        }
    }

    fn running(identifier: &str) -> RunningApp {
        RunningApp {
            app: app(identifier),
            place: Place::Dock,
        }
    }

    fn process(number: i32, started_at: i64) -> Process {
        Process {
            id: ProcessId { number, started_at },
            parent: 1,
            name: "make".to_owned(),
            arguments: Vec::new(),
            folder: None,
            is_in_terminal: true,
        }
    }

    /// Returns the reason of the only event, which must be the end of a session.
    fn end(events: &[Event]) -> EndReason {
        let [Event::SessionEnded(record)] = events else {
            panic!("expected the end of the session, but got {events:?}");
        };
        record.reason
    }

    #[test]
    fn a_keeper_without_work_lets_the_mac_sleep() {
        let mut mac = Mac::new(vec![display_rule()]);
        assert_eq!(mac.observe(), []);
        assert_eq!(mac.keeper.state(), &State::default());
    }

    #[test]
    fn the_strongest_demand_wins() {
        let mut mac = Mac::new(vec![display_rule()]);
        mac.start(Until::Stopped);
        assert_eq!(mac.demand(), Some(Screen::MayTurnOff));
        assert_eq!(mac.displays(1).observe(), [Event::RuleStarted(RULE)]);
        assert_eq!(mac.demand(), Some(Screen::StaysOn));
        assert_eq!(mac.displays(0).observe(), [Event::RuleEnded(RULE)]);
        assert_eq!(mac.demand(), Some(Screen::MayTurnOff));
        mac.keeper
            .change_session(|session| session.screen = Screen::StaysOn);
        assert_eq!(mac.demand(), Some(Screen::StaysOn));
    }

    #[test]
    fn a_session_ends_at_its_time() {
        let mut mac = Mac::new(Vec::new());
        let started_at = mac.now();
        let until = Until::Time(started_at + 60.seconds());
        mac.start(until.clone());
        assert_eq!(mac.after(59), []);
        let record = Record {
            until,
            started_at,
            ended_at: started_at + 60.seconds(),
            sleeps: Vec::new(),
            reason: EndReason::Completed,
            afterwards: Afterwards::Sleep,
        };
        assert_eq!(mac.after(1), [Event::SessionEnded(record)]);
        assert_eq!(mac.demand(), None);
        assert_eq!(mac.after(1), [], "the session ends once");
    }

    #[test]
    fn a_session_can_become_longer() {
        let mut mac = Mac::new(Vec::new());
        let end_time = mac.now() + 60.seconds();
        mac.start(Until::Time(end_time));
        mac.keeper
            .change_session(|session| session.until = Until::Time(end_time + 60.seconds()));
        assert_eq!(mac.after(119), []);
        assert_eq!(end(&mac.after(1)), EndReason::Completed);
        mac.keeper.change_session(|_| panic!("no session exists"));
    }

    #[test]
    fn a_change_of_the_clock_does_not_change_the_length_of_a_session() {
        for hours in [-1, 1] {
            let change = SignedDuration::from_hours(hours);
            let mut mac = Mac::new(Vec::new());
            mac.start_for(SignedDuration::from_mins(30));
            assert_eq!(mac.after(600), []);
            mac.change_clock(change);
            assert_eq!(mac.after(60), []);
            mac.keeper
                .change_session(|session| session.extend(SignedDuration::from_mins(10)));
            let session = mac.keeper.state().session.clone().unwrap();
            let rest = SignedDuration::from_mins(29);
            assert_eq!(session.until, Until::Time(mac.now() + rest));

            assert_eq!(mac.after(29 * 60 - 1), []);
            let events = mac.after(1);
            assert_eq!(afterwards(&events), Afterwards::Sleep);
            let [Event::SessionEnded(record)] = &events[..] else {
                unreachable!("the event is the end of a session");
            };
            let length = record.ended_at.duration_since(record.started_at);
            assert_eq!(length, SignedDuration::from_mins(40));
        }
    }

    #[test]
    fn a_session_until_a_time_follows_the_clock() {
        let mut mac = Mac::new(Vec::new());
        mac.start(Until::Time(mac.now() + 1_800.seconds()));
        mac.change_clock(SignedDuration::from_mins(-10));
        assert_eq!(mac.after(1_800), []);
        assert_eq!(end(&mac.after(600)), EndReason::Completed);
    }

    #[test]
    fn a_session_waits_for_one_process() {
        let mut mac = Mac::new(Vec::new());
        mac.observation.processes = vec![process(10, 1), process(11, 1)];
        mac.start(Until::ProcessEnds {
            id: ProcessId {
                number: 10,
                started_at: 1,
            },
            name: "make".to_owned(),
        });
        assert_eq!(mac.observe(), []);
        // Another process uses the number again.
        mac.observation.processes[0] = process(10, 2);
        assert_eq!(end(&mac.observe()), EndReason::Completed);
    }

    #[test]
    fn a_session_waits_for_an_app() {
        let mut mac = Mac::new(Vec::new());
        mac.start(Until::AppQuits(app("a.b")));
        // The name of the app can change with the language.
        mac.observation.apps = vec![running("a.b"), running("a.c")];
        mac.observation.apps[0].app.name = "Other name".to_owned();
        assert_eq!(mac.observe(), []);
        mac.observation.apps[0].place = Place::Background;
        assert_eq!(mac.observe(), [], "the app runs without an icon");
        mac.observation.apps.remove(0);
        assert_eq!(end(&mac.observe()), EndReason::Completed);
    }

    #[test]
    fn a_quiet_session_needs_consecutive_minutes() {
        let mut mac = Mac::new(Vec::new());
        mac.observe();
        mac.start(Until::Quiet { minutes: 2 });
        assert_eq!(mac.seconds_to_end(0.05, 60), None);
        assert_eq!(mac.seconds_to_end(0.2, 60), None);
        // The average of one minute is low again after 40 seconds.
        assert_eq!(mac.seconds_to_end(0., 200), Some(35 + 120));
    }

    /// Observes the Mac every 10 seconds with this network traffic. Returns the
    /// seconds until the first event.
    fn seconds_with_traffic(mac: &mut Mac, network: f64, limit: i64) -> Option<i64> {
        const INTERVAL: i64 = 10;
        mac.observation.load = Some(Load {
            network,
            ..Load::default()
        });
        (1..=limit / INTERVAL)
            .find(|_| !mac.after(INTERVAL).is_empty())
            .map(|count| count * INTERVAL)
    }

    #[test]
    fn a_short_peak_does_not_continue_a_quiet_session() {
        let mut mac = Mac::new(Vec::new());
        mac.observe();
        mac.start(Until::Quiet { minutes: 10 });
        assert_eq!(seconds_with_traffic(&mut mac, 0., 300), None);
        // A program looks for changes on a server.
        assert_eq!(seconds_with_traffic(&mut mac, 411_000., 10), None);
        assert_eq!(seconds_with_traffic(&mut mac, 0., 600), Some(290));
    }

    #[test]
    fn a_download_continues_a_quiet_session() {
        let mut mac = Mac::new(Vec::new());
        mac.observe();
        mac.start(Until::Quiet { minutes: 10 });
        assert_eq!(seconds_with_traffic(&mut mac, 0., 540), None);
        // The traffic has twice the limit for one minute.
        assert_eq!(seconds_with_traffic(&mut mac, 200_000., 60), None);
        // The average of one minute is below the limit after more than 30 seconds.
        assert_eq!(seconds_with_traffic(&mut mac, 0., 900), Some(30 + 600));
    }

    #[test]
    fn work_before_the_session_does_not_count() {
        let mut mac = Mac::new(Vec::new());
        assert_eq!(mac.seconds_to_end(1., 600), None);
        mac.start(Until::Quiet { minutes: 1 });
        // The first load covers the time before the start.
        assert_eq!(mac.observe(), []);
        assert_eq!(mac.seconds_to_end(0., 100), Some(60));
    }

    #[test]
    fn quiet_time_before_the_session_does_not_count() {
        let mut mac = Mac::new(Vec::new());
        assert_eq!(mac.seconds_to_end(0., 600), None);
        // The session starts between two observations.
        mac.observation.now = &mac.observation.now + 30.seconds();
        mac.start(Until::Quiet { minutes: 1 });
        assert_eq!(mac.after(20), []);
        assert_eq!(mac.seconds_to_end(0., 100), Some(40));
    }

    #[test]
    fn sleep_is_not_quiet_time() {
        let mut mac = Mac::new(Vec::new());
        mac.observe();
        mac.start(Until::Quiet { minutes: 2 });
        assert_eq!(mac.seconds_to_end(0., 60), None);
        assert_eq!(mac.after(8 * 3_600), []);
        // The user opened the Mac, so the time starts again.
        assert_eq!(mac.seconds_to_end(0., 200), Some(120));
    }

    /// Returns what happens after the session that ended.
    fn afterwards(events: &[Event]) -> Afterwards {
        assert_eq!(end(events), EndReason::Completed);
        let [Event::SessionEnded(record)] = events else {
            unreachable!("the event is the end of a session");
        };
        record.afterwards
    }

    #[test]
    fn the_mac_does_not_sleep_after_an_end_that_passed_long_ago() {
        for (delay, expected) in [(60, Afterwards::Sleep), (61, Afterwards::Nothing)] {
            let mut mac = Mac::new(Vec::new());
            mac.start(Until::Time(mac.now() + 300.seconds()));
            mac.observe();
            // The Mac slept until some time after the end.
            assert_eq!(afterwards(&mac.after(300 + delay)), expected, "{delay} s");
        }
    }

    #[test]
    fn the_mac_does_not_sleep_after_a_process_that_ended_during_sleep() {
        for (delay, expected) in [(60, Afterwards::Sleep), (61, Afterwards::Nothing)] {
            let mut mac = Mac::new(Vec::new());
            mac.observation.processes = vec![process(10, 1)];
            mac.start(Until::ProcessEnds {
                id: ProcessId {
                    number: 10,
                    started_at: 1,
                },
                name: "make".to_owned(),
            });
            // A long session does not matter while the app observes the Mac.
            for _ in 0..200 {
                assert_eq!(mac.after(3), []);
            }
            // The process continues after a sleep of the Mac.
            assert_eq!(mac.after(8 * 3_600), []);
            mac.observation.processes.clear();
            assert_eq!(afterwards(&mac.after(delay)), expected, "{delay} s");
        }
    }

    #[test]
    fn a_session_of_a_process_ignores_the_time_before_its_start() {
        let mut mac = Mac::new(Vec::new());
        mac.observe();
        mac.observation.now = &mac.observation.now + 3_600.seconds();
        mac.start(Until::ProcessEnds {
            id: ProcessId {
                number: 10,
                started_at: 1,
            },
            name: "make".to_owned(),
        });
        assert_eq!(afterwards(&mac.after(3)), Afterwards::Sleep);
    }

    #[test]
    fn an_unknown_load_changes_nothing() {
        let mut mac = Mac::new(vec![rule(Condition::Busy { percent: 50 })]);
        mac.observation.load = Some(load(0.5));
        assert_eq!(mac.observe(), [Event::RuleStarted(RULE)]);
        mac.observation.load = None;
        assert_eq!(mac.after(5), []);
        assert_eq!(mac.demand(), Some(Screen::StaysOn));
        mac.observation.load = Some(load(0.49));
        assert_eq!(mac.after(55), []);
        mac.observation.load = None;
        assert_eq!(
            mac.after(30),
            [],
            "the time with a low load is not complete"
        );
        mac.observation.load = Some(load(0.49));
        assert_eq!(mac.after(5), [Event::RuleEnded(RULE)]);

        mac.start(Until::Quiet { minutes: 1 });
        assert_eq!(mac.seconds_to_end(0., 55), None);
        mac.observation.load = None;
        assert_eq!(mac.after(30), []);
        assert_eq!(mac.seconds_to_end(0., 60), Some(5));
    }

    #[test]
    fn a_rule_about_the_load_survives_a_short_pause() {
        let mut mac = Mac::new(vec![rule(Condition::Busy { percent: 50 })]);
        assert_eq!(
            mac.seconds_to_end(0.49, 100),
            None,
            "the rule is not active"
        );
        mac.observation.load = Some(load(0.5));
        assert_eq!(mac.after(5), [Event::RuleStarted(RULE)]);
        assert_eq!(mac.seconds_to_end(0.49, 55), None);
        assert_eq!(mac.demand(), Some(Screen::StaysOn));
        assert_eq!(mac.seconds_to_end(0.5, 5), None);
        assert_eq!(mac.seconds_to_end(0.49, 100), Some(60));
        assert_eq!(mac.demand(), None);
    }

    #[test]
    fn a_short_pause_does_not_start_a_stopped_rule_again() {
        let mut mac = Mac::new(vec![rule(Condition::Busy { percent: 50 })]);
        mac.observation.load = Some(load(0.5));
        mac.observe();
        mac.stop();
        assert_eq!(mac.seconds_to_end(0., 55), None);
        assert_eq!(mac.seconds_to_end(0.5, 5), None);
        assert_eq!(mac.demand(), None);
        assert_eq!(mac.seconds_to_end(0., 60), None);
        mac.observation.load = Some(load(0.5));
        assert_eq!(mac.after(5), [Event::RuleStarted(RULE)]);
    }

    #[test]
    fn a_clock_that_goes_back_does_not_break_a_session() {
        let mut mac = Mac::new(Vec::new());
        mac.observe();
        let started_at = mac.now();
        mac.start(Until::Quiet { minutes: 1 });
        mac.observation.load = Some(load(0.));
        mac.change_clock(SignedDuration::from_hours(-1));
        assert_eq!(mac.observe(), []);
        assert_eq!(mac.seconds_to_end(0., 55), None);
        let record = mac.stop().unwrap();
        assert_eq!(
            record.ended_at, started_at,
            "the end is not before the start"
        );
    }

    #[test]
    fn a_new_session_replaces_the_old_one() {
        let mut mac = Mac::new(Vec::new());
        assert_eq!(mac.start(Until::Stopped), None);
        mac.after(10);
        let record = mac.start(Until::Quiet { minutes: 1 }).unwrap();
        assert_eq!(record.until, Until::Stopped);
        assert_eq!(record.reason, EndReason::Replaced);
        assert_eq!(record.afterwards, Afterwards::Nothing);
        assert_eq!(record.ended_at, mac.now());
    }

    #[test]
    fn stop_holds_until_the_condition_was_false() {
        let mut mac = Mac::new(vec![display_rule()]);
        mac.start(Until::Stopped);
        mac.displays(1).observe();
        let record = mac.stop().unwrap();
        assert_eq!(record.reason, EndReason::Stopped);
        assert_eq!(record.afterwards, Afterwards::Nothing);
        assert_eq!(mac.keeper.state(), &State::default());
        assert_eq!(mac.after(5), [], "the condition is still true");
        assert_eq!(mac.demand(), None);

        assert_eq!(mac.displays(0).observe(), []);
        assert_eq!(mac.displays(1).observe(), [Event::RuleStarted(RULE)]);
        assert_eq!(mac.demand(), Some(Screen::StaysOn));
        assert_eq!(mac.stop(), None, "a rule has no record");
    }

    #[test]
    fn the_guard_ends_a_session_once() {
        let mut mac = Mac::new(Vec::new());
        mac.observe();
        mac.start(Until::Stopped);
        let events = mac.charge(19).observe();
        assert_eq!(events.len(), 2);
        let reason = EndReason::Battery(Objection::LowCharge(20));
        assert_eq!(end(&events[..1]), reason);
        assert_eq!(events[1], LOW);
        assert_eq!(mac.keeper.state(), &State::default());
        assert_eq!(mac.after(5), []);
    }

    #[test]
    fn a_session_at_its_end_is_complete_despite_an_objection() {
        let mut mac = Mac::new(Vec::new());
        mac.observe();
        mac.start(Until::Time(mac.now()));
        assert_eq!(end(&mac.charge(19).observe()), EndReason::Completed);
    }

    #[test]
    fn the_guard_holds_a_rule_back() {
        let mut mac = Mac::new(vec![display_rule()]);
        mac.displays(1).observe();
        assert_eq!(mac.charge(19).observe(), [LOW]);
        let state = mac.keeper.state();
        assert_eq!(state.active_rules, [RULE]);
        assert_eq!(state.objection, Some(Objection::LowCharge(20)));
        assert_eq!(state.demand, None);
        assert_eq!(mac.after(5), [], "the event appears once");

        assert_eq!(mac.charge(20).observe(), []);
        assert_eq!(mac.demand(), Some(Screen::StaysOn));
        assert_eq!(mac.charge(19).observe(), [LOW]);
    }

    #[test]
    fn an_objection_without_a_need_is_silent() {
        let mut mac = Mac::new(vec![display_rule()]);
        assert_eq!(mac.charge(19).observe(), []);
        assert_eq!(mac.keeper.state().objection, None);
        let events = mac.displays(1).observe();
        assert_eq!(events, [Event::RuleStarted(RULE), LOW]);
    }

    #[test]
    fn the_guard_respects_a_session_that_started_despite_its_objection() {
        let mut mac = Mac::new(vec![display_rule()]);
        mac.charge(19).displays(1).observe();
        mac.start(Until::Stopped);
        assert_eq!(mac.after(5), []);
        assert_eq!(
            mac.demand(),
            Some(Screen::MayTurnOff),
            "the rule has no effect"
        );
        assert_eq!(mac.keeper.state().objection, None);

        assert_eq!(mac.charge(50).observe(), []);
        let events = mac.charge(19).observe();
        assert_eq!(
            end(&events[..1]),
            EndReason::Battery(Objection::LowCharge(20))
        );
    }

    #[test]
    fn a_session_before_the_first_observation_ignores_the_first_objection() {
        let mut mac = Mac::new(Vec::new());
        mac.start(Until::Stopped);
        assert_eq!(mac.charge(19).observe(), []);
        assert_eq!(mac.demand(), Some(Screen::MayTurnOff));
    }

    #[test]
    fn another_limit_ends_a_session_that_ignores_the_first_one() {
        let ignored = [
            (Objection::NoAdapter, PowerSource::Battery, false),
            (Objection::LowPowerMode, PowerSource::Battery, true),
        ];
        for (objection, source, is_low_power_mode) in ignored {
            // A rule must not hide the new reason.
            for rules in [Vec::new(), vec![display_rule()]] {
                let mut mac = Mac::new(rules);
                mac.keeper.set_guard(BatteryGuard {
                    needs_adapter: objection == Objection::NoAdapter,
                    respects_low_power_mode: true,
                    ..BatteryGuard::default()
                });
                mac.observation.power = Power {
                    source,
                    charge: Some(80),
                    is_low_power_mode,
                };
                mac.displays(1).observe();
                mac.start(Until::Stopped);
                assert_eq!(mac.after(5), []);
                assert_eq!(mac.charge(20).observe(), []);
                assert_eq!(mac.demand(), Some(Screen::MayTurnOff));

                let events = mac.charge(19).observe();
                assert_eq!(events.len(), 2, "{events:?}");
                let reason = EndReason::Battery(Objection::LowCharge(20));
                assert_eq!(end(&events[..1]), reason);
                assert_eq!(events[1], LOW);
                assert_eq!(mac.demand(), None);
                assert_eq!(mac.keeper.objection(), Some(Objection::LowCharge(20)));
                assert_eq!(mac.after(5), []);
            }
        }
    }

    #[test]
    fn a_session_ignores_all_limits_of_its_start() {
        let mut mac = Mac::new(Vec::new());
        mac.keeper.set_guard(BatteryGuard {
            needs_adapter: true,
            ..BatteryGuard::default()
        });
        mac.charge(15).observe();
        mac.start(Until::Stopped);
        assert_eq!(mac.charge(1).observe(), []);
        assert_eq!(mac.demand(), Some(Screen::MayTurnOff));
        // Each limit works again after it ended, although the other one applies.
        assert_eq!(mac.charge(20).observe(), []);
        let reason = EndReason::Battery(Objection::LowCharge(20));
        assert_eq!(end(&mac.charge(19).observe()[..1]), reason);
    }

    #[test]
    fn a_new_guard_works_immediately() {
        let mut mac = Mac::new(vec![display_rule()]);
        mac.displays(1).observe();
        mac.keeper.set_guard(BatteryGuard {
            needs_adapter: true,
            ..BatteryGuard::default()
        });
        assert_eq!(mac.demand(), None);
        assert_eq!(mac.observe(), [Event::HeldBack(Objection::NoAdapter)]);
        mac.keeper.set_guard(BatteryGuard::default());
        assert_eq!(mac.demand(), Some(Screen::StaysOn));
        assert_eq!(mac.observe(), []);
    }

    #[test]
    fn a_change_of_the_screen_keeps_the_state_of_a_rule() {
        let changed = Rule {
            screen: Screen::MayTurnOff,
            ..display_rule()
        };
        let mut mac = Mac::new(vec![display_rule()]);
        mac.displays(1).observe();
        mac.keeper.set_rules(vec![changed.clone()]);
        assert_eq!(mac.demand(), Some(Screen::MayTurnOff));
        assert_eq!(mac.observe(), []);

        mac.stop();
        mac.keeper.set_rules(vec![display_rule()]);
        assert_eq!(mac.observe(), [], "the rule stays stopped");
    }

    #[test]
    fn a_new_condition_starts_from_the_beginning() {
        let mut mac = Mac::new(vec![display_rule()]);
        mac.observation.apps = vec![running("a.b")];
        mac.displays(1).observe();
        mac.stop();
        mac.keeper
            .set_rules(vec![rule(Condition::AppRuns(app("a.b")))]);
        assert_eq!(mac.observe(), [Event::RuleStarted(RULE)]);
        mac.keeper.set_rules(vec![display_rule()]);
        assert_eq!(mac.demand(), None);
        assert_eq!(mac.observe(), [Event::RuleStarted(RULE)]);
    }

    #[test]
    fn unfinished_work_contains_the_session_and_the_working_rules() {
        let mut mac = Mac::new(vec![display_rule()]);
        mac.observe();
        assert_eq!(mac.keeper.unfinished(mac.now()), None);
        mac.displays(1).observe();
        let started_at = mac.now();
        mac.after(60);
        mac.start(Until::Stopped);
        let unfinished = mac.keeper.unfinished(mac.now()).unwrap();
        assert_eq!(unfinished.session, mac.keeper.state().session);
        assert_eq!(unfinished.seen_at, mac.now());
        let rule = WorkingRule {
            id: RULE,
            condition: Condition::ExternalDisplay,
            started_at,
        };
        assert_eq!(unfinished.rules, [rule]);
        mac.stop();
        assert_eq!(mac.keeper.unfinished(mac.now()), None);
    }

    #[test]
    fn a_session_can_continue_until_its_end() {
        let mut mac = Mac::new(Vec::new());
        mac.observation.processes = vec![process(10, 1)];
        mac.observation.apps = vec![running("a.b")];
        let wait_for = |started_at| Until::ProcessEnds {
            id: ProcessId {
                number: 10,
                started_at,
            },
            name: "make".to_owned(),
        };
        for (until, expected) in [
            (Until::Time(mac.now() + 1.seconds()), true),
            (Until::Time(mac.now()), false),
            (wait_for(1), true),
            // Another process uses the number again.
            (wait_for(2), false),
            (Until::AppQuits(app("a.b")), true),
            (Until::AppQuits(app("a.c")), false),
            (Until::Stopped, false),
            (Until::Quiet { minutes: 10 }, false),
        ] {
            assert_eq!(mac.observation.can_reach(&until), expected, "{until:?}");
        }
    }

    /// Returns the length in seconds and the reason of each ended period.
    fn ended_rules(mac: &mut Mac) -> Vec<(i64, EndReason)> {
        let records = mac.keeper.take_ended_rules().into_iter();
        let period = |record: RuleRecord| {
            assert_eq!(record.condition, Condition::ExternalDisplay);
            let length = record.ended_at.duration_since(record.started_at);
            (length.as_secs(), record.reason)
        };
        records.map(period).collect()
    }

    #[test]
    fn the_period_of_a_rule_has_the_reason_for_its_end() {
        let mut mac = Mac::new(vec![display_rule()]);
        mac.after(5);
        mac.displays(1).after(5);
        mac.after(60);
        assert_eq!(ended_rules(&mut mac), []);
        mac.displays(0).after(30);
        assert_eq!(ended_rules(&mut mac), [(90, EndReason::Completed)]);
        assert_eq!(ended_rules(&mut mac), [], "each period appears once");

        mac.displays(1).after(5);
        mac.after(20);
        mac.stop();
        assert_eq!(ended_rules(&mut mac), [(20, EndReason::Stopped)]);
        mac.after(5);
        assert_eq!(ended_rules(&mut mac), []);
    }

    #[test]
    fn the_sleep_of_the_mac_divides_the_period_of_a_rule() {
        let mut mac = Mac::new(vec![display_rule()]);
        mac.displays(1).after(5);
        mac.after(3_600);
        assert_eq!(ended_rules(&mut mac), [], "the Mac did not sleep");
        // The app observes the Mac 10 seconds after the last observation, and again
        // after 8 hours of sleep.
        mac.observation.now = &mac.observation.now + 10.seconds();
        assert_eq!(mac.after_sleep(8 * 3_600), []);
        assert_eq!(ended_rules(&mut mac), [(3_610, EndReason::Slept)]);
        let working = mac.keeper.unfinished(mac.now()).unwrap().rules;
        assert_eq!(working[0].started_at, mac.now());
        assert_eq!(mac.demand(), Some(Screen::StaysOn));
        mac.after(60);
        mac.displays(0).after(5);
        assert_eq!(ended_rules(&mut mac), [(65, EndReason::Completed)]);

        // The condition can become false during the sleep.
        mac.displays(1).after(5);
        mac.after(60);
        assert_eq!(mac.displays(0).after_sleep(600), [Event::RuleEnded(RULE)]);
        assert_eq!(ended_rules(&mut mac), [(60, EndReason::Slept)]);

        // A closed Mac works for a short time between two sleeps.
        mac.displays(1).after(5);
        mac.after(59);
        mac.after_sleep(600);
        assert_eq!(ended_rules(&mut mac), []);
    }

    #[test]
    fn a_session_contains_the_sleep_of_the_mac() {
        let mut mac = Mac::new(Vec::new());
        mac.observe();
        mac.start_for(SignedDuration::from_hours(10));
        mac.after(600);
        let sleep = Sleep {
            started_at: mac.now(),
            ended_at: mac.now() + 3_600.seconds(),
        };
        assert_eq!(mac.after_sleep(3_600), []);
        // The times of the session move with the clock.
        mac.change_clock(SignedDuration::from_hours(1));
        mac.after(600);
        let record = mac.stop().unwrap();
        let sleep = Sleep {
            started_at: sleep.started_at + 3_600.seconds(),
            ended_at: sleep.ended_at + 3_600.seconds(),
        };
        assert_eq!(record.sleeps, [sleep]);
        let length = record.ended_at.duration_since(record.started_at);
        assert_eq!(length.as_secs(), 600 + 3_600 + 600);
        // The sleep before a session does not count.
        mac.start(Until::Stopped);
        mac.after(5);
        assert_eq!(mac.stop().unwrap().sleeps, []);
    }

    #[test]
    fn a_long_session_joins_the_sleeps_with_the_shortest_pause() {
        let mut mac = Mac::new(Vec::new());
        mac.observe();
        mac.start(Until::Stopped);
        let started_at = mac.now();
        for index in 0..=MOST_SLEEPS {
            // macOS works for a short time in the third pause.
            mac.after(if index == 3 { 30 } else { 600 });
            mac.after_sleep(3_600);
        }
        let sleeps = mac.stop().unwrap().sleeps;
        assert_eq!(sleeps.len(), MOST_SLEEPS);
        assert_eq!(
            sleeps[2].started_at,
            started_at + (3 * 600 + 2 * 3_600).seconds()
        );
        let length = sleeps[2].ended_at.duration_since(sleeps[2].started_at);
        assert_eq!(length.as_secs(), 2 * 3_600 + 30);
    }

    #[test]
    fn a_rule_without_an_effect_has_no_period() {
        let mut mac = Mac::new(vec![display_rule()]);
        mac.charge(19).displays(1).after(5);
        mac.after(60);
        assert_eq!(ended_rules(&mut mac), []);
        mac.charge(50).after(5);
        mac.charge(19).after(10);
        let reason = EndReason::Battery(Objection::LowCharge(20));
        assert_eq!(ended_rules(&mut mac), [(10, reason)]);
    }

    #[test]
    fn a_changed_rule_starts_another_period() {
        let disabled = Rule {
            is_enabled: false,
            ..display_rule()
        };
        let changed = rule(Condition::PowerAdapter);
        for rules in [vec![disabled], vec![changed], Vec::new()] {
            let mut mac = Mac::new(vec![display_rule()]);
            mac.displays(1).after(5);
            let screen = Screen::MayTurnOff;
            mac.keeper.set_rules(vec![Rule {
                screen,
                ..display_rule()
            }]);
            mac.after(5);
            assert_eq!(ended_rules(&mut mac), [], "the condition is the same");
            mac.keeper.set_rules(rules);
            mac.after(5);
            assert_eq!(ended_rules(&mut mac), [(10, EndReason::Stopped)]);
        }
    }

    #[test]
    fn a_disabled_or_deleted_rule_leaves_nothing_behind() {
        let disabled = Rule {
            is_enabled: false,
            ..display_rule()
        };
        for rules in [vec![disabled], Vec::new()] {
            for is_stopped in [false, true] {
                let mut mac = Mac::new(vec![display_rule()]);
                mac.displays(1).observe();
                if is_stopped {
                    mac.stop();
                }
                mac.keeper.set_rules(rules.clone());
                assert_eq!(mac.keeper.state(), &State::default());
                assert_eq!(mac.observe(), []);
                mac.keeper.set_rules(vec![display_rule()]);
                assert_eq!(mac.observe(), [Event::RuleStarted(RULE)]);
            }
        }
    }
}
