//! Plain words for the programs that prevent the sleep of the Mac.

use std::{cmp::Reverse, collections::BTreeMap};

use jiff::Timestamp;

use crate::words::join;

/// A request of a program that macOS stays awake. macOS calls it a power
/// assertion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assertion {
    /// The number of the process that made the request.
    pub process: i32,
    /// The name of the process.
    pub process_name: String,
    /// The app that contains the process.
    pub app_name: Option<String>,
    /// The effect.
    pub kind: AssertionKind,
    /// The name that the program gave to the request.
    pub name: String,
    /// The explanation that the program gave.
    pub reason: Option<String>,
    /// The name of the process that the request is for.
    pub on_behalf_of: Option<String>,
    /// The time of the request.
    pub created_at: Option<Timestamp>,
}

/// The effect of a power assertion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AssertionKind {
    /// The Mac does not sleep because the user is idle.
    Idle,
    /// The Mac does not sleep, even if the user closes the lid with a power
    /// adapter.
    System,
    /// The displays do not turn off.
    Display,
}

/// Explains why a program keeps the Mac awake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Explanation {
    /// The process, for the icon of its app.
    pub process: i32,
    /// The name of the app or the process.
    pub owner: String,
    /// The strongest effect of all requests of the process.
    pub kind: AssertionKind,
    /// The reason in plain words, such as "A command in a terminal asked for it".
    pub reason: String,
    /// The time of the first request.
    pub since: Option<Timestamp>,
}

/// Explains the requests of all programs except this app.
///
/// The result has one entry for each process. It leaves out requests that belong
/// to the normal work of macOS, for example that the Mac is awake while a display
/// is on or while the user types.
///
/// The strongest effect is the first. The order is otherwise alphabetical.
pub fn explain(assertions: &[Assertion], own_process: i32) -> Vec<Explanation> {
    let mut requests: BTreeMap<i32, Vec<&Assertion>> = BTreeMap::new();
    for assertion in assertions {
        if assertion.process != own_process && !is_normal(assertion) {
            requests
                .entry(assertion.process)
                .or_default()
                .push(assertion);
        }
    }
    let mut explanations: Vec<_> = requests
        .into_iter()
        .filter_map(|(process, requests)| explain_process(process, requests))
        .collect();
    explanations.sort_by_cached_key(|explanation| {
        (
            Reverse(explanation.kind),
            explanation.owner.to_lowercase(),
            explanation.process,
        )
    });
    explanations
}

/// Returns whether a request belongs to the normal work of macOS.
fn is_normal(assertion: &Assertion) -> bool {
    let name = assertion.name.to_lowercase();
    match assertion.process_name.as_str() {
        "powerd" => name.contains("while display is on"),
        // Each key and click makes a request.
        "WindowServer" => name.contains("iohideventsystem"),
        _ => false,
    }
}

/// Explains the requests of one process. The strongest request with a known
/// purpose gives the reason.
fn explain_process(process: i32, mut requests: Vec<&Assertion>) -> Option<Explanation> {
    requests.sort_by_key(|request| (Reverse(request.kind), request.created_at));
    let strongest = *requests.first()?;
    let purpose = requests.iter().find_map(|request| Purpose::of(request));
    Some(Explanation {
        process,
        owner: strongest
            .app_name
            .as_ref()
            .unwrap_or(&strongest.process_name)
            .clone(),
        kind: strongest.kind,
        reason: match purpose {
            Some(purpose) => purpose.reason_of(&requests),
            None => own_words(strongest),
        },
        since: requests
            .iter()
            .filter_map(|request| request.created_at)
            .min(),
    })
}

/// Returns the text of the program for a request with an unknown purpose.
fn own_words(request: &Assertion) -> String {
    [Some(request.name.as_str()), request.reason.as_deref()]
        .into_iter()
        .flatten()
        .find(|text| !text.trim().is_empty())
        .unwrap_or("The program gave no reason")
        .to_owned()
}

/// A known purpose of a request.
struct Purpose {
    /// The first words of the names of the processes or apps. An empty list
    /// contains all programs.
    programs: &'static [&'static str],
    /// Parts of the name of the request in lowercase. An empty list contains all
    /// requests.
    requests: &'static [&'static str],
    reason: &'static str,
    /// The start and the end of the reason if the request is for other processes.
    /// Their names are between both parts.
    reason_for_others: Option<(&'static str, &'static str)>,
}

