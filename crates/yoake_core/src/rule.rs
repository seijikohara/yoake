//! Conditions that keep the Mac awake without a command of the user.

use jiff::{
    ZonedDateTime,
    civil::{Date, Time},
};
use serde::{Deserialize, Serialize};

use crate::{App, Observation, PowerSource, Screen, words::join};

/// Keeps the Mac awake while a condition is true.
///
/// The saved settings of another version can lack a field. Each new field
/// therefore needs a default value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// Identifies the rule after the user changed it.
    pub id: u32,
    /// The condition.
    pub condition: Condition,
    /// What happens with the displays.
    #[serde(default)]
    pub screen: Screen,
    /// Whether the rule has an effect.
    #[serde(default = "enabled")]
    pub is_enabled: bool,
}

/// A new rule works immediately.
const fn enabled() -> bool {
    true
}

/// A condition of a rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Condition {
    /// An app runs.
    AppRuns(App),
    /// A process with this name runs, for example `cargo`. The name is the file
    /// name of the executable, the first word of [`Process::title`], or the name of
    /// the interpreter that runs a script.
    ///
    /// [`Process::title`]: crate::Process::title
    CommandRuns(String),
    /// The Mac uses a power adapter.
    PowerAdapter,
    /// At least one external display is connected.
    ExternalDisplay,
    /// The current time is in a weekly schedule.
    Schedule(Schedule),
    /// The processors are busy.
    Busy {
        /// The lowest load in percent of all processors.
        percent: u8,
    },
}

/// A period of time on some days of the week.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    /// The days on which the period starts.
    pub days: Days,
    /// The start.
    pub from: Time,
    /// The end. An end before the start is on the next day. If the end is equal to
    /// the start, the period has 24 hours.
    pub to: Time,
}

/// The names of the days of the week. Monday has the index 0.
const DAY_NAMES: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
/// The smallest number of consecutive days that the description shows as a
/// range, such as "Monday to Wednesday".
const SHORTEST_RANGE: usize = 3;

/// A set of days of the week.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Days(u8);

impl Days {
    /// Monday to Friday.
    pub const WORKDAYS: Self = Self(0b001_1111);
    /// All days.
    pub const ALL: Self = Self(0b111_1111);

    /// Returns whether the set contains a day. Monday has the index 0.
    pub fn contains(self, index: u8) -> bool {
        self.0 & (1 << index) != 0
    }

    /// Adds the day if the set does not contain it, and removes it otherwise.
    /// Monday has the index 0.
    #[must_use]
    pub fn toggled(self, index: u8) -> Self {
        Self(self.0 ^ (1 << index))
    }

    /// Returns whether the set contains no day.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    fn description(self) -> String {
        let names: Vec<_> = (0..)
            .zip(DAY_NAMES)
            .filter(|(index, _)| self.contains(*index))
            .collect();
        match names[..] {
            [] => "No day".to_owned(),
            _ if self == Self::ALL => "Every day".to_owned(),
            [(first, first_name), .., (last, last_name)]
                if names.len() >= SHORTEST_RANGE
                    && usize::from(last - first) + 1 == names.len() =>
            {
                format!("{first_name} to {last_name}")
            }
            _ => join(&names.iter().map(|(_, name)| *name).collect::<Vec<_>>()),
        }
    }
}

impl Schedule {
    /// Returns whether the schedule contains a point in time.
    ///
    /// A start or an end that the clock skips at the change to the summer time is
    /// later by the length of the change. If the clock shows the time twice, the
    /// first one counts.
    pub fn contains(&self, time: &ZonedDateTime) -> bool {
        let today = time.date();
        // A period of the day before can reach into this day.
        [Some(today), today.yesterday().ok()]
            .into_iter()
            .flatten()
            .any(|day| self.contains_from(day, time))
    }

    /// Returns whether the period that starts on `day` contains a point in time.
    fn contains_from(&self, day: Date, time: &ZonedDateTime) -> bool {
        if !self
            .days
            .contains(day.weekday().to_monday_zero_offset() as u8)
        {
            return false;
        }
        let last_day = if self.to > self.from {
            Ok(day)
        } else {
            day.tomorrow()
        };
        let at = |day: Date, clock| {
            day.to_datetime(clock)
                .to_zoned_datetime(time.time_zone().clone())
        };
        let start = at(day, self.from);
        let end = last_day.and_then(|day| at(day, self.to));
        // A failure is possible only at the limits of the calendar.
        start.is_ok_and(|start| start <= *time) && end.is_ok_and(|end| *time < end)
    }

    fn description(&self) -> String {
        let days = self.days.description();
        let clock = |time: Time| format!("{:02}:{:02}", time.hour(), time.minute());
        if self.from != self.to {
            format!("{days}, {} to {}", clock(self.from), clock(self.to))
        } else if self.from == Time::midnight() {
            format!("{days}, all day")
        } else {
            format!("{days}, 24 hours from {}", clock(self.from))
        }
    }
}

