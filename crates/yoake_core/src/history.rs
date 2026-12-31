//! The periods in which the app kept the Mac awake.

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{Afterwards, Condition, EndReason, Record, Session, WorkingRule};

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

/// The session and the rules that keep the Mac awake at one point in time.
///
/// The app saves the value regularly. If the app ends, the saved value shows at the
/// next start what the app could not finish.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unfinished {
    /// The session of the user.
    pub session: Option<Session>,
    /// The rules that keep the Mac awake.
    pub rules: Vec<WorkingRule>,
    /// The time of the value.
    pub seen_at: Timestamp,
}

impl Unfinished {
    /// Returns whether another value differs only in its time.
    pub fn has_same_work(&self, other: &Self) -> bool {
        self.session == other.session && self.rules == other.rules
    }

    /// Returns the periods as entries that ended with the app.
    pub fn entries(&self) -> Vec<Entry> {
        // The clock can show an earlier time after a correction.
        let session = self.session.iter().map(|session| {
            Entry::Session(Record {
                until: session.until.clone(),
                started_at: session.started_at,
                ended_at: self.seen_at.max(session.started_at),
                reason: EndReason::Quit,
                afterwards: Afterwards::Nothing,
            })
        });
        let rules = self.rules.iter().map(|rule| {
            Entry::Rule(RuleRecord {
                condition: rule.condition.clone(),
                started_at: rule.started_at,
                ended_at: self.seen_at.max(rule.started_at),
                reason: EndReason::Quit,
            })
        });
        session.chain(rules).collect()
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
    use crate::{Screen, Until};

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
    fn unfinished_periods_end_with_the_app() {
        let at = |hour| Timestamp::UNIX_EPOCH + SignedDuration::from_hours(hour);
        let unfinished = Unfinished {
            session: Some(Session {
                until: Until::Stopped,
                screen: Screen::StaysOn,
                afterwards: Afterwards::Sleep,
                started_at: at(3),
                deadline: None,
            }),
            rules: vec![WorkingRule {
                id: 1,
                condition: Condition::PowerAdapter,
                started_at: at(1),
            }],
            seen_at: at(5),
        };
        let entries = unfinished.entries();
        let [Entry::Session(session), Entry::Rule(rule)] = &entries[..] else {
            panic!("expected a session and a rule, but got {entries:?}");
        };
        assert_eq!((session.started_at, session.ended_at), (at(3), at(5)));
        assert_eq!(session.reason, EndReason::Quit);
        assert_eq!(session.afterwards, Afterwards::Nothing);
        assert_eq!((rule.started_at, rule.ended_at), (at(1), at(5)));
        assert_eq!(rule.reason, EndReason::Quit);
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
