//! The settings, the history, and the unfinished work that the app keeps between two
//! starts.
//!
//! macOS stores them as JSON in the user defaults of the app. Another version of
//! the app can have saved them, because all versions share the user defaults. An
//! unreadable part must therefore not affect the other parts.

use std::mem;

use gpui_kit::{App, Global};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use yoake_core::{Afterwards, BatteryGuard, Entry, Rule, Screen, Unfinished};
use yoake_macos::{Shortcut, read_text, write_text};

const SETTINGS_KEY: &str = "Settings";
const HISTORY_KEY: &str = "History";
const UNFINISHED_KEY: &str = "Unfinished";
/// The end of the key under which the app keeps an unreadable text.
const BACKUP_SUFFIX: &str = "Backup";
/// The fields without which a rule has no meaning.
const REQUIRED_FIELDS_OF_RULE: [&str; 2] = ["id", "condition"];
/// The largest number of sessions in the history, and also of periods of rules. A
/// rule that often becomes active must not remove the sessions.
///
/// An entry needs about 250 bytes in the memory and in the file, and a session needs up
/// to 1 kB more for the times in which the Mac slept. A complete history needs between
/// 125 kB and 400 kB. The app writes the complete history after each period.
const ENTRIES_OF_EACH_KIND: usize = 250;

/// The lengths of the sessions that the user can start with one click, in
/// minutes, and their names. `None` has no end.
pub const SESSION_LENGTHS: [(Option<u32>, &str); 6] = [
    (Some(15), "15 min"),
    (Some(30), "30 min"),
    (Some(60), "1 hour"),
    (Some(120), "2 hours"),
    (Some(300), "5 hours"),
    (None, "No end"),
];

/// The settings of the user.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// What happens with the displays in a new session.
    pub screen: Screen,
    /// What happens after a new session.
    pub afterwards: Afterwards,
    /// The length of the session that the shortcut starts, in minutes. `None`
    /// has no end.
    pub quick_minutes: Option<u32>,
    /// The shortcut that starts and stops a session in every app.
    pub shortcut: Option<String>,
    /// Whether the menu bar shows the remaining time.
    pub shows_time: bool,
    /// The conditions that keep the Mac awake without a session.
    pub rules: Vec<Rule>,
    pub guard: BatteryGuard,
    /// Whether the app explained its icon.
    pub knows_icon: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            screen: Screen::default(),
            afterwards: Afterwards::default(),
            quick_minutes: Some(60),
            shortcut: None,
            shows_time: true,
            rules: Vec::new(),
            guard: BatteryGuard::default(),
            knows_icon: false,
        }
    }
}

impl Global for Settings {}

impl Settings {
    /// Reads the settings from the user defaults of macOS.
    pub fn load() -> Self {
        read(SETTINGS_KEY, parse_settings).unwrap_or_default()
    }

    /// Returns the shortcut that starts and stops a session.
    pub fn shortcut(&self) -> Option<Shortcut> {
        self.shortcut.as_deref()?.parse().ok()
    }

    /// Adds a rule with a new identifier.
    pub fn add_rule(&mut self, mut rule: Rule) {
        rule.id = self.rules.iter().map(|rule| rule.id).max().unwrap_or(0) + 1;
        self.rules.push(rule);
    }
}

/// Changes the settings and saves them.
pub fn change(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let mut settings = cx.global::<Settings>().clone();
    change(&mut settings);
    if settings == *cx.global::<Settings>() {
        return;
    }
    write(SETTINGS_KEY, &settings);
    cx.set_global(settings);
}

/// Reads the periods in which the app kept the Mac awake, the newest first.
pub fn load_history() -> Vec<Entry> {
    read(HISTORY_KEY, parse_history).unwrap_or_default()
}

/// Adds a period to the history and saves it.
pub fn add_to_history(history: &mut Vec<Entry>, entry: Entry) {
    let kind = mem::discriminant(&entry);
    history.insert(0, entry);
    let same_kind = history.iter().enumerate();
    let mut same_kind = same_kind.filter(|(_, entry)| mem::discriminant(*entry) == kind);
    if let Some((oldest, _)) = same_kind.nth(ENTRIES_OF_EACH_KIND) {
        history.remove(oldest);
    }
    write(HISTORY_KEY, history);
}

