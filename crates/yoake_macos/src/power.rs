//! The power supply.

use std::ffi::c_void;

use objc2::MainThreadMarker;
use objc2_core_foundation::{CFArray, CFRetained, CFRunLoop, CFType, kCFRunLoopCommonModes};
use objc2_foundation::{
    NSNotificationCenter, NSProcessInfo, NSProcessInfoPowerStateDidChangeNotification,
};
use objc2_io_kit::{
    IOPSCopyPowerSourcesInfo, IOPSCopyPowerSourcesList, IOPSGetPowerSourceDescription,
    IOPSGetProvidingPowerSourceType, IOPSNotificationCreateRunLoopSource,
};
use yoake_core::{Power, PowerSource};

use crate::{
    notification,
    properties::{self, Properties},
};

// The keys and values from `ps/IOPSKeys.h` and `pwr_mgt/IOPM.h`.
const ADAPTER: &str = "AC Power";
const TYPE: &str = "Type";
const INTERNAL_BATTERY: &str = "InternalBattery";
const CURRENT_CAPACITY: &str = "Current Capacity";
const MAX_CAPACITY: &str = "Max Capacity";

/// Reads the state of the power supply.
///
/// An uninterruptible power supply without mains power counts as a battery.
pub fn power() -> Power {
    let (source, charge) = read_sources().unwrap_or_else(|| {
        log::warn!("Cannot read the state of the power supply");
        (PowerSource::Adapter, None)
    });
    Power {
        source,
        charge,
        is_low_power_mode: NSProcessInfo::processInfo().isLowPowerModeEnabled(),
    }
}

fn read_sources() -> Option<(PowerSource, Option<u8>)> {
    let snapshot = IOPSCopyPowerSourcesInfo()?;
    // SAFETY: The snapshot has the correct type.
    let source = unsafe { IOPSGetProvidingPowerSourceType(Some(&snapshot)) }?;
    let source = if source.to_string() == ADAPTER {
        PowerSource::Adapter
    } else {
        PowerSource::Battery
    };
    // SAFETY: The snapshot has the correct type.
    let sources = unsafe { IOPSCopyPowerSourcesList(Some(&snapshot)) }?;
    // SAFETY: The function documents that the elements are objects of Core
    // Foundation.
    let sources = unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(sources) };
    let charge = sources.iter().find_map(|source| {
        // SAFETY: Both values come from the functions that this one requires.
        let description = unsafe { IOPSGetPowerSourceDescription(Some(&snapshot), Some(&source)) }?;
        // SAFETY: The keys in the header are strings.
        let description = unsafe { CFRetained::cast_unchecked::<Properties>(description) };
        charge_of(&description)
    });
    Some((source, charge))
}

/// Returns the charge in percent. A source that is not the battery of the Mac has
/// none.
fn charge_of(source: &Properties) -> Option<u8> {
    if properties::text(source, TYPE)? != INTERNAL_BATTERY {
        return None;
    }
    let current = properties::number(source, CURRENT_CAPACITY)?;
    let maximum = properties::number(source, MAX_CAPACITY).filter(|maximum| *maximum > 0)?;
    u8::try_from((current * 100 / maximum).clamp(0, 100)).ok()
}

/// Calls `on_change` on the main thread after the power supply, the charge, or
/// the low power mode changes, until the end of this app.
///
/// Call the function on the main thread. On another thread, it has no effect.
pub fn follow_power(on_change: impl Fn() + Clone + 'static) {
    let Some(main_thread) = MainThreadMarker::new() else {
        log::error!("Only the main thread can follow the power supply");
        return;
    };
    // SAFETY: The constant is valid while the app runs.
    let name = unsafe { NSProcessInfoPowerStateDidChangeNotification };
    let center = NSNotificationCenter::defaultCenter();
    notification::follow(main_thread, &center, name, on_change.clone());
    follow_sources(main_thread, on_change);
}

fn follow_sources<F: Fn() + 'static>(_main_thread: MainThreadMarker, on_change: F) {
    unsafe extern "C-unwind" fn call<F: Fn()>(on_change: *mut c_void) {
        // SAFETY: The pointer refers to a function that is never freed. The run
        // loop calls it on the main thread, which created it.
        let on_change = unsafe { &*on_change.cast::<F>() };
        on_change();
    }
    let on_change = Box::into_raw(Box::new(on_change));
    // SAFETY: `call` expects this pointer.
    let source = unsafe { IOPSNotificationCreateRunLoopSource(Some(call::<F>), on_change.cast()) };
    let (Some(source), Some(run_loop)) = (source, CFRunLoop::main()) else {
        log::warn!("Cannot follow the power supply");
        return;
    };
    // The run loop keeps the source. SAFETY: The constant is valid while the app
    // runs.
    run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
}

#[cfg(test)]
mod tests {
    use objc2_core_foundation::{CFNumber, CFString};

    use super::*;

    fn source(kind: &str, current: i32, maximum: i32) -> CFRetained<Properties> {
        Properties::from_slices(
            &[
                &*CFString::from_str(TYPE),
                &*CFString::from_str(CURRENT_CAPACITY),
                &*CFString::from_str(MAX_CAPACITY),
            ],
            &[
                &**CFString::from_str(kind),
                &**CFNumber::new_i32(current),
                &**CFNumber::new_i32(maximum),
            ],
        )
    }

    #[test]
    fn the_charge_belongs_to_the_battery_of_the_mac() {
        assert_eq!(charge_of(&source(INTERNAL_BATTERY, 79, 100)), Some(79));
        assert_eq!(charge_of(&source(INTERNAL_BATTERY, 4_000, 5_000)), Some(80));
        assert_eq!(charge_of(&source(INTERNAL_BATTERY, 1, 0)), None);
        assert_eq!(charge_of(&source("UPS", 79, 100)), None);
    }

    #[test]
    fn agrees_with_the_command_of_macos() {
        let output = std::process::Command::new("/usr/bin/pmset")
            .args(["-g", "batt"])
            .output()
            .unwrap();
        let output = String::from_utf8(output.stdout).unwrap();
        let power = power();
        assert_eq!(
            output.contains("AC Power"),
            power.source == PowerSource::Adapter
        );
        assert_eq!(output.contains("InternalBattery"), power.charge.is_some());
        assert!(power.charge.is_none_or(|charge| charge <= 100));
    }
}
