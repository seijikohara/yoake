//! Commands, key bindings, and menus.

use gpui_kit::{
    App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, actions, component::input,
};

/// The key context of every window.
pub const WINDOW_CONTEXT: &str = "Yoake";

/// The website of the project.
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

actions!(
    yoake,
    [
        /// Closes the app.
        Quit,
        /// Hides all windows of the app.
        Hide,
        /// Hides the windows of all other apps.
        HideOthers,
        /// Shows the windows of all apps.
        ShowAll,
        /// Shows the settings.
        ShowSettings,
        /// Opens the website of the project.
        OpenWebsite,
        /// Closes the window.
        CloseWindow,
        /// Moves the window to the Dock.
        Minimize,
        /// Moves the keyboard focus to the next control.
        FocusNextControl,
        /// Moves the keyboard focus to the previous control.
        FocusPreviousControl,
    ]
);

/// Registers the key bindings and the commands that work without a window.
pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &OpenWebsite, cx| cx.open_url(REPOSITORY));

    let window = Some(WINDOW_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-,", ShowSettings, None),
        KeyBinding::new("cmd-w", CloseWindow, window),
        KeyBinding::new("escape", CloseWindow, window),
        KeyBinding::new("cmd-m", Minimize, window),
        KeyBinding::new("tab", FocusNextControl, window),
        KeyBinding::new("shift-tab", FocusPreviousControl, window),
    ]);
    cx.set_menus(menus());
}

/// macOS shows these menus while a window with a title bar is open.
fn menus() -> Vec<Menu> {
    let menu = |name: &'static str, items: Vec<MenuItem>| Menu::new(name).items(items);
    vec![
        menu(
            "Yoake",
            vec![
                MenuItem::action("Settings…", ShowSettings),
                MenuItem::separator(),
                MenuItem::os_submenu("Services", SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action("Hide Yoake", Hide),
                MenuItem::action("Hide Others", HideOthers),
                MenuItem::action("Show All", ShowAll),
                MenuItem::separator(),
                MenuItem::action("Quit Yoake", Quit),
            ],
        ),
        menu(
            "Edit",
            vec![
                MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
                MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
                MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
                MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
                MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
            ],
        ),
        menu(
            "Window",
            vec![
                MenuItem::action("Close", CloseWindow),
                MenuItem::action("Minimize", Minimize),
            ],
        ),
        menu(
            "Help",
            vec![MenuItem::action("Yoake on GitHub", OpenWebsite)],
        ),
    ]
}
