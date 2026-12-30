//! The sleep of the Mac.

use std::{process::Command, time::Duration};

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceWillSleepNotification,
};
use objc2_io_kit::{
    IOPMFindPowerManagement, IOPMSleepSystem, IOServiceClose, kIOReturnNotFound, kIOReturnSuccess,
};

use crate::{Error, notification};

/// `MACH_PORT_NULL` from `mach/port.h`. IOKit selects the port to the kernel.
const DEFAULT_PORT: u32 = 0;

/// A change between sleep and work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepEvent {
    /// The Mac sleeps soon.
    WillSleep,
    /// The Mac works again.
    DidWake,
}

/// The times without an action of the user after which macOS saves energy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SleepTimers {
    /// The time until the Mac sleeps. `None` means never.
    pub system: Option<Duration>,
    /// The time until the displays turn off. `None` means never.
    pub display: Option<Duration>,
}

/// Lets the Mac sleep immediately.
///
/// macOS ignores the requests to stay awake in this case.
///
/// # Errors
///
/// Returns an error if macOS rejects the request.
pub fn sleep_now() -> Result<(), Error> {
    let connection = IOPMFindPowerManagement(DEFAULT_PORT);
    if connection == 0 {
        return Err(Error::Sleep(kIOReturnNotFound.cast_signed()));
    }
    let result = IOPMSleepSystem(connection);
    IOServiceClose(connection);
    if result == kIOReturnSuccess {
        Ok(())
    } else {
        Err(Error::Sleep(result))
    }
}

/// Reads the times that apply to the current power source.
///
/// The function starts a command and can take some tens of milliseconds. Without
/// a result, both times are `None`.
pub fn sleep_timers() -> SleepTimers {
    // `IOPMCopyActivePMPreferences` returns the same values, but Apple does not
    // document it. The app would not start on a version of macOS without it.
    match Command::new("/usr/bin/pmset").arg("-g").output() {
        Ok(output) => parse_timers(&String::from_utf8_lossy(&output.stdout)),
        Err(error) => {
            log::warn!("Cannot read the settings for sleep: {error}");
            SleepTimers::default()
        }
    }
}

/// Reads lines such as ` displaysleep         10 (display sleep prevented by x)`.
/// The value is in minutes, and 0 means never.
fn parse_timers(settings: &str) -> SleepTimers {
    const SECONDS_PER_MINUTE: u64 = 60;
    let timer = |name: &str| {
        let minutes: u64 = settings.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            (words.next() == Some(name)).then(|| words.next()?.parse().ok())?
        })?;
        (minutes > 0).then(|| Duration::from_secs(minutes * SECONDS_PER_MINUTE))
    };
    SleepTimers {
        system: timer("sleep"),
        display: timer("displaysleep"),
    }
}

/// Calls `on_event` on the main thread before each sleep and after it, until the
/// end of this app.
///
/// Call the function on the main thread. On another thread, it has no effect.
pub fn follow_sleep(on_event: impl Fn(SleepEvent) + Clone + 'static) {
    let Some(main_thread) = MainThreadMarker::new() else {
        log::error!("Only the main thread can follow the sleep");
        return;
    };
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: The constants are valid while the app runs.
    let names = unsafe {
        [
            (NSWorkspaceWillSleepNotification, SleepEvent::WillSleep),
            (NSWorkspaceDidWakeNotification, SleepEvent::DidWake),
        ]
    };
    for (name, event) in names {
        let on_event = on_event.clone();
        notification::follow(main_thread, &center, name, move || on_event(event));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    #[test]
    fn reads_the_settings_of_the_current_source() {
        let settings = "System-wide power settings:\nCurrently in use:\n standby              1\n \
            Sleep On Power Button 1\n disksleep            10\n \
            sleep                1 (sleep prevented by caffeinate, powerd)\n \
            displaysleep         10 (display sleep prevented by Chrome)\n";
        let timers = SleepTimers {
            system: Some(MINUTE),
            display: Some(10 * MINUTE),
        };
        assert_eq!(parse_timers(settings), timers);
    }

    #[test]
    fn zero_means_never() {
        let timers = SleepTimers {
            system: None,
            display: Some(2 * MINUTE),
        };
        assert_eq!(parse_timers(" sleep 0\n displaysleep 2\n"), timers);
        assert_eq!(parse_timers(""), SleepTimers::default());
    }

    #[test]
    fn the_command_has_the_expected_format() {
        let output = Command::new("/usr/bin/pmset").arg("-g").output().unwrap();
        let output = String::from_utf8(output.stdout).unwrap();
        for name in [" sleep ", " displaysleep "] {
            assert!(output.contains(name), "{name}");
        }
        assert_eq!(sleep_timers(), parse_timers(&output));
    }
}
