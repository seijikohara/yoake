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
}

/// The smallest change of the clock that moves a session. macOS often corrects the
/// clock by some milliseconds.
const CLOCK_TOLERANCE: SignedDuration = SignedDuration::from_secs(1);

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
            }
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
    /// The processors have had little work for some minutes.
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
