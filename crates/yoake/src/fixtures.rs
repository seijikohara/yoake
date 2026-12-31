//! A Mac that exists only in the tests and in the pictures of the documentation.

use std::{any::Any, cell::RefCell, path::PathBuf, rc::Rc, time::Duration};

use gpui_kit::{App, AppContext as _, Entity};
use jiff::{SignedDuration, Timestamp, ToSpan as _, ZonedDateTime, civil::date, tz::TimeZone};
use yoake_core::{
    Afterwards, Assertion, AssertionKind, Condition, Days, EndReason, Entry, Load, Place, Power,
    PowerSource, Process, ProcessId, Record, Rule, RuleRecord, RunningApp, Schedule, Screen,
    Unfinished, Until,
};
use yoake_macos::{AppIcon, Error, SleepTimers};

use crate::{
    awake::Awake,
    settings::Settings,
    system::{IconLoader, IconSource, System},
};

/// The state of the fake Mac. The test changes it.
#[derive(Clone, Debug)]
pub struct MacState {
    pub now: ZonedDateTime,
    pub uptime: SignedDuration,
    pub sleep_time: SignedDuration,
    pub power: Power,
    pub processes: Vec<Process>,
    pub apps: Vec<RunningApp>,
    pub external_displays: usize,
    pub load: Option<Load>,
    pub assertions: Vec<Assertion>,
    /// The requests of the app that macOS currently follows.
    pub requests: Vec<Screen>,
    /// The texts of [`Self::requests`].
    pub reasons: Vec<String>,
    /// The number of times that the app let the Mac sleep.
    pub sleeps: usize,
    /// Whether macOS rejects the requests of the app.
    pub rejects_requests: bool,
}

/// `kIOReturnNoResources` from `IOKit/IOReturn.h`.
const NO_RESOURCES: i32 = 0xE000_02BE_u32.cast_signed();

/// The function that the app wants to call after a change of the Mac.
type Listener = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// A handle to the fake Mac. All copies share one state.
#[derive(Clone)]
pub struct FakeMac(pub Rc<RefCell<MacState>>, Listener);

/// A request to macOS. The state forgets it when the app drops the value.
struct FakeBlock {
    mac: FakeMac,
    screen: Screen,
    reason: String,
}

impl Drop for FakeBlock {
    fn drop(&mut self) {
        let mut state = self.mac.0.borrow_mut();
        let index = state
            .requests
            .iter()
            .zip(&state.reasons)
            .position(|request| request == (&self.screen, &self.reason));
        if let Some(index) = index {
            state.requests.remove(index);
            state.reasons.remove(index);
        }
    }
}

impl System for FakeMac {
    fn now(&self) -> ZonedDateTime {
        self.0.borrow().now.clone()
    }

    fn uptime(&self) -> SignedDuration {
        self.0.borrow().uptime
    }

    fn sleep_time(&self) -> SignedDuration {
        self.0.borrow().sleep_time
    }

    fn power(&self) -> Power {
        self.0.borrow().power
    }

    fn processes(&self) -> Vec<Process> {
        self.0.borrow().processes.clone()
    }

    fn apps(&self) -> Vec<RunningApp> {
        self.0.borrow().apps.clone()
    }

    fn external_displays(&self) -> usize {
        self.0.borrow().external_displays
    }

    fn load(&mut self) -> Option<Load> {
        self.0.borrow().load
    }

    fn assertions(&self) -> Vec<Assertion> {
        self.0.borrow().assertions.clone()
    }

    fn sleep_timers(&self) -> SleepTimers {
        SleepTimers {
            system: Some(Duration::from_secs(10 * 60)),
            display: Some(Duration::from_secs(5 * 60)),
        }
    }

    fn keep_awake(&self, screen: Screen, reason: &str) -> Result<Box<dyn Any>, Error> {
        let mut state = self.0.borrow_mut();
        if state.rejects_requests {
            return Err(Error::Assertion(NO_RESOURCES));
        }
        state.requests.push(screen);
        state.reasons.push(reason.to_owned());
        Ok(Box::new(FakeBlock {
            mac: self.clone(),
            screen,
            reason: reason.to_owned(),
        }))
    }

    fn sleep_now(&self) -> Result<(), Error> {
        let mut state = self.0.borrow_mut();
        if state.rejects_requests {
            return Err(Error::Sleep(NO_RESOURCES));
        }
        state.sleeps += 1;
        Ok(())
    }

    fn follow_changes(&self, on_change: Rc<dyn Fn()>) {
        self.1.replace(Some(on_change));
    }

    fn icon_loader(&self) -> IconLoader {
        draw_icon
    }
}

