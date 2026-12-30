//! The errors of this crate.

/// Explains to the user why a function of macOS failed, and what to do next.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The change of the login item failed.
    #[error(
        "The login item did not change. Try again, or add Yoake to the login items in the System Settings. macOS reports: {0}"
    )]
    LoginItem(String),
    /// macOS rejected the request to stay awake.
    #[error(
        "macOS rejected the request to stay awake (error {0:#010x}). Click the icon of Yoake in the menu bar, and click Try again"
    )]
    Assertion(i32),
    /// macOS rejected the request to sleep.
    #[error(
        "This Mac does not sleep, because macOS rejected the request (error {0:#010x}). Select Sleep in the Apple menu"
    )]
    Sleep(i32),
}
