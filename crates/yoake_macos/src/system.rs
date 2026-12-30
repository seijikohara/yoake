//! Small functions of macOS.

use std::process::Command;

use jiff::SignedDuration;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSBundle, NSComparisonResult};

/// Shows the instance of the app that started before this process.
///
/// Returns whether such an instance exists. The caller must then quit, because
/// two instances cannot use the same shortcuts. An executable outside an app
/// bundle has no identifier and always returns `false`, so developers can run it
/// next to the installed app.
pub fn show_earlier_instance() -> bool {
    let Some(identifier) = NSBundle::mainBundle().bundleIdentifier() else {
        return false;
    };
    let own = NSRunningApplication::currentApplication();
    let is_earlier = |app: &NSRunningApplication| match (app.launchDate(), own.launchDate()) {
        (Some(launch), Some(own_launch)) => {
            launch.compare(&own_launch) == NSComparisonResult::Ascending
        }
        _ => app.processIdentifier() < own.processIdentifier(),
    };
    let earlier = NSRunningApplication::runningApplicationsWithBundleIdentifier(&identifier)
        .iter()
        .find(|app| app.processIdentifier() != own.processIdentifier() && is_earlier(app));
    let Some(earlier) = earlier else {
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

/// Returns the time since the start of the Mac, including its sleep. A change of
/// the clock has no effect on it.
pub fn uptime() -> SignedDuration {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // `Instant` does not continue during the sleep of the Mac.
    // SAFETY: The pointer refers to a local variable. The function fails only for
    // an invalid pointer or an unknown clock.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut time) };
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
    fn an_executable_outside_a_bundle_has_no_earlier_instance() {
        assert!(!show_earlier_instance());
    }
}