impl Condition {
    /// Returns whether the condition is true.
    ///
    /// Without a load in the observation, [`Condition::Busy`] is false. The
    /// function does not know the earlier load, so a short pause also counts.
    pub fn is_met(&self, observation: &Observation) -> bool {
        match self {
            Self::AppRuns(app) => observation.has_app(app),
            Self::CommandRuns(name) => observation.processes.iter().any(|process| {
                process.name == *name
                    || process.program() == *name
                    || process.interpreter_name().as_ref() == Some(name)
            }),
            Self::PowerAdapter => observation.power.source == PowerSource::Adapter,
            Self::ExternalDisplay => observation.external_displays > 0,
            Self::Schedule(schedule) => schedule.contains(&observation.now),
            Self::Busy { percent } => observation
                .load
                .is_some_and(|load| load.processors * 100. >= f32::from(*percent)),
        }
    }

    /// Describes the condition for the user, such as "While Xcode runs" or
    /// "Monday to Friday, 09:00 to 18:00".
    pub fn description(&self) -> String {
        match self {
            Self::AppRuns(app) => format!("While {} runs", app.name),
            Self::CommandRuns(name) => format!("While {name} runs"),
            Self::PowerAdapter => "While the Mac uses a power adapter".to_owned(),
            Self::ExternalDisplay => "While an external display is connected".to_owned(),
            Self::Schedule(schedule) => schedule.description(),
            Self::Busy { percent } => format!("While the processors are at least {percent}% busy"),
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::{SignedDuration, civil::DateTime, tz::TimeZone};

    use super::*;
    use crate::{Load, Power, Process, ProcessId};

    const MONDAY: u8 = 0;
    const FRIDAY: u8 = 4;
    const SATURDAY: u8 = 5;
    const SUNDAY: u8 = 6;

    fn days(indices: &[u8]) -> Days {
        indices
            .iter()
            .fold(Days::default(), |days, index| days.toggled(*index))
    }

    fn schedule(days: Days, from: (i8, i8), to: (i8, i8)) -> Schedule {
        Schedule {
            days,
            from: Time::constant(from.0, from.1, 0, 0),
            to: Time::constant(to.0, to.1, 0, 0),
        }
    }

    /// Returns a time in January 2026. The 5th is a Monday.
    fn january(day: i8, hour: i8, minute: i8) -> ZonedDateTime {
        DateTime::constant(2026, 1, day, hour, minute, 0, 0)
            .to_zoned_datetime(TimeZone::UTC)
            .unwrap()
    }

    /// Returns a time in New York, where the clock changes twice a year.
    fn new_york(text: &str) -> ZonedDateTime {
        format!("{text}[America/New_York]").parse().unwrap()
    }

    #[test]
    fn a_schedule_contains_its_start_but_not_its_end() {
        let work = schedule(Days::WORKDAYS, (9, 0), (18, 0));
        assert!(!work.contains(&january(5, 8, 59)));
        assert!(work.contains(&january(5, 9, 0)));
        assert!(work.contains(&january(5, 17, 59)));
        assert!(!work.contains(&january(5, 18, 0)));
        assert!(work.contains(&january(9, 12, 0)), "Friday");
        assert!(!work.contains(&january(10, 12, 0)), "Saturday");
    }

    #[test]
    fn a_period_over_midnight_belongs_to_the_day_of_its_start() {
        let night = schedule(days(&[FRIDAY]), (22, 0), (6, 0));
        assert!(!night.contains(&january(9, 3, 0)), "Friday morning");
        assert!(night.contains(&january(9, 22, 0)));
        assert!(night.contains(&january(10, 5, 59)));
        assert!(!night.contains(&january(10, 6, 0)));
        assert!(!night.contains(&january(10, 23, 0)));

        let evening = schedule(days(&[SUNDAY]), (20, 0), (0, 0));
        assert!(evening.contains(&january(11, 23, 59)));
        assert!(!evening.contains(&january(12, 0, 0)));
    }

    #[test]
    fn equal_times_mean_24_hours() {
        let day = schedule(days(&[MONDAY]), (9, 0), (9, 0));
        assert!(!day.contains(&january(5, 8, 59)));
        assert!(day.contains(&january(5, 9, 0)));
        assert!(day.contains(&january(6, 8, 59)));
        assert!(!day.contains(&january(6, 9, 0)));
        assert!(!schedule(Days::default(), (9, 0), (9, 0)).contains(&january(5, 12, 0)));
    }

    #[test]
    fn a_schedule_follows_the_clock_at_the_change_to_summer_time() {
        // On 2026-03-08, the clock goes from 02:00 to 03:00.
        let night = schedule(Days::ALL, (1, 30), (3, 30));
        assert!(night.contains(&new_york("2026-03-08T01:59")));
        assert!(night.contains(&new_york("2026-03-08T03:29")));
        assert!(!night.contains(&new_york("2026-03-08T03:30")));

        let skipped = schedule(Days::ALL, (2, 15), (2, 45));
        assert!(!skipped.contains(&new_york("2026-03-08T03:14")));
        assert!(skipped.contains(&new_york("2026-03-08T03:15")));
        assert!(!skipped.contains(&new_york("2026-03-08T03:45")));
    }

    #[test]
    fn a_period_does_not_repeat_at_the_end_of_summer_time() {
        // On 2026-11-01, the clock goes from 02:00 to 01:00.
        let night = schedule(Days::ALL, (0, 0), (1, 30));
        assert!(night.contains(&new_york("2026-11-01T01:15-04:00")));
        assert!(!night.contains(&new_york("2026-11-01T01:45-04:00")));
        assert!(!night.contains(&new_york("2026-11-01T01:15-05:00")));

        let later = schedule(Days::ALL, (1, 30), (3, 0));
        assert!(later.contains(&new_york("2026-11-01T01:15-05:00")));
    }

    fn observation() -> Observation {
        Observation {
            now: january(5, 12, 0),
            uptime: SignedDuration::ZERO,
            sleep_time: SignedDuration::ZERO,
            power: Power {
                source: PowerSource::Battery,
                charge: None,
                is_low_power_mode: false,
            },
            processes: Vec::new(),
            apps: Vec::new(),
            external_displays: 0,
            load: None,
        }
    }

    #[test]
    fn a_command_has_the_name_of_its_file_or_the_entered_name() {
        let mut observation = observation();
        observation.processes = vec![Process {
            id: ProcessId {
                number: 1,
                started_at: 0,
            },
            parent: 0,
            name: "node".to_owned(),
            arguments: ["node", "/opt/bin/npm", "ci"].map(str::to_owned).to_vec(),
            folder: None,
            is_in_terminal: false,
        }];
        let runs = |name: &str| Condition::CommandRuns(name.to_owned()).is_met(&observation);
        assert!(runs("node"));
        assert!(runs("npm"));
        assert!(!runs("np"));
        assert!(!runs("ci"));
    }

    #[test]
    fn a_script_also_has_the_name_of_its_interpreter() {
        let script = "/x/site-packages/ansible/cli/playbook.py";
        let framework = "/x/Python.app/Contents/MacOS/Python";
        for (interpreter, name) in [(framework, "python"), ("python3", "python3")] {
            let mut observation = observation();
            observation.processes = vec![Process {
                id: ProcessId {
                    number: 1,
                    started_at: 0,
                },
                parent: 0,
                name: "Python".to_owned(),
                arguments: vec![interpreter.to_owned(), script.to_owned()],
                folder: None,
                is_in_terminal: false,
            }];
            let runs = |name: &str| Condition::CommandRuns(name.to_owned()).is_met(&observation);
            assert!(runs(name), "{name}");
            assert!(runs("playbook"));
            assert!(!runs("ansible"));
            assert_eq!(observation.processes[0].title(), "playbook");
        }
    }

    #[test]
    fn the_load_includes_the_limit() {
        let load = |processors| Load {
            processors,
            ..Load::default()
        };
        let mut observation = observation();
        let busy = Condition::Busy { percent: 50 };
        assert!(!busy.is_met(&observation));
        observation.load = Some(load(0.49));
        assert!(!busy.is_met(&observation));
        observation.load = Some(load(0.5));
        assert!(busy.is_met(&observation));
    }

    #[test]
    fn the_adapter_is_the_source_of_power() {
        let mut observation = observation();
        assert!(!Condition::PowerAdapter.is_met(&observation));
        observation.power.source = PowerSource::Adapter;
        assert!(Condition::PowerAdapter.is_met(&observation));
    }

    #[test]
    fn describes_conditions() {
        let xcode = App {
            identifier: "com.apple.dt.Xcode".to_owned(),
            name: "Xcode".to_owned(),
        };
        assert_eq!(Condition::AppRuns(xcode).description(), "While Xcode runs");
        let busy = Condition::Busy { percent: 40 }.description();
        assert_eq!(busy, "While the processors are at least 40% busy");

        for (days, expected) in [
            (Days::WORKDAYS, "Monday to Friday"),
            (Days::ALL, "Every day"),
            (Days::default(), "No day"),
            (days(&[SATURDAY]), "Saturday"),
            (days(&[SATURDAY, SUNDAY]), "Saturday and Sunday"),
            (
                days(&[MONDAY, FRIDAY, SUNDAY]),
                "Monday, Friday, and Sunday",
            ),
            (days(&[FRIDAY, SATURDAY, SUNDAY]), "Friday to Sunday"),
        ] {
            let condition = Condition::Schedule(schedule(days, (9, 0), (18, 0)));
            assert_eq!(
                condition.description(),
                format!("{expected}, 09:00 to 18:00")
            );
        }
        let all_day = schedule(Days::ALL, (0, 0), (0, 0));
        assert_eq!(all_day.description(), "Every day, all day");
        let day = schedule(Days::ALL, (9, 0), (9, 0));
        assert_eq!(day.description(), "Every day, 24 hours from 09:00");
    }
}