impl FakeMac {
    pub fn new() -> Self {
        let state = MacState {
            now: now(),
            uptime: SignedDuration::from_hours(30),
            sleep_time: SignedDuration::from_hours(12),
            power: Power {
                source: PowerSource::Adapter,
                charge: Some(86),
                is_low_power_mode: false,
            },
            processes: processes(),
            apps: apps(),
            external_displays: 1,
            load: Some(Load {
                processors: 0.4,
                cores: 4.,
                ..Load::default()
            }),
            assertions: assertions(),
            requests: Vec::new(),
            reasons: Vec::new(),
            sleeps: 0,
            rejects_requests: false,
        };
        Self(Rc::new(RefCell::new(state)), Listener::default())
    }

    /// Lets time pass.
    pub fn advance(&self, duration: SignedDuration) {
        self.change_clock(duration);
        self.0.borrow_mut().uptime += duration;
    }

    /// Changes the clock without the passage of time.
    pub fn change_clock(&self, change: SignedDuration) {
        let mut state = self.0.borrow_mut();
        state.now = &state.now + change;
    }

    /// Lets the Mac sleep for some time. The app learns that the Mac works again.
    pub fn sleep_for(&self, duration: SignedDuration) {
        self.advance(duration);
        self.0.borrow_mut().sleep_time += duration;
        self.report_change();
    }

    /// Connects or disconnects displays, and tells the app.
    pub fn connect_displays(&self, count: usize) {
        self.0.borrow_mut().external_displays = count;
        self.report_change();
    }

    /// Tells the app that something changed.
    pub fn report_change(&self) {
        let on_change = self.1.borrow().clone();
        if let Some(on_change) = on_change {
            on_change();
        }
    }

    /// Creates the state of the app on this Mac.
    pub fn awake(&self, cx: &mut App) -> Entity<Awake> {
        self.awake_after(None, cx)
    }

    /// Creates the state of the app after an earlier run.
    pub fn awake_after(&self, last_run: Option<Unfinished>, cx: &mut App) -> Entity<Awake> {
        let system = Box::new(self.clone());
        let awake = cx.new(|cx| Awake::new(system, history(), last_run, cx));
        Awake::share(awake.clone(), cx);
        awake
    }
}

impl Default for FakeMac {
    fn default() -> Self {
        Self::new()
    }
}

/// Draws an invented icon, because the pictures must not depend on the apps of
/// the developer. A background process has no icon.
fn draw_icon(source: &IconSource) -> Option<AppIcon> {
    const SIZE: i32 = 40;
    const MARGIN: i32 = 2;
    const CORNER: i32 = 9;
    let name = match source {
        IconSource::Process { name, .. } | IconSource::App(name) => name,
    };
    let [background, symbol] = if name.contains("Safari") {
        [[0x2F, 0x86, 0xD6], [0xF4, 0xF8, 0xFC]]
    } else if name.contains("FinalCut") {
        [[0x2B, 0x2C, 0x33], [0xE9, 0xA8, 0x4C]]
    } else if name.contains("Xcode") {
        [[0x4A, 0xA3, 0xC4], [0xEE, 0xF6, 0xF9]]
    } else {
        return None;
    };
    let last = SIZE - 1 - MARGIN;
    let pixels = (0..SIZE * SIZE).flat_map(|index| {
        let (x, y) = (index % SIZE, index / SIZE);
        // The distance to the center of the nearest corner circle.
        let corner = |at: i32| (MARGIN + CORNER - at).max(at - (last - CORNER)).max(0);
        let is_inside = corner(x).pow(2) + corner(y).pow(2) <= CORNER.pow(2);
        let (from_center_x, from_center_y) = (2 * x + 1 - SIZE, 2 * y + 1 - SIZE);
        let is_symbol = from_center_x.pow(2) + from_center_y.pow(2) <= (SIZE / 2).pow(2);
        let [red, green, blue] = if is_symbol { symbol } else { background };
        [red, green, blue, if is_inside { 255 } else { 0 }]
    });
    Some(AppIcon {
        size: SIZE.cast_unsigned(),
        pixels: pixels.collect(),
    })
}

/// The evening in the pictures of the documentation.
pub fn now() -> ZonedDateTime {
    date(2026, 12, 29)
        .at(22, 48, 0, 0)
        .to_zoned_datetime(TimeZone::system())
        .expect("the time exists in every time zone")
}

fn ago(duration: SignedDuration) -> Timestamp {
    now().timestamp() - duration
}

/// Returns a shell in a terminal and three commands that it runs.
pub fn processes() -> Vec<Process> {
    let process = |number, parent, name: &str, arguments: &[&str], folder: &str, minutes| Process {
        id: ProcessId {
            number,
            started_at: ago(SignedDuration::from_mins(minutes)).as_microsecond(),
        },
        parent,
        name: name.to_owned(),
        arguments: arguments.iter().map(ToString::to_string).collect(),
        folder: Some(PathBuf::from(format!("/Users/mika/Projects/{folder}"))),
        is_in_terminal: true,
    };
    vec![
        process(501, 1, "zsh", &["-zsh"], "orchard", 420),
        process(502, 1, "zsh", &["-zsh"], "atlas", 400),
        process(503, 1, "zsh", &["-zsh"], "atlas", 380),
        process(
            611,
            501,
            "cargo",
            &["cargo", "build", "--release"],
            "orchard",
            12,
        ),
        process(
            612,
            502,
            "rsync",
            &["rsync", "-a", "photos/", "backup:/photos"],
            "atlas",
            47,
        ),
        process(613, 503, "claude", &["claude"], "atlas", 95),
    ]
}

