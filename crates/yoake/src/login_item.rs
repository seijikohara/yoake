//! The setting that starts the app when the user logs in.
//!
//! macOS keeps the state, and the user can change it in the System Settings.
//! The app therefore reads the state when it needs it, and never saves it.

use yoake_macos::{
    Error, LoginItemStatus, add_login_item, login_item_status, open_login_item_settings,
    remove_login_item,
};

/// The functions of macOS for a login item. The tests replace them, because a
/// test must not change the login items of the user.
pub trait LoginItem {
    fn status(&self) -> LoginItemStatus;
    fn add(&self) -> Result<(), Error>;
    fn remove(&self) -> Result<(), Error>;
    fn show_system_settings(&self);
}

/// Changes whether macOS starts the app when the user logs in.
///
/// The app cannot enable a blocked login item, so the function shows the System
/// Settings to the user instead.
pub fn change(item: &dyn LoginItem, is_enabled: bool) -> Result<(), Error> {
    match (item.status(), is_enabled) {
        (LoginItemStatus::Off, true) => item.add(),
        (LoginItemStatus::Blocked, true) => {
            item.show_system_settings();
            Ok(())
        }
        (LoginItemStatus::On | LoginItemStatus::Blocked, false) => item.remove(),
        (LoginItemStatus::On, true) | (LoginItemStatus::Off, false) => Ok(()),
    }
}

/// The login item of this app.
pub struct MainApp;

impl LoginItem for MainApp {
    fn status(&self) -> LoginItemStatus {
        login_item_status()
    }

    fn add(&self) -> Result<(), Error> {
        add_login_item()
    }

    fn remove(&self) -> Result<(), Error> {
        remove_login_item()
    }

    fn show_system_settings(&self) {
        open_login_item_settings();
    }
}

/// A login item that exists only in a test.
#[cfg(test)]
pub mod fake {
    use std::cell::{Cell, RefCell};

    use super::{Error, LoginItem, LoginItemStatus};

    #[derive(Default)]
    pub struct FakeLoginItem {
        pub status: Cell<LoginItemStatus>,
        /// The error of the next changes.
        pub error: Option<&'static str>,
        pub calls: RefCell<Vec<&'static str>>,
    }

    impl FakeLoginItem {
        pub fn new(status: LoginItemStatus) -> Self {
            Self {
                status: Cell::new(status),
                ..Self::default()
            }
        }

        fn change(&self, call: &'static str, status: LoginItemStatus) -> Result<(), Error> {
            self.calls.borrow_mut().push(call);
            match self.error {
                Some(error) => Err(Error::LoginItem(error.to_owned())),
                None => {
                    self.status.set(status);
                    Ok(())
                }
            }
        }
    }

    impl LoginItem for FakeLoginItem {
        fn status(&self) -> LoginItemStatus {
            self.status.get()
        }

        fn add(&self) -> Result<(), Error> {
            self.change("add", LoginItemStatus::On)
        }

        fn remove(&self) -> Result<(), Error> {
            self.change("remove", LoginItemStatus::Off)
        }

        fn show_system_settings(&self) {
            self.calls.borrow_mut().push("show_system_settings");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fake::FakeLoginItem, *};

    #[test]
    fn a_change_depends_on_the_status() {
        use LoginItemStatus::{Blocked, Off, On};

        let cases: [(LoginItemStatus, bool, &[&str], LoginItemStatus); 6] = [
            (Off, true, &["add"], On),
            (Off, false, &[], Off),
            (On, true, &[], On),
            (On, false, &["remove"], Off),
            (Blocked, true, &["show_system_settings"], Blocked),
            (Blocked, false, &["remove"], Off),
        ];
        for (before, is_enabled, calls, after) in cases {
            let item = FakeLoginItem::new(before);
            change(&item, is_enabled).unwrap();
            assert_eq!(*item.calls.borrow(), calls, "{before:?} {is_enabled}");
            assert_eq!(item.status(), after, "{before:?} {is_enabled}");
        }
    }
}
