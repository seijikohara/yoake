//! The login item that starts the app when the user logs in.

use objc2_foundation::NSBundle;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use crate::Error;

/// Whether macOS starts the app when the user logs in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoginItemStatus {
    /// macOS does not start the app.
    #[default]
    Off,
    /// macOS starts the app.
    On,
    /// The login item needs an approval in the System Settings. Only the user can
    /// give it.
    Blocked,
}

/// Returns the status of the login item of the app.
///
/// An executable outside an app bundle has no login item, so a test or a build
/// of a developer cannot add one.
pub fn login_item_status() -> LoginItemStatus {
    if !is_in_bundle() {
        return LoginItemStatus::Off;
    }
    // SAFETY: The methods have no preconditions.
    let status = unsafe { SMAppService::mainAppService().status() };
    match status {
        SMAppServiceStatus::Enabled => LoginItemStatus::On,
        SMAppServiceStatus::RequiresApproval => LoginItemStatus::Blocked,
        // macOS reports `NotFound` until the first registration.
        _ => LoginItemStatus::Off,
    }
}

/// Adds the login item of the app.
///
/// # Errors
///
/// Returns an error if the app is not in a bundle or if macOS rejects the login
/// item.
pub fn add_login_item() -> Result<(), Error> {
    if !is_in_bundle() {
        return Err(Error::LoginItem(
            "Only the app bundle can start at login".to_owned(),
        ));
    }
    // SAFETY: The methods have no preconditions.
    unsafe { SMAppService::mainAppService().registerAndReturnError() }
        .map_err(|error| Error::LoginItem(error.localizedDescription().to_string()))
}

/// Removes the login item of the app.
///
/// # Errors
///
/// Returns an error if macOS keeps the login item.
pub fn remove_login_item() -> Result<(), Error> {
    // SAFETY: The methods have no preconditions.
    unsafe { SMAppService::mainAppService().unregisterAndReturnError() }
        .map_err(|error| Error::LoginItem(error.localizedDescription().to_string()))
}

/// Shows the login items in the System Settings.
pub fn open_login_item_settings() {
    // SAFETY: The method has no preconditions.
    unsafe { SMAppService::openSystemSettingsLoginItems() }
}

fn is_in_bundle() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_executable_outside_a_bundle_has_no_login_item() {
        assert_eq!(login_item_status(), LoginItemStatus::Off);
        assert!(add_login_item().is_err());
    }
}