pub fn apps() -> Vec<RunningApp> {
    [
        ("com.apple.FinalCut", "Final Cut Pro", Place::Dock),
        ("com.apple.Safari", "Safari", Place::Dock),
        ("com.apple.dt.Xcode", "Xcode", Place::Dock),
        ("com.example.Beacon", "Beacon", Place::MenuBar),
        ("com.example.Helper", "Helper", Place::Background),
    ]
    .map(|(identifier, name, place)| RunningApp {
        app: yoake_core::App {
            identifier: identifier.to_owned(),
            name: name.to_owned(),
        },
        place,
    })
    .to_vec()
}

fn assertions() -> Vec<Assertion> {
    let assertion = |process, name: &str, app: Option<&str>, kind, request: &str| Assertion {
        process,
        process_name: name.to_owned(),
        app_name: app.map(str::to_owned),
        kind,
        name: request.to_owned(),
        reason: None,
        on_behalf_of: None,
        created_at: Some(ago(SignedDuration::from_mins(18))),
    };
    vec![
        assertion(
            720,
            "Safari",
            Some("Safari"),
            AssertionKind::Display,
            "Playing video",
        ),
        assertion(
            731,
            "backupd",
            None,
            AssertionKind::System,
            "com.apple.backupd",
        ),
    ]
}

/// Returns rules of each common type.
pub fn rules() -> Vec<Rule> {
    let rule = |id, condition, screen, is_enabled| Rule {
        id,
        condition,
        screen,
        is_enabled,
    };
    vec![
        rule(
            1,
            Condition::AppRuns(yoake_core::App {
                identifier: "com.apple.FinalCut".to_owned(),
                name: "Final Cut Pro".to_owned(),
            }),
            Screen::MayTurnOff,
            true,
        ),
        rule(
            2,
            Condition::Schedule(Schedule {
                days: Days::WORKDAYS,
                from: jiff::civil::time(9, 0, 0, 0),
                to: jiff::civil::time(18, 0, 0, 0),
            }),
            Screen::StaysOn,
            true,
        ),
        rule(
            3,
            Condition::CommandRuns("ffmpeg".to_owned()),
            Screen::MayTurnOff,
            false,
        ),
    ]
}

/// Returns the periods of the last days in which the app kept the Mac awake.
pub fn history() -> Vec<Entry> {
    let mut history: Vec<_> = sessions().into_iter().map(Entry::Session).collect();
    let rule = RuleRecord {
        condition: rules().swap_remove(0).condition,
        started_at: ago(SignedDuration::from_mins(9 * 60 + 20)),
        ended_at: ago(SignedDuration::from_mins(5 * 60 + 40)),
        reason: EndReason::Completed,
    };
    history.insert(1, Entry::Rule(rule));
    history
}

/// Returns sessions of the last days.
pub fn sessions() -> Vec<Record> {
    let record =
        |until, start: SignedDuration, length: SignedDuration, reason, afterwards| Record {
            until,
            started_at: ago(start),
            ended_at: ago(start - length),
            sleeps: Vec::new(),
            reason,
            afterwards,
        };
    let hours = SignedDuration::from_hours;
    let minutes = SignedDuration::from_mins;
    vec![
        record(
            Until::ProcessEnds {
                id: ProcessId {
                    number: 433,
                    started_at: 0,
                },
                name: "npm run build".to_owned(),
            },
            hours(3),
            minutes(26),
            EndReason::Completed,
            Afterwards::Nothing,
        ),
        record(
            Until::Time(ago(hours(6))),
            hours(8),
            hours(2),
            EndReason::Completed,
            Afterwards::Nothing,
        ),
        record(
            Until::Stopped,
            hours(27),
            minutes(95),
            EndReason::Stopped,
            Afterwards::Nothing,
        ),
        record(
            Until::Quiet { minutes: 10 },
            hours(30),
            minutes(140),
            EndReason::Completed,
            Afterwards::Sleep,
        ),
    ]
}

/// Returns settings with rules, for the pictures of the documentation.
pub fn settings() -> Settings {
    Settings {
        rules: rules(),
        shortcut: Some("⌃⌥⌘Y".to_owned()),
        knows_icon: true,
        ..Settings::default()
    }
}

/// Returns the time some minutes after [`now`].
pub fn in_minutes(minutes: i64) -> Timestamp {
    now().timestamp() + minutes.minutes()
}
