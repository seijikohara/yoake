//! Small functions of macOS.

use std::process::{self, Command};

use jiff::SignedDuration;
use objc2::rc::Retained;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSBundle, NSComparisonResult, NSDate};

/// Shows the instance of the app that started before this process.
///
/// Returns whether such an instance exists. The caller must then quit, because
/// two instances cannot use the same shortcuts. An executable outside an app
/// bundle has no identifier and always returns `false`, so developers can run it
/// next to the installed app.
pub fn show_earlier_instance() -> bool {
    let Some(earlier) = find_earlier_instance() else {
        return false;
    };
    // macOS tells a running app to show a window when the user opens it again.
    // `NSWorkspace` would open this process instead of the earlier one if both
    // use the same bundle. The command opens the bundle after this process ends.
    let bundle = earlier.bundleURL().and_then(|url| url.path());
    let result = bundle.map(|bundle| {
        Command::new("/usr/bin/open")
            .arg(bundle.to_string())
            .spawn()
    });
    if let Some(Err(error)) = result {
        log::warn!("Cannot show the running app: {error}");
    }
    true
}

fn find_earlier_instance() -> Option<Retained<NSRunningApplication>> {
    let identifier = NSBundle::mainBundle().bundleIdentifier()?;
    let own_id = i32::try_from(process::id()).ok()?;
    let own_launch = NSRunningApplication::currentApplication().launchDate();
    NSRunningApplication::runningApplicationsWithBundleIdentifier(&identifier)
        .iter()
        .find(|app| {
            app.processIdentifier() != own_id
                && is_earlier(app.launchDate().as_deref(), own_launch.as_deref())
        })
}

/// Returns whether another instance started before this process.
///
/// macOS has no launch date for a process that a shell started, and does not list
/// the process before `NSApplication` exists. An instance in the list is therefore
/// earlier than this process if one of the two dates is missing.
fn is_earlier(launch: Option<&NSDate>, own_launch: Option<&NSDate>) -> bool {
    match (launch, own_launch) {
        (Some(launch), Some(own_launch)) => {
            launch.compare(own_launch) == NSComparisonResult::Ascending
        }
        _ => true,
    }
}

/// Returns the time since the start of the Mac, including its sleep. A change of
/// the clock has no effect on it.
pub fn uptime() -> SignedDuration {
    // `Instant` does not continue during the sleep of the Mac.
    read_clock(libc::CLOCK_MONOTONIC)
}

/// Returns the time that the Mac slept since its start. The result differs by some
/// microseconds between two calls, because the function reads two clocks.
pub fn sleep_time() -> SignedDuration {
    // Only the first clock continues during the sleep of the Mac. macOS never adjusts
    // either of them.
    read_clock(libc::CLOCK_MONOTONIC_RAW) - read_clock(libc::CLOCK_UPTIME_RAW)
}

/// Reads a clock that the system headers define.
fn read_clock(clock: libc::clockid_t) -> SignedDuration {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: The pointer refers to a local variable. The function fails only for
    // an invalid pointer or an unknown clock.
    unsafe { libc::clock_gettime(clock, &raw mut time) };
    SignedDuration::new(time.tv_sec, time.tv_nsec as i32)
}

/// Returns whether the user wants less motion on the display.
pub fn reduces_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(test)]
mod tests {
    use std::{
        thread::sleep,
        time::{Duration, Instant},
    };

    use super::*;

    #[test]
    fn the_uptime_increases_with_the_time() {
        const PAUSE: Duration = Duration::from_millis(50);
        let (start, uptime_at_start) = (Instant::now(), uptime());
        assert!(uptime_at_start.is_positive());
        sleep(PAUSE);
        let increase = Duration::try_from(uptime() - uptime_at_start).unwrap();
        let elapsed = start.elapsed();
        // The clock has a resolution of one microsecond.
        assert!(increase + Duration::from_micros(2) >= PAUSE, "{increase:?}");
        assert!(
            increase <= elapsed + Duration::from_millis(5),
            "{increase:?}"
        );
    }

    #[test]
    fn the_sleep_time_stays_the_same_while_the_mac_works() {
        let before = sleep_time();
        sleep(Duration::from_millis(50));
        let difference = sleep_time() - before;
        assert!(
            difference.abs() < SignedDuration::from_millis(10),
            "{difference:?}"
        );
    }

    #[test]
    fn an_executable_outside_a_bundle_has_no_earlier_instance() {
        assert!(!show_earlier_instance());
    }

    #[test]
    fn only_one_of_two_instances_is_earlier() {
        let first = NSDate::dateWithTimeIntervalSince1970(1.0);
        let second = NSDate::dateWithTimeIntervalSince1970(2.0);
        assert!(is_earlier(Some(&first), Some(&second)));
        assert!(!is_earlier(Some(&second), Some(&first)));
    }

    #[test]
    fn a_start_in_a_shell_finds_the_running_instance() {
        let date = NSDate::dateWithTimeIntervalSince1970(1.0);
        assert!(is_earlier(Some(&date), None));
        assert!(is_earlier(None, Some(&date)));
        assert!(is_earlier(None, None));
    }
}
