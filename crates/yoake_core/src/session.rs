//! A period in which the Mac stays awake.

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{App, ProcessId};

/// A period in which the Mac stays awake because the user asked for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    /// The end of the session.
    pub until: Until,
    /// What happens with the displays.
    pub screen: Screen,
    /// What happens after the session reaches its end. The setting has no effect
    /// if the user stops the session.
    pub afterwards: Afterwards,
    /// The time when the user started the session.
    pub started_at: Timestamp,
    /// The end of a session with a length, as a value of [`Observation::uptime`].
    /// A session until a time of the day has none, because it follows the clock.
    ///
    /// [`Observation::uptime`]: crate::Observation::uptime
    pub deadline: Option<SignedDuration>,
    /// The times in the session in which the Mac slept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sleeps: Vec<Sleep>,
}

/// A time in which the Mac slept. The history does not need parts of a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sleep {
    /// The start of the sleep.
    #[serde(with = "jiff::fmt::serde::timestamp::second::required")]
    pub started_at: Timestamp,
    /// The time when the Mac worked again.
    #[serde(with = "jiff::fmt::serde::timestamp::second::required")]
    pub ended_at: Timestamp,
}

/// The smallest change of the clock that moves a session. macOS often corrects the
/// clock by some milliseconds.
const CLOCK_TOLERANCE: SignedDuration = SignedDuration::from_secs(1);
/// The largest number of sleeps in a session. The number limits the size of the history,
/// because a closed Mac can work many times for a short time.
pub const MOST_SLEEPS: usize = 20;

impl Session {
    /// Adds time to a session with a planned end.
    pub fn extend(&mut self, time: SignedDuration) {
        if let Until::Time(end) = &mut self.until {
            *end += time;
        }
        if let Some(deadline) = &mut self.deadline {
            *deadline += time;
        }
    }

    /// Moves the times of a session with a length after a change of the clock, so
    /// the length stays the same.
    pub(crate) fn follow_clock(&mut self, now: Timestamp, uptime: SignedDuration) {
        if let (Until::Time(end), Some(deadline)) = (&mut self.until, self.deadline) {
            let change = (now + (deadline - uptime)).duration_since(*end);
            if change.abs() > CLOCK_TOLERANCE {
                *end += change;
                self.started_at += change;
                for sleep in &mut self.sleeps {
                    sleep.started_at += change;
                    sleep.ended_at += change;
                }
            }
        }
    }

    /// Adds a sleep of the Mac. With more than [`MOST_SLEEPS`], the two sleeps with the
    /// shortest time between them become one.
    pub(crate) fn add_sleep(&mut self, sleep: Sleep) {
        self.sleeps.push(sleep);
        if self.sleeps.len() <= MOST_SLEEPS {
            return;
        }
        let pauses = self.sleeps.windows(2).enumerate();
        let shortest =
            pauses.min_by_key(|(_, pair)| pair[1].started_at.duration_since(pair[0].ended_at));
        if let Some((index, _)) = shortest {
            let next = self.sleeps.remove(index + 1);
            self.sleeps[index].ended_at = next.ended_at;
        }
    }
}

/// The end of a session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Until {
    /// The user stops the session.
    Stopped,
    /// A point in time.
    Time(Timestamp),
    /// A process ends.
    ProcessEnds {
        /// The process.
        id: ProcessId,
        /// The name for the user, such as `cargo build`.
        name: String,
    },
    /// An app quits.
    AppQuits(App),
    /// The Mac has had little work for some minutes.
    Quiet {
        /// The number of minutes.
        minutes: u32,
    },
}

/// Whether the displays can turn off while the Mac stays awake.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum Screen {
    /// The displays turn off after the time in the System Settings.
    #[default]
    MayTurnOff,
    /// The displays stay on.
    StaysOn,
}

/// What happens after a session reaches its end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Afterwards {
    /// The Mac follows the System Settings again.
    #[default]
    Nothing,
    /// The Mac sleeps immediately.
    Sleep,
}