/// Removes all periods from the history.
pub fn clear_history(history: &mut Vec<Entry>) {
    history.clear();
    write(HISTORY_KEY, history);
}

/// Reads what kept the Mac awake when the app ended.
pub fn load_unfinished() -> Option<Unfinished> {
    read(UNFINISHED_KEY, parse_unfinished).flatten()
}

/// Saves what keeps the Mac awake. `None` means that the app has no work.
pub fn save_unfinished(unfinished: Option<&Unfinished>) {
    write(UNFINISHED_KEY, &unfinished);
}

fn read<T>(key: &str, parse: fn(&str) -> serde_json::Result<T>) -> Option<T> {
    parse_or_keep(&read_text(key)?, parse, |text| {
        save_text(&format!("{key}{BACKUP_SUFFIX}"), text);
    })
}

/// Passes an unreadable text to `keep`, because the app overwrites it later.
fn parse_or_keep<T>(
    text: &str,
    parse: fn(&str) -> serde_json::Result<T>,
    keep: impl FnOnce(&str),
) -> Option<T> {
    parse(text)
        .inspect_err(|error| {
            log::error!("A saved value is not readable, so the app keeps a copy: {error}");
            keep(text);
        })
        .ok()
}

/// Reads the settings without the unreadable rules. Another unreadable value gets
/// its default.
fn parse_settings(text: &str) -> serde_json::Result<Settings> {
    let mut saved: Map<String, Value> = serde_json::from_str(text)?;
    let rules = saved.remove("rules").map(|rules| {
        parse_items(rules, |rule| {
            parse_fields(serde_json::from_value(rule)?, &REQUIRED_FIELDS_OF_RULE)
        })
    });
    let guard = saved
        .remove("guard")
        .map(|guard| parse_fields(serde_json::from_value(guard)?, &[]));
    Ok(Settings {
        rules: rules.and_then(readable).unwrap_or_default(),
        guard: guard.and_then(readable).unwrap_or_default(),
        ..parse_fields(saved, &[])?
    })
}

/// Reads the history without the unreadable periods.
fn parse_history(text: &str) -> serde_json::Result<Vec<Entry>> {
    parse_items(serde_json::from_str(text)?, serde_json::from_value)
}

fn parse_unfinished(text: &str) -> serde_json::Result<Option<Unfinished>> {
    serde_json::from_str(text)
}

/// Reads the elements of a list, and leaves out the unreadable ones.
fn parse_items<T>(
    list: Value,
    parse: fn(Value) -> serde_json::Result<T>,
) -> serde_json::Result<Vec<T>> {
    let items: Vec<Value> = serde_json::from_value(list)?;
    Ok(items
        .into_iter()
        .filter_map(|item| readable(parse(item)))
        .collect())
}

/// Reads an object, and leaves out each unreadable field that is not required.
/// The type must have a default for these fields.
fn parse_fields<T: DeserializeOwned>(
    saved: Map<String, Value>,
    required: &[&str],
) -> serde_json::Result<T> {
    let parse = |fields: &Map<_, _>| serde_json::from_value(Value::Object(fields.clone()));
    let (mut fields, others): (Map<_, _>, Map<_, _>) = saved
        .into_iter()
        .partition(|(name, _)| required.contains(&name.as_str()));
    let mut value = parse(&fields)?;
    for (name, field) in others {
        fields.insert(name.clone(), field);
        match readable(parse(&fields)) {
            Some(next) => value = next,
            None => {
                fields.remove(&name);
            }
        }
    }
    Ok(value)
}

/// Reports why a part of a saved value is lost.
fn readable<T>(result: serde_json::Result<T>) -> Option<T> {
    result
        .inspect_err(|error| log::warn!("A part of a saved value is not readable: {error}"))
        .ok()
}

fn write(key: &str, value: &(impl Serialize + ?Sized)) {
    match serde_json::to_string(value) {
        Ok(text) => save_text(key, &text),
        Err(error) => log::error!("Cannot save {key}: {error}"),
    }
}

