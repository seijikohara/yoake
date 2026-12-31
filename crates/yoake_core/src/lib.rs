//! The rules that decide whether a Mac stays awake.
//!
//! The crate does not call macOS. The app passes an [`Observation`] of the Mac to
//! a [`Keeper`], so the tests control the time and all other conditions.

#![forbid(unsafe_code)]

mod battery;
mod explanation;
mod format;
mod history;
mod keeper;
mod load;
mod process;
mod request;
mod rule;
mod session;
mod words;

pub use battery::{BatteryGuard, Objection, Power, PowerSource};
pub use explanation::{Assertion, AssertionKind, Explanation, explain};
pub use format::{clock, duration, short_duration};
pub use history::{Entry, RuleRecord, Unfinished, time_awake};
pub use keeper::{EndReason, Event, Keeper, Observation, Record, State, WorkingRule};
pub use load::Load;
pub use process::{App, Place, Process, ProcessId, RunningApp, SUDO, suggestions};
pub use request::{Request, RequestError, StartRequest, UntilRequest};
pub use rule::{Condition, Days, Rule, Schedule};
pub use session::{Afterwards, MOST_SLEEPS, Screen, Session, Sleep, Until};
