//! The functions of macOS that the app needs.
//!
//! The tests replace them, because a test must not change the sleep of the Mac.

use std::{any::Any, rc::Rc};

use jiff::{SignedDuration, ZonedDateTime};
use yoake_core::{Assertion, Load, Power, Process, RunningApp, Screen};
use yoake_macos::{
    AppIcon, Error, LoadMeter, SleepBlock, SleepTimers, follow_apps, follow_displays, follow_power,
    follow_sleep,
};

/// The size of an icon in pixels. The user interface shows it with 20 points on
/// a Retina display.
const ICON_SIZE: u32 = 40;

/// The app whose icon the user interface shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum IconSource {
    /// The app that contains a process. macOS uses a number again after the
    /// process ends, so the name is also necessary.
    Process { number: i32, name: String },
    /// The app with a bundle identifier.
    App(String),
}

/// Draws an icon. A background thread calls the function.
pub type IconLoader = fn(&IconSource) -> Option<AppIcon>;

/// Reads the state of the Mac and changes its sleep.
pub trait System {
    fn now(&self) -> ZonedDateTime;
    /// Returns the time since the start of the Mac, including its sleep.
    fn uptime(&self) -> SignedDuration;
    /// Returns the time that the Mac slept since its start.
    fn sleep_time(&self) -> SignedDuration;
    fn power(&self) -> Power;
    fn processes(&self) -> Vec<Process>;
    fn apps(&self) -> Vec<RunningApp>;
    fn external_displays(&self) -> usize;
    /// Returns the load since the last result, or `None` if the time is too short
    /// for a measurement.
    fn load(&mut self) -> Option<Load>;
    fn assertions(&self) -> Vec<Assertion>;
    fn sleep_timers(&self) -> SleepTimers;
    /// Keeps the Mac awake until the caller drops the value.
    fn keep_awake(&self, screen: Screen, reason: &str) -> Result<Box<dyn Any>, Error>;
    fn sleep_now(&self) -> Result<(), Error>;
    /// Calls `on_change` after macOS reports a change of the power supply, the
    /// apps, or the displays, and before and after each sleep.
    fn follow_changes(&self, on_change: Rc<dyn Fn()>);
    /// Returns the function that draws the icons of apps.
    fn icon_loader(&self) -> IconLoader;
}

/// The Mac on which the app runs.
#[derive(Default)]
pub struct ThisMac {
    load: LoadMeter,
}

impl System for ThisMac {
    fn now(&self) -> ZonedDateTime {
        ZonedDateTime::now()
    }

    fn uptime(&self) -> SignedDuration {
        yoake_macos::uptime()
    }

    fn sleep_time(&self) -> SignedDuration {
        yoake_macos::sleep_time()
    }

    fn power(&self) -> Power {
        yoake_macos::power()
    }

    fn processes(&self) -> Vec<Process> {
        yoake_macos::processes()
    }

    fn apps(&self) -> Vec<RunningApp> {
        yoake_macos::running_apps()
    }

    fn external_displays(&self) -> usize {
        yoake_macos::external_displays()
    }

    fn load(&mut self) -> Option<Load> {
        self.load.sample()
    }

    fn assertions(&self) -> Vec<Assertion> {
        yoake_macos::assertions()
    }

    fn sleep_timers(&self) -> SleepTimers {
        yoake_macos::sleep_timers()
    }

    fn keep_awake(&self, screen: Screen, reason: &str) -> Result<Box<dyn Any>, Error> {
        Ok(Box::new(SleepBlock::new(screen, reason)?))
    }

    fn sleep_now(&self) -> Result<(), Error> {
        yoake_macos::sleep_now()
    }

    fn follow_changes(&self, on_change: Rc<dyn Fn()>) {
        let report = move || on_change();
        follow_power(report.clone());
        follow_apps(report.clone());
        follow_displays(report.clone());
        follow_sleep(move |_| report());
    }

    fn icon_loader(&self) -> IconLoader {
        |source| match source {
            IconSource::Process { number, .. } => yoake_macos::app_icon(*number, ICON_SIZE),
            IconSource::App(identifier) => yoake_macos::installed_app_icon(identifier, ICON_SIZE),
        }
    }
}
