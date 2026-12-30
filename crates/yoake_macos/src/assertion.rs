//! Requests that macOS stays awake.

use std::ptr::{self, NonNull};

use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString};
use objc2_io_kit::{
    IOPMAssertionCreateWithDescription, IOPMAssertionID, IOPMAssertionRelease,
    IOPMCopyAssertionsByProcess, kIOReturnSuccess,
};
use yoake_core::{Assertion, AssertionKind, Screen};

use crate::{
    Error,
    process::{app_name, display_name, executable_name},
    properties::{self, Properties},
};

// The keys and types from `pwr_mgt/IOPMLib.h`. The bindings lack them because
// the header defines them as macros.
const TYPE: &str = "AssertType";
const LEVEL: &str = "AssertLevel";
const NAME: &str = "AssertName";
const DETAILS: &str = "Details";
const HUMAN_READABLE_REASON: &str = "HumanReadableReason";
const PREVENT_IDLE_SYSTEM_SLEEP: &str = "PreventUserIdleSystemSleep";
const PREVENT_IDLE_DISPLAY_SLEEP: &str = "PreventUserIdleDisplaySleep";
const PREVENT_SYSTEM_SLEEP: &str = "PreventSystemSleep";
/// The older name of [`PREVENT_IDLE_SYSTEM_SLEEP`].
const NO_IDLE_SLEEP: &str = "NoIdleSleepAssertion";
/// The older name of [`PREVENT_IDLE_DISPLAY_SLEEP`].
const NO_DISPLAY_SLEEP: &str = "NoDisplaySleepAssertion";

// Keys that Apple does not document. `pmset -g assertions` shows their values.
const START_TIME: &str = "AssertStartWhen";
const ON_BEHALF_OF: &str = "AssertionOnBehalfOfPID";
const PROCESS_NAME: &str = "Process Name";

/// The level of a request that has no effect now.
const LEVEL_OFF: i32 = 0;
/// The time limit of a request without a limit, in seconds.
const NO_TIME_LIMIT: f64 = 0.;

/// Keeps the Mac awake until this value is dropped. macOS also ends the request
/// if the app stops for any reason.
#[derive(Debug)]
pub struct SleepBlock {
    screen: Screen,
    id: IOPMAssertionID,
}

impl SleepBlock {
    /// Asks macOS to stay awake. `reason` appears in the output of
    /// `pmset -g assertions`.
    ///
    /// # Errors
    ///
    /// Returns an error if macOS rejects the request.
    pub fn new(screen: Screen, reason: &str) -> Result<Self, Error> {
        let kind = match screen {
            Screen::MayTurnOff => PREVENT_IDLE_SYSTEM_SLEEP,
            Screen::StaysOn => PREVENT_IDLE_DISPLAY_SLEEP,
        };
        let mut id = 0;
        // SAFETY: The header allows null for all arguments except the type, the
        // name, and the pointer. The pointer refers to a local variable.
        let result = unsafe {
            IOPMAssertionCreateWithDescription(
                Some(&CFString::from_str(kind)),
                Some(&CFString::from_str(reason)),
                None,
                None,
                None,
                NO_TIME_LIMIT,
                None,
                &raw mut id,
            )
        };
        if result == kIOReturnSuccess {
            Ok(Self { screen, id })
        } else {
            Err(Error::Assertion(result))
        }
    }

    /// Returns whether the request keeps the displays on.
    pub fn screen(&self) -> Screen {
        self.screen
    }
}

impl Drop for SleepBlock {
    fn drop(&mut self) {
        let result = IOPMAssertionRelease(self.id);
        if result != kIOReturnSuccess {
            log::warn!("macOS did not end the request to stay awake (error {result:#010x})");
        }
    }
}

/// Lists the requests of all programs that prevent the sleep of the Mac or of
/// the displays now.
pub fn assertions() -> Vec<Assertion> {
    let mut requests: *const CFDictionary = ptr::null();
    // SAFETY: The pointer refers to a local variable.
    let result = unsafe { IOPMCopyAssertionsByProcess(&raw mut requests) };
    let Some(requests) = NonNull::new(requests.cast_mut()).filter(|_| result == kIOReturnSuccess)
    else {
        log::warn!("Cannot list the requests to stay awake (error {result:#010x})");
        return Vec::new();
    };
    // SAFETY: The caller owns the dictionary. The header documents the types of
    // its keys and values.
    let requests = unsafe {
        CFRetained::cast_unchecked::<CFDictionary<CFNumber, CFArray<Properties>>>(
            CFRetained::from_raw(requests),
        )
    };
    let (processes, requests) = requests.to_vecs();
    processes
        .iter()
        .zip(&requests)
        .filter_map(|(process, requests)| Some((process.as_i32()?, requests)))
        .flat_map(|(process, requests)| {
            requests
                .iter()
                .filter_map(move |request| read_assertion(process, &request))
        })
        .collect()
}

