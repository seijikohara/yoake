//! Checks the notifications.
//!
//! The run loop belongs to the main thread, which the test harness of Rust does
//! not use for tests. This test has its own `main` function for that reason. It
//! sends the notifications only inside this process.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    thread,
};

use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSWorkspace,
    NSWorkspaceDidLaunchApplicationNotification, NSWorkspaceDidTerminateApplicationNotification,
    NSWorkspaceDidWakeNotification, NSWorkspaceWillSleepNotification,
};
use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
use objc2_foundation::{
    NSNotificationCenter, NSNotificationName, NSProcessInfoPowerStateDidChangeNotification,
};
use yoake_macos::{SleepEvent, follow_apps, follow_displays, follow_power, follow_sleep};

/// The time for the run loop to handle the waiting events, in seconds.
const HANDLING_TIME: f64 = 0.2;

fn main() {
    reports_sleep_before_it_starts();
    reports_apps();
    reports_displays();
    reports_the_low_power_mode();
    println!("test result: ok");
}

fn reports_sleep_before_it_starts() {
    let events = Rc::new(RefCell::new(Vec::new()));
    follow_sleep({
        let events = events.clone();
        move |event| events.borrow_mut().push(event)
    });
    // SAFETY: The constants are valid while the app runs.
    let (will_sleep, did_wake) = unsafe {
        (
            NSWorkspaceWillSleepNotification,
            NSWorkspaceDidWakeNotification,
        )
    };
    // macOS waits until all observers have handled the first notification, so
    // the function must run before `post` returns.
    post(will_sleep);
    assert_eq!(*events.borrow(), [SleepEvent::WillSleep]);
    post(did_wake);
    assert_eq!(
        *events.borrow(),
        [SleepEvent::WillSleep, SleepEvent::DidWake]
    );
}

fn reports_apps() {
    let count = Rc::new(Cell::new(0));
    follow_apps({
        let count = count.clone();
        move || count.set(count.get() + 1)
    });
    // SAFETY: The constants are valid while the app runs.
    unsafe {
        post(NSWorkspaceDidLaunchApplicationNotification);
        post(NSWorkspaceDidTerminateApplicationNotification);
    }
    // The user can start or quit an app at the same time.
    assert!(count.get() >= 2);
}

fn reports_displays() {
    let count = Rc::new(Cell::new(0));
    follow_displays({
        let count = count.clone();
        move || count.set(count.get() + 1)
    });
    // SAFETY: The constant is valid while the app runs, and the notification has
    // no object.
    unsafe {
        NSNotificationCenter::defaultCenter()
            .postNotificationName_object(NSApplicationDidChangeScreenParametersNotification, None);
    }
    // The user can connect a display at the same time.
    assert!(count.get() >= 1);
}

fn reports_the_low_power_mode() {
    let main_thread = thread::current().id();
    let count = Rc::new(Cell::new(0));
    follow_power({
        let count = count.clone();
        move || {
            assert_eq!(thread::current().id(), main_thread);
            count.set(count.get() + 1);
        }
    });
    // macOS sends the notification on another thread.
    let sender = thread::spawn(|| {
        // SAFETY: The constant is valid while the app runs, and the notification
        // has no object.
        unsafe {
            NSNotificationCenter::defaultCenter()
                .postNotificationName_object(NSProcessInfoPowerStateDidChangeNotification, None);
        }
    });
    // SAFETY: The constant is valid while the app runs.
    CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, HANDLING_TIME, false);
    sender.join().unwrap();
    assert!(count.get() >= 1);
}

fn post(name: &NSNotificationName) {
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: The notification has no object.
    unsafe { center.postNotificationName_object(name, None) };
}