fn save_text(key: &str, text: &str) {
    // A test must not replace the values of a developer.
    if !cfg!(test) {
        write_text(key, text);
    }
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;
    use serde_json::json;
    use yoake_core::{
        Condition, EndReason, MOST_SLEEPS, Objection, Session, Sleep, Until, WorkingRule,
    };

    use super::*;

    fn rule() -> Rule {
        Rule {
            id: 0,
            condition: Condition::PowerAdapter,
            screen: Screen::MayTurnOff,
            is_enabled: true,
        }
    }

    #[test]
    fn settings_of_an_older_version_stay_readable() {
        let text = r#"{
            "shows_time": false,
            "guard": {"needs_adapter": true},
            "rules": [{"id": 4, "condition": "PowerAdapter"}]
        }"#;
        let expected = Settings {
            shows_time: false,
            guard: BatteryGuard {
                needs_adapter: true,
                ..BatteryGuard::default()
            },
            rules: vec![Rule { id: 4, ..rule() }],
            ..Settings::default()
        };
        assert_eq!(parse_settings(text).unwrap(), expected);
        assert_eq!(parse_settings("{}").unwrap(), Settings::default());
    }

    /// Returns settings in which every value differs from its default.
    fn changed_settings() -> Settings {
        Settings {
            screen: Screen::StaysOn,
            afterwards: Afterwards::Sleep,
            quick_minutes: None,
            shortcut: Some("cmd-shift-y".to_owned()),
            shows_time: false,
            rules: vec![
                Rule { id: 1, ..rule() },
                Rule {
                    id: 2,
                    condition: Condition::CommandRuns("make".to_owned()),
                    screen: Screen::StaysOn,
                    is_enabled: false,
                },
            ],
            guard: BatteryGuard {
                minimum_charge: None,
                respects_low_power_mode: true,
                needs_adapter: true,
            },
            knows_icon: true,
        }
    }

    #[test]
    fn an_unreadable_part_does_not_affect_the_others() {
        let settings = changed_settings();
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(parse_settings(&saved.to_string()).unwrap(), settings);
        let default = Settings::default();

        type Expect = fn(&mut Settings, &Settings);
        let cases: [(&str, Value, Expect); 9] = [
            ("/rules/0/condition", json!({"Moon": 1}), |settings, _| {
                settings.rules.remove(0);
            }),
            ("/rules/0", json!(5), |settings, _| {
                settings.rules.remove(0);
            }),
            ("/rules/1/screen", json!("Dims"), |settings, _| {
                settings.rules[1].screen = Screen::default();
            }),
            ("/rules/1/is_enabled", json!(null), |settings, _| {
                settings.rules[1].is_enabled = true;
            }),
            ("/rules", json!("none"), |settings, _| {
                settings.rules.clear();
            }),
            ("/guard/minimum_charge", json!(-1), |settings, default| {
                settings.guard.minimum_charge = default.guard.minimum_charge;
            }),
            ("/guard", json!(true), |settings, default| {
                settings.guard = default.guard;
            }),
            ("/quick_minutes", json!("long"), |settings, default| {
                settings.quick_minutes = default.quick_minutes;
            }),
            ("/afterwards", json!("Restart"), |settings, default| {
                settings.afterwards = default.afterwards;
            }),
        ];
        for (field, value, expect) in cases {
            let mut saved = saved.clone();
            *saved.pointer_mut(field).unwrap() = value;
            let mut expected = settings.clone();
            expect(&mut expected, &default);
            let result = parse_settings(&saved.to_string()).unwrap();
            assert_eq!(result, expected, "{field}");
        }
    }

    #[test]
    fn the_settings_of_a_newer_version_stay_readable() {
        let mut saved = serde_json::to_value(changed_settings()).unwrap();
        for object in ["", "/rules/0", "/guard"] {
            saved.pointer_mut(object).unwrap()["new"] = json!([1]);
        }
        let result = parse_settings(&saved.to_string()).unwrap();
        assert_eq!(result, changed_settings());
    }

    #[test]
    fn an_unreadable_session_does_not_delete_the_history() {
        let history = crate::fixtures::history();
        let mut saved = serde_json::to_value(&history).unwrap();
        saved[0]["until"] = json!({"Moon": 1});
        let result = parse_history(&saved.to_string()).unwrap();
        assert_eq!(result, history[1..]);
    }

    #[test]
    fn the_history_of_an_older_version_stays_readable() {
        let text = r#"[{
            "until": {"ProcessEnds": {"id": {"number": 7, "started_at": 5}, "name": "make"}},
            "started_at": "2026-12-29T10:00:00Z",
            "ended_at": "2026-12-29T10:30:00Z",
            "reason": {"Battery": {"LowCharge": 20}},
            "afterwards": "Nothing"
        }]"#;
        let history = parse_history(text).unwrap();
        let [Entry::Session(record)] = &history[..] else {
            panic!("the history has one session, but got {history:?}");
        };
        assert_eq!(crate::awake::describe(&record.until), "Until make ends");
        assert_eq!(record.reason, EndReason::Battery(Objection::LowCharge(20)));
    }

    #[test]
    fn the_history_keeps_both_kinds() {
        let text = serde_json::to_string(&crate::fixtures::history()).unwrap();
        assert_eq!(parse_history(&text).unwrap(), crate::fixtures::history());
    }

    #[test]
    fn the_unfinished_work_stays_readable() {
        let started_at = crate::fixtures::now().timestamp();
        let sleep = Sleep {
            started_at,
            ended_at: started_at + SignedDuration::from_mins(5),
        };
        let unfinished = Unfinished {
            session: Some(Session {
                until: Until::Time(started_at + SignedDuration::from_hours(1)),
                screen: Screen::StaysOn,
                afterwards: Afterwards::Sleep,
                started_at,
                deadline: Some(SignedDuration::from_hours(9)),
                sleeps: vec![sleep],
            }),
            rules: vec![WorkingRule {
                id: 1,
                condition: Condition::PowerAdapter,
                started_at,
            }],
            seen_at: started_at,
        };
        for value in [Some(unfinished), None] {
            let text = serde_json::to_string(&value).unwrap();
            assert_eq!(parse_unfinished(&text).unwrap(), value);
        }
    }

    #[test]
    fn a_frequent_rule_does_not_remove_the_sessions() {
        let entries = crate::fixtures::history();
        let is_rule = |entry: &Entry| matches!(entry, Entry::Rule(_));
        let rule = entries.iter().find(|entry| is_rule(entry)).unwrap();
        let session = entries.iter().find(|entry| !is_rule(entry)).unwrap();
        let mut history = Vec::new();
        add_to_history(&mut history, session.clone());
        for _ in 0..ENTRIES_OF_EACH_KIND + 5 {
            add_to_history(&mut history, rule.clone());
        }
        assert_eq!(history.len(), ENTRIES_OF_EACH_KIND + 1);
        assert_eq!(history.last(), Some(session));
        for _ in 0..ENTRIES_OF_EACH_KIND {
            add_to_history(&mut history, session.clone());
        }
        assert_eq!(history.len(), 2 * ENTRIES_OF_EACH_KIND);
        let size = |history: &Vec<Entry>| serde_json::to_string(history).unwrap().len();
        let without_sleep = size(&history);
        assert!(without_sleep < 150_000, "{without_sleep} bytes");
        for entry in &mut history {
            if let Entry::Session(record) = entry {
                let sleep = Sleep {
                    started_at: record.started_at,
                    ended_at: record.ended_at,
                };
                record.sleeps = vec![sleep; MOST_SLEEPS];
            }
        }
        let with_sleep = size(&history);
        assert!(with_sleep < 400_000, "{with_sleep} bytes");
    }

    #[test]
    fn the_app_keeps_a_text_that_is_not_readable() {
        fn kept<T>(text: &str, parse: fn(&str) -> serde_json::Result<T>) -> Option<String> {
            let mut copy = None;
            let value = parse_or_keep(text, parse, |text| copy = Some(text.to_owned()));
            assert_eq!(value.is_none(), copy.is_some());
            copy
        }
        for text in ["{\"screen\":", "[]", ""] {
            assert_eq!(kept(text, parse_settings).as_deref(), Some(text));
        }
        assert_eq!(kept("{}", parse_history).as_deref(), Some("{}"));
        assert_eq!(kept("{}", parse_settings), None);
        assert_eq!(kept("[1]", parse_history), None);
    }

    #[test]
    fn a_new_rule_gets_an_unused_identifier() {
        let mut settings = Settings::default();
        settings.add_rule(rule());
        settings.add_rule(rule());
        settings.rules.remove(0);
        settings.add_rule(rule());
        let identifiers: Vec<u32> = settings.rules.iter().map(|rule| rule.id).collect();
        assert_eq!(identifiers, [2, 3]);
    }
}