/// Returns `None` for a request that does not prevent sleep.
fn read_assertion(process: i32, request: &Properties) -> Option<Assertion> {
    let text = |key| properties::text(request, key).filter(|text| !text.is_empty());
    let kind = match text(TYPE)?.as_str() {
        PREVENT_IDLE_SYSTEM_SLEEP | NO_IDLE_SLEEP => AssertionKind::Idle,
        PREVENT_SYSTEM_SLEEP => AssertionKind::System,
        PREVENT_IDLE_DISPLAY_SLEEP | NO_DISPLAY_SLEEP => AssertionKind::Display,
        _ => return None,
    };
    if properties::number(request, LEVEL) == Some(LEVEL_OFF) {
        return None;
    }
    Some(Assertion {
        process,
        process_name: text(PROCESS_NAME)
            .or_else(|| executable_name(process))
            .unwrap_or_default(),
        app_name: app_name(process),
        kind,
        name: text(NAME).unwrap_or_default(),
        reason: text(DETAILS).or_else(|| text(HUMAN_READABLE_REASON)),
        on_behalf_of: properties::number(request, ON_BEHALF_OF).and_then(display_name),
        created_at: properties::time(request, START_TIME),
    })
}

#[cfg(test)]
mod tests {
    use std::process::{Command, id};

    use jiff::{SignedDuration, Timestamp};

    use super::*;

    /// Returns the requests of this process with a name. Other tests make
    /// requests at the same time.
    fn own_requests(name: &str) -> Vec<Assertion> {
        assertions()
            .into_iter()
            .filter(|request| request.process == id() as i32 && request.name == name)
            .collect()
    }

    #[test]
    fn a_block_makes_one_request_until_it_is_dropped() {
        for (screen, kind, name) in [
            (Screen::MayTurnOff, AssertionKind::Idle, "Yoake test 1"),
            (Screen::StaysOn, AssertionKind::Display, "Yoake test 2 値"),
        ] {
            let started_at = Timestamp::now();
            let block = SleepBlock::new(screen, name).unwrap();
            assert_eq!(block.screen(), screen);
            let requests = own_requests(name);
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].kind, kind);
            assert_eq!(requests[0].app_name, None);
            assert!(!requests[0].process_name.is_empty());
            let created_at = requests[0].created_at.unwrap();
            // macOS rounds the time.
            let difference = created_at.duration_since(started_at).abs();
            assert!(difference < SignedDuration::from_secs(5));

            drop(block);
            assert_eq!(own_requests(name), []);
        }
    }

    #[test]
    fn two_blocks_are_independent() {
        const NAME: &str = "Yoake test 3";
        let first = SleepBlock::new(Screen::MayTurnOff, NAME).unwrap();
        let second = SleepBlock::new(Screen::MayTurnOff, NAME).unwrap();
        drop(first);
        assert_eq!(own_requests(NAME).len(), 1);
        drop(second);
        assert_eq!(own_requests(NAME), []);
    }

    #[test]
    fn a_request_names_the_process_that_it_is_for() {
        // The time limit ends the request if the test fails before `kill`.
        let mut command = Command::new("/usr/bin/caffeinate")
            .args(["-i", "-t", "20", "-w", &id().to_string()])
            .spawn()
            .unwrap();
        let process = command.id() as i32;
        let request = (0..100).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            assertions()
                .into_iter()
                // `caffeinate` adds the other process after it makes the request.
                .find(|request| request.process == process && request.on_behalf_of.is_some())
        });
        command.kill().unwrap();
        command.wait().unwrap();
        let request = request.expect("caffeinate makes a request for a process");
        assert_eq!(request.process_name, "caffeinate");
        assert_eq!(request.on_behalf_of, display_name(id() as i32));
    }
}
