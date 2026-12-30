//! Commands from scripts and other apps in the form of an address.
//!
//! | Address | Effect |
//! | --- | --- |
//! | `yoake://start` | Starts a session without an end |
//! | `yoake://start?for=90m` | Starts a session for a duration. `2h`, `45m`, `30s`, and `1h30m` are possible |
//! | `yoake://start?until=23:30` | Starts a session until the next time with this value |
//! | `yoake://start?pid=4242` | Starts a session until the process ends |
//! | `yoake://start?app=com.apple.dt.Xcode` | Starts a session until the app quits |
//! | `yoake://start?quiet=10m` | Starts a session until the Mac has little work for this duration |
//! | `yoake://stop` | Allows the Mac to sleep |
//!
//! `screen=on` keeps the displays on. `then=sleep` lets the Mac sleep after the
//! end.

use std::str::FromStr;

use jiff::{SignedDuration, civil::Time};

use crate::{Afterwards, Screen};

/// A command from another program.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Starts a session.
    Start(StartRequest),
    /// Allows the Mac to sleep.
    Stop,
}

/// The session that another program wants to start.
#[derive(Clone, Debug, PartialEq)]
pub struct StartRequest {
    /// The end of the session.
    pub until: UntilRequest,
    /// What happens with the displays. `None` uses the setting of the user.
    pub screen: Option<Screen>,
    /// What happens after the session.
    pub afterwards: Afterwards,
}

/// The end of a session in a request.
#[derive(Clone, Debug, PartialEq)]
pub enum UntilRequest {
    /// The user stops the session.
    Stopped,
    /// A duration passes.
    For(SignedDuration),
    /// The clock shows this time.
    Clock(Time),
    /// The process with this number ends.
    Process(i32),
    /// The app with this bundle identifier quits.
    App(String),
    /// The Mac has little work for this number of minutes.
    Quiet(u32),
}

/// Explains why an address is not a command, and how to correct it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RequestError {
    /// The address has another scheme or an unknown command.
    #[error("Yoake does not know the command {0}. Use yoake://start or yoake://stop")]
    UnknownCommand(String),
    /// A part after the question mark is unknown.
    #[error("The option {0} is not possible here. Remove it, or correct its name")]
    UnknownOption(String),
    /// A value has the wrong format.
    #[error("The value “{value}” of the option {option} is not valid. {}", correction(.option))]
    InvalidValue {
        /// The name of the option.
        option: String,
        /// The value.
        value: String,
    },
    /// The address contains two different ends.
    #[error("A session has only one end. Use only one of for, until, pid, app, and quiet")]
    TwoEnds,
    /// The address contains the same option twice.
    #[error("The option {0} appears more than once. Remove the repeated option")]
    RepeatedOption(String),
}

/// The options and a valid value for each.
const EXAMPLES: [(&str, &str); 7] = [
    ("for", "1h30m"),
    ("until", "23:30"),
    ("pid", "4242"),
    ("app", "com.apple.dt.Xcode"),
    ("quiet", "10m"),
    ("screen", "on"),
    ("then", "sleep"),
];

/// Explains how to correct the value of an option.
fn correction(option: &str) -> String {
    match EXAMPLES.iter().find(|(name, _)| *name == option) {
        Some((name, value)) => format!("Write it as in {name}={value}"),
        None => "Remove the option".to_owned(),
    }
}

/// The start of each address.
const SCHEME: &str = "yoake://";
const SECONDS_PER_MINUTE: i64 = 60;
/// The longest duration of a session. The limit keeps the end in the range of
/// the calendar.
const LONGEST_DURATION: SignedDuration = SignedDuration::from_hours(365 * 24);

impl Request {
    /// Reads an address that starts with `yoake://`.
    ///
    /// # Errors
    ///
    /// Returns an error if the address is not a complete command. The app must
    /// not guess the intention of a script.
    pub fn from_url(url: &str) -> Result<Self, RequestError> {
        let unknown_command = || RequestError::UnknownCommand(url.to_owned());
        let command = url
            .split_at_checked(SCHEME.len())
            .and_then(|(scheme, command)| scheme.eq_ignore_ascii_case(SCHEME).then_some(command))
            .ok_or_else(unknown_command)?;
        let (command, options) = command.split_once('?').unwrap_or((command, ""));
        let options = options_of(options)?;
        match command.strip_suffix('/').unwrap_or(command) {
            "start" => StartRequest::from_options(options).map(Self::Start),
            "stop" => match options.into_iter().next() {
                None => Ok(Self::Stop),
                Some((option, _)) => Err(RequestError::UnknownOption(option)),
            },
            _ => Err(unknown_command()),
        }
    }
}

