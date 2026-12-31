//! The periods in which the app kept the Mac awake.

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{Condition, EndReason, Record};

/// A period in the history.
///
/// The saved form has no tag, because the first version of the app saved only the
/// sessions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Entry {
    /// A session.
    Session(Record),
    /// The time in which a rule kept the Mac awake.
    Rule(RuleRecord),
}

/// A period in which a rule kept the Mac awake.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleRecord {
    /// The condition of the rule in the period.
    pub condition: Condition,
    /// The time when the rule became active.
    pub started_at: Timestamp,
    /// The time when the rule lost its effect.
    pub ended_at: Timestamp,
    /// The reason for the end. [`EndReason::Completed`] means that the condition
    /// became false.
    pub reason: EndReason,
}

impl Entry {
    /// Returns the start of the period.
    pub const fn started_at(&self) -> Timestamp {
        match self {
            Self::Session(record) => record.started_at,
            Self::Rule(record) => record.started_at,
        }
    }

    /// Returns the end of the period.
    pub const fn ended_at(&self) -> Timestamp {
        match self {
            Self::Session(record) => record.ended_at,
            Self::Rule(record) => record.ended_at,
        }
    }

    /// Returns the reason for the end.
    pub const fn reason(&self) -> EndReason {
        match self {
            Self::Session(record) => record.reason,
            Self::Rule(record) => record.reason,
        }
    }
}

/// Returns the time after `start` in which at least one period applied. The time
/// of two periods at once counts only once.
pub fn time_awake(entries: &[Entry], start: Timestamp) -> SignedDuration {
    let mut periods: Vec<_> = entries
        .iter()
        .map(|entry| (entry.started_at(), entry.ended_at()))
        .collect();
    periods.sort();
    let mut counted_until = start;
    let mut total = SignedDuration::ZERO;
    for (started_at, ended_at) in periods {
        let started_at = started_at.max(counted_until);
        if ended_at > started_at {
            total += ended_at.duration_since(started_at);
            counted_until = ended_at;
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns a period that starts and ends some hours after 1970.
    fn rule(start: i64, end: i64) -> Entry {
        let at = |hour| Timestamp::UNIX_EPOCH + SignedDuration::from_hours(hour);
        Entry::Rule(RuleRecord {
            condition: Condition::PowerAdapter,
            started_at: at(start),
            ended_at: at(end),
            reason: EndReason::Completed,
        })
    }

    fn hours(entries: &[Entry], start: i64) -> i64 {
        let start = Timestamp::UNIX_EPOCH + SignedDuration::from_hours(start);
        time_awake(entries, start).as_hours()
    }

    #[test]
    fn two_periods_at_once_count_once() {
        assert_eq!(hours(&[], 0), 0);
        // The order in the history follows the ends.
        let entries = [
            rule(20, 22),
            rule(1, 10),
            rule(3, 5),
            rule(2, 3),
            rule(9, 12),
        ];
        assert_eq!(hours(&entries, 0), 11 + 2);
        assert_eq!(hours(&entries, 4), 8 + 2);
        assert_eq!(hours(&entries, 21), 1);
        assert_eq!(hours(&entries, 30), 0);
        assert_eq!(hours(&[rule(1, 2), rule(2, 3)], 0), 2);
    }
}