impl Purpose {
    const fn of_programs(programs: &'static [&'static str], reason: &'static str) -> Self {
        Self {
            programs,
            requests: &[],
            reason,
            reason_for_others: None,
        }
    }

    const fn of_requests(requests: &'static [&'static str], reason: &'static str) -> Self {
        Self {
            programs: &[],
            requests,
            reason,
            reason_for_others: None,
        }
    }

    const fn for_others(self, start: &'static str, end: &'static str) -> Self {
        Self {
            reason_for_others: Some((start, end)),
            ..self
        }
    }

    /// Returns the first purpose that fits.
    fn of(request: &Assertion) -> Option<&'static Self> {
        PURPOSES.iter().find(|purpose| purpose.fits(request))
    }

    fn fits(&self, request: &Assertion) -> bool {
        let name = request.name.to_lowercase();
        let is_program = |start: &&str| {
            [Some(&request.process_name), request.app_name.as_ref()]
                .into_iter()
                .flatten()
                .any(|program| starts_with_words(program, start))
        };
        (self.programs.is_empty() || self.programs.iter().any(is_program))
            && (self.requests.is_empty() || self.requests.iter().any(|part| name.contains(part)))
    }

    fn reason_of(&self, requests: &[&Assertion]) -> String {
        let mut others: Vec<&str> = Vec::new();
        for request in requests {
            if let Some(other) = request.on_behalf_of.as_deref()
                && !others.contains(&other)
                && self.fits(request)
            {
                others.push(other);
            }
        }
        match self.reason_for_others {
            Some((start, end)) if !others.is_empty() => {
                format!("{start}{}{end}", join(&others))
            }
            _ => self.reason.to_owned(),
        }
    }
}

/// Returns whether `text` starts with complete words. `Arc` is not the start of
/// `Archive Utility`.
fn starts_with_words(text: &str, words: &str) -> bool {
    text.strip_prefix(words)
        .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
}

/// The known purposes. The first one that fits has priority, so the programs are
/// before the general names of requests.
static PURPOSES: [Purpose; 19] = [
    Purpose::of_programs(&["caffeinate"], "A command in a terminal asked for it")
        .for_others("A command keeps the Mac awake until ", " ends"),
    Purpose::of_programs(&["coreaudiod"], "Sound plays or records")
        .for_others("Sound plays or records for ", ""),
    Purpose::of_programs(&["backupd"], "Time Machine makes a backup"),
    Purpose::of_programs(
        &[
            "InstallAssistant",
            "installd",
            "mobileassetd",
            "softwareupdated",
            "system_installd",
        ],
        "macOS downloads or installs an update",
    ),
    Purpose::of_programs(
        &["sharingd"],
        "Handoff or AirDrop works with a device nearby",
    ),
    Purpose::of_programs(
        &["mediaanalysisd", "photoanalysisd", "photolibraryd"],
        "Photos analyzes the photo library",
    ),
    Purpose::of_programs(
        &["ARDAgent", "ScreensharingAgent", "screensharingd"],
        "Another computer shows the screen of this Mac",
    ),
    Purpose::of_programs(&["bluetoothd"], "A Bluetooth device is in use"),
    Purpose::of_programs(
        &["Xcode", "testmanagerd", "xcodebuild"],
        "Xcode builds, tests, or runs an app",
    ),
    Purpose::of_programs(&["Docker", "com.docker"], "Docker runs containers"),
    Purpose::of_programs(
        &[
            "FaceTime",
            "MSTeams",
            "Microsoft Teams",
            "Webex",
            "avconferenced",
            "zoom.us",
        ],
        "A meeting or a call is in progress",
    ),
    Purpose::of_requests(&["download"], "A download is in progress"),
    Purpose::of_programs(
        &["appstoreagent", "nsurlsessiond", "storedownloadd"],
        "A download is in progress",
    )
    .for_others("A download is in progress for ", ""),
    Purpose::of_requests(
        &["peerconnection", "webrtc"],
        "A call or another live connection is open",
    ),
    Purpose::of_requests(
        &["capturing", "recording"],
        "The camera, the microphone, or the screen is recorded",
    ),
    Purpose::of_requests(&["video"], "A video plays"),
    Purpose::of_requests(
        &["audio", "media", "music", "playback"],
        "Sound or a video plays",
    ),
    Purpose::of_programs(
        &[
            "Arc",
            "Brave Browser",
            "Firefox",
            "Google Chrome",
            "Microsoft Edge",
            "Safari",
            "com.apple.WebKit",
            "firefox",
        ],
        "A web page is active",
    ),
    // macOS makes these requests for apps that work without a window.
    Purpose::of_programs(&["runningboardd"], "An app works in the background")
        .for_others("Work in the background continues for ", ""),
];

#[cfg(test)]
mod tests {
    use super::*;