impl StartRequest {
    fn from_options(options: Vec<(String, String)>) -> Result<Self, RequestError> {
        let mut request = Self {
            until: UntilRequest::Stopped,
            screen: None,
            afterwards: Afterwards::Nothing,
        };
        for (option, value) in options {
            let end = match option.as_str() {
                "for" => duration(&value).map(UntilRequest::For),
                "until" => clock(&value).map(UntilRequest::Clock),
                "pid" => positive_number(&value).map(UntilRequest::Process),
                "app" => is_bundle_identifier(&value).then(|| UntilRequest::App(value.clone())),
                "quiet" => whole_minutes(&value).map(UntilRequest::Quiet),
                "screen" if value == "on" => {
                    request.screen = Some(Screen::StaysOn);
                    continue;
                }
                "then" if value == "sleep" => {
                    request.afterwards = Afterwards::Sleep;
                    continue;
                }
                "screen" | "then" => None,
                _ => return Err(RequestError::UnknownOption(option)),
            };
            let Some(end) = end else {
                return Err(RequestError::InvalidValue { option, value });
            };
            if request.until != UntilRequest::Stopped {
                return Err(RequestError::TwoEnds);
            }
            request.until = end;
        }
        Ok(request)
    }
}

/// Splits the part after the question mark into names and values. A name without
/// a value has an empty value, which no option accepts.
fn options_of(text: &str) -> Result<Vec<(String, String)>, RequestError> {
    let mut options: Vec<(String, String)> = Vec::new();
    if text.is_empty() {
        return Ok(options);
    }
    for part in text.split('&') {
        let (name, value) = part.split_once('=').unwrap_or((part, ""));
        let name = decode(name).ok_or_else(|| RequestError::UnknownOption(name.to_owned()))?;
        let Some(value) = decode(value) else {
            return Err(RequestError::InvalidValue {
                option: name,
                value: value.to_owned(),
            });
        };
        if options.iter().any(|(existing, _)| *existing == name) {
            return Err(RequestError::RepeatedOption(name));
        }
        options.push((name, value));
    }
    Ok(options)
}

/// Decodes `%` followed by two hexadecimal digits.
fn decode(text: &str) -> Option<String> {
    let mut parts = text.split('%');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    for part in parts {
        let (digits, rest) = part.as_bytes().split_first_chunk::<2>()?;
        let digit = |index: usize| char::from(digits[index]).to_digit(16);
        bytes.push(u8::try_from(digit(0)? * 16 + digit(1)?).ok()?);
        bytes.extend(rest);
    }
    String::from_utf8(bytes).ok()
}

/// Reads a duration such as `1h30m`. Each unit appears at most once, and the
/// largest unit is the first.
fn duration(text: &str) -> Option<SignedDuration> {
    const UNITS: [(char, i64); 3] = [('h', 3_600), ('m', SECONDS_PER_MINUTE), ('s', 1)];
    let mut rest = text;
    let mut seconds = 0_i64;
    for (unit, length) in UNITS {
        if let Some((number, next)) = rest.split_once(unit) {
            let number: i64 = number_of(number)?;
            seconds = seconds.checked_add(number.checked_mul(length)?)?;
            rest = next;
        }
    }
    let duration = SignedDuration::from_secs(seconds);
    (rest.is_empty() && seconds > 0 && duration <= LONGEST_DURATION).then_some(duration)
}

fn whole_minutes(text: &str) -> Option<u32> {
    let seconds = duration(text)?.as_secs();
    (seconds % SECONDS_PER_MINUTE == 0)
        .then_some(seconds / SECONDS_PER_MINUTE)
        .and_then(|minutes| u32::try_from(minutes).ok())
}

/// Reads a time such as `23:30` or `7:05`.
fn clock(text: &str) -> Option<Time> {
    let (hour, minute) = text.split_once(':')?;
    if hour.len() > 2 || minute.len() != 2 {
        return None;
    }
    Time::new(number_of(hour)?, number_of(minute)?, 0, 0).ok()
}

fn positive_number(text: &str) -> Option<i32> {
    number_of(text).filter(|number| *number > 0)
}

/// Reads a number that contains only digits. The standard parser also accepts a
/// sign.
fn number_of<T: FromStr>(text: &str) -> Option<T> {
    text.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| text.parse().ok())?
}

