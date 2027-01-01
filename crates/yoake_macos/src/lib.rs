//! The macOS functions that Yoake needs.
//!
//! This crate contains all calls to the frameworks of macOS and therefore all
//! `unsafe` code of the app. It does not depend on a user interface framework.

mod apps;
mod assertion;
mod defaults;
mod error;
mod hotkey;
mod instance;
mod load;
mod login_item;
mod notification;
mod power;
mod process;
mod properties;
mod sleep;
mod status_item;
mod system;
mod traffic;
mod window;

pub use apps::{AppIcon, app_icon, follow_apps, installed_app_icon, running_apps};
pub use assertion::{SleepBlock, assertions};
pub use defaults::{read_text, write_text};
pub use error::Error;
pub use hotkey::{HotKeyError, HotKeys, Shortcut};
pub use instance::show_earlier_instance;
pub use load::LoadMeter;
pub use login_item::{
    LoginItemStatus, add_login_item, login_item_status, open_login_item_settings, remove_login_item,
};
pub use power::{follow_power, power};
pub use process::processes;
pub use sleep::{SleepEvent, SleepTimers, follow_sleep, sleep_now, sleep_timers};
pub use status_item::{ItemPosition, StatusItem, StatusItemEvent};
pub use system::{reduces_motion, sleep_time, uptime};
pub use window::{
    NativeWindow, external_displays, follow_displays, free_closed_windows, pointer_display,
};