    const OWN_PROCESS: i32 = 1;

    fn assertion(process: i32, process_name: &str, kind: AssertionKind, name: &str) -> Assertion {
        Assertion {
            process,
            process_name: process_name.to_owned(),
            app_name: None,
            kind,
            name: name.to_owned(),
            reason: None,
            on_behalf_of: None,
            created_at: None,
        }
    }

    fn idle(process_name: &str, name: &str) -> Assertion {
        assertion(2, process_name, AssertionKind::Idle, name)
    }

    fn reason(assertion: Assertion) -> String {
        let explanations = explain(&[assertion], OWN_PROCESS);
        let [explanation] = &explanations[..] else {
            panic!("one request has one explanation");
        };
        explanation.reason.clone()
    }

    #[test]
    fn leaves_out_the_normal_work_and_this_app() {
        let assertions = [
            idle("powerd", "Powerd - Prevent sleep while display is on"),
            assertion(
                3,
                "WindowServer",
                AssertionKind::Display,
                "com.apple.iohideventsystem.queue.tickle serviceID:1",
            ),
            assertion(OWN_PROCESS, "yoake", AssertionKind::Idle, "cargo build"),
        ];
        assert_eq!(explain(&assertions, OWN_PROCESS), []);
    }

    #[test]
    fn explains_common_requests() {
        for (process, name, expected) in [
            (
                "caffeinate",
                "caffeinate command-line tool",
                "A command in a terminal asked for it",
            ),
            ("backupd-helper", "x", "Time Machine makes a backup"),
            ("Google Chrome", "Video Wake Lock", "A video plays"),
            ("Google Chrome", "Playing audio", "Sound or a video plays"),
            (
                "Google Chrome",
                "WebRTC has active PeerConnections",
                "A call or another live connection is open",
            ),
            ("Safari", "x", "A web page is active"),
            ("zoom.us", "Video", "A meeting or a call is in progress"),
            ("com.docker.backend", "x", "Docker runs containers"),
        ] {
            assert_eq!(reason(idle(process, name)), expected, "{process}: {name}");
        }
    }

    #[test]
    fn an_unknown_request_keeps_its_text() {
        assert_eq!(reason(idle("tool", "Render frames")), "Render frames");
        assert_eq!(reason(idle("Archive Utility", "Expand")), "Expand");
        let mut unnamed = idle("tool", "");
        assert_eq!(reason(unnamed.clone()), "The program gave no reason");
        unnamed.reason = Some("Render frames".to_owned());
        assert_eq!(reason(unnamed), "Render frames");
    }

    #[test]
    fn names_the_process_that_the_request_is_for() {
        let mut command = idle("caffeinate", "caffeinate command-line tool");
        command.on_behalf_of = Some("make".to_owned());
        assert_eq!(
            reason(command.clone()),
            "A command keeps the Mac awake until make ends"
        );

        let sound = |other: &str| Assertion {
            on_behalf_of: Some(other.to_owned()),
            ..idle("coreaudiod", "com.apple.audio.context.preventuseridlesleep")
        };
        let explanations = explain(&[sound("Music"), sound("Safari"), sound("Music")], 1);
        assert_eq!(explanations.len(), 1);
        assert_eq!(
            explanations[0].reason,
            "Sound plays or records for Music and Safari"
        );
    }

    #[test]
    fn combines_the_requests_of_a_process() {
        let time = |second| Some(Timestamp::constant(second, 0));
        let mut first = assertion(5, "Helper", AssertionKind::Idle, "Playing audio");
        first.app_name = Some("Browser".to_owned());
        first.created_at = time(10);
        let mut second = assertion(5, "Helper", AssertionKind::Display, "Unknown");
        second.app_name = Some("Browser".to_owned());
        second.created_at = time(20);
        let explanation = Explanation {
            process: 5,
            owner: "Browser".to_owned(),
            kind: AssertionKind::Display,
            reason: "Sound or a video plays".to_owned(),
            since: time(10),
        };
        assert_eq!(explain(&[second, first], OWN_PROCESS), [explanation]);
    }

    #[test]
    fn the_strongest_effect_is_the_first() {
        let assertions = [
            assertion(2, "b", AssertionKind::Idle, "x"),
            assertion(3, "A", AssertionKind::Idle, "x"),
            assertion(4, "c", AssertionKind::Display, "x"),
        ];
        let owners: Vec<_> = explain(&assertions, OWN_PROCESS)
            .into_iter()
            .map(|explanation| explanation.owner)
            .collect();
        assert_eq!(owners, ["c", "A", "b"]);
    }
}