fn is_bundle_identifier(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-._".contains(character))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(options: &str) -> Result<StartRequest, RequestError> {
        match Request::from_url(&format!("yoake://start?{options}"))? {
            Request::Start(request) => Ok(request),
            Request::Stop => unreachable!("the command is a start"),
        }
    }

    fn until(options: &str) -> UntilRequest {
        start(options).unwrap().until
    }

    fn invalid(option: &str, value: &str) -> RequestError {
        RequestError::InvalidValue {
            option: option.to_owned(),
            value: value.to_owned(),
        }
    }

    #[test]
    fn reads_commands_without_options() {
        let endless = Request::Start(StartRequest {
            until: UntilRequest::Stopped,
            screen: None,
            afterwards: Afterwards::Nothing,
        });
        for url in ["yoake://start", "yoake://start/", "YOAKE://start?"] {
            assert_eq!(Request::from_url(url), Ok(endless.clone()), "{url}");
        }
        assert_eq!(Request::from_url("yoake://stop"), Ok(Request::Stop));
    }

    #[test]
    fn reads_each_end() {
        let minutes = |minutes| UntilRequest::For(SignedDuration::from_mins(minutes));
        assert_eq!(until("for=90m"), minutes(90));
        assert_eq!(until("for=2h"), minutes(120));
        assert_eq!(until("for=1h30m"), minutes(90));
        let half_minute = UntilRequest::For(SignedDuration::from_secs(30));
        assert_eq!(until("for=30s"), half_minute);
        let clock = |hour, minute| UntilRequest::Clock(Time::constant(hour, minute, 0, 0));
        assert_eq!(until("until=23:30"), clock(23, 30));
        assert_eq!(until("until=7:05"), clock(7, 5));
        assert_eq!(until("pid=4242"), UntilRequest::Process(4242));
        let xcode = UntilRequest::App("com.apple.dt.Xcode".to_owned());
        assert_eq!(until("app=com.apple.dt.Xcode"), xcode);
        assert_eq!(until("quiet=10m"), UntilRequest::Quiet(10));
        assert_eq!(until("quiet=1h"), UntilRequest::Quiet(60));
    }

    #[test]
    fn combines_an_end_with_the_other_options() {
        let request = start("then=sleep&for=1h&screen=on").unwrap();
        assert_eq!(
            request.until,
            UntilRequest::For(SignedDuration::from_hours(1))
        );
        assert_eq!(request.screen, Some(Screen::StaysOn));
        assert_eq!(request.afterwards, Afterwards::Sleep);
    }

    #[test]
    fn decodes_the_percent_sign() {
        assert_eq!(until("until=23%3A30"), until("until=23:30"));
        assert_eq!(until("%66or=1h"), until("for=1h"));
        for value in ["1%", "1%6", "1%zz", "%ff", "1%+8"] {
            assert_eq!(start(&format!("for={value}")), Err(invalid("for", value)));
        }
    }

    #[test]
    fn rejects_invalid_values() {
        for (option, values) in [
            (
                "for",
                &[
                    "",
                    "0",
                    "0m",
                    "90",
                    "-5m",
                    "+5m",
                    "1.5h",
                    "30m1h",
                    "1h1h",
                    "m",
                    "5 m",
                    "8761h",
                    "9223372036854775807h",
                ] as &[&str],
            ),
            (
                "until",
                &[
                    "", "24:00", "12:60", "1230", "12:5", "012:30", ":30", "+1:30",
                ],
            ),
            ("pid", &["", "0", "-1", "+1", "1x", "2147483648"]),
            ("app", &["", "com.example app", "com/example"]),
            ("quiet", &["", "0m", "30s", "90s", "10"]),
            ("screen", &["", "off", "ON"]),
            ("then", &["", "nothing"]),
        ] {
            for value in values {
                assert_eq!(
                    start(&format!("{option}={value}")),
                    Err(invalid(option, value))
                );
            }
        }
        assert_eq!(start("for"), Err(invalid("for", "")));
    }

    #[test]
    fn rejects_unclear_addresses() {
        let unknown = |option: &str| Err(RequestError::UnknownOption(option.to_owned()));
        assert_eq!(start("time=5m"), unknown("time"));
        assert_eq!(start("for=5m&"), unknown(""));
        assert_eq!(start("FOR=5m"), unknown("FOR"));
        let stop = Request::from_url("yoake://stop?for=5m");
        assert_eq!(stop, Err(RequestError::UnknownOption("for".to_owned())));

        assert_eq!(start("for=5m&pid=3"), Err(RequestError::TwoEnds));
        for options in ["for=5m&for=5m", "screen=on&screen=on"] {
            let result = start(options);
            assert!(matches!(result, Err(RequestError::RepeatedOption(_))));
        }

        for url in [
            "",
            "yoake:",
            "yoake://",
            "yoake://pause",
            "other://start",
            "日本語日本語",
        ] {
            let error = RequestError::UnknownCommand(url.to_owned());
            assert_eq!(Request::from_url(url), Err(error));
        }
    }

    #[test]
    fn each_error_explains_the_correction() {
        for (url, message) in [
            (
                "yoake://pause",
                "Yoake does not know the command yoake://pause. Use yoake://start or yoake://stop",
            ),
            (
                "yoake://stop?for=5m",
                "The option for is not possible here. Remove it, or correct its name",
            ),
            (
                "yoake://start?for=90",
                "The value “90” of the option for is not valid. Write it as in for=1h30m",
            ),
            (
                "yoake://start?screen=off",
                "The value “off” of the option screen is not valid. Write it as in screen=on",
            ),
            (
                "yoake://start?time=%zz",
                "The value “%zz” of the option time is not valid. Remove the option",
            ),
            (
                "yoake://start?for=5m&pid=3",
                "A session has only one end. Use only one of for, until, pid, app, and quiet",
            ),
            (
                "yoake://start?for=5m&for=5m",
                "The option for appears more than once. Remove the repeated option",
            ),
        ] {
            let error = Request::from_url(url).unwrap_err();
            assert_eq!(error.to_string(), message);
        }
    }

    #[test]
    fn each_example_is_valid() {
        for (option, value) in EXAMPLES {
            assert!(start(&format!("{option}={value}")).is_ok(), "{option}");
        }
    }
}
