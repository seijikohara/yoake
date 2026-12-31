//! The icon in the menu bar of macOS and the shortcut that works in every app.

use futures_channel::mpsc;
use gpui_kit::{App, Entity, Global};
use yoake_macos::{HotKeyError, HotKeys, Shortcut, StatusItem, StatusItemEvent};

use crate::{
    awake::Awake,
    settings::Settings,
    ui::{panel, preferences, toast},
};

const APP_NAME: &str = "Yoake";
/// The symbol while the Mac can sleep.
const IDLE_SYMBOL: &str = "sun.horizon";
/// The symbol while the app keeps the Mac awake.
const AWAKE_SYMBOL: &str = "sun.horizon.fill";
/// The symbol while macOS rejects the request to stay awake.
const REJECTED_SYMBOL: &str = "exclamationmark.triangle";

/// A command in the menu that a click with the right button opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Toggle,
    ShowSettings,
    Quit,
}

impl Command {
    const ALL: [Self; 3] = [Self::Toggle, Self::ShowSettings, Self::Quit];

    const fn title(self) -> &'static str {
        match self {
            Self::Toggle => "Start or Stop",
            Self::ShowSettings => "Settings…",
            Self::Quit => "Quit Yoake",
        }
    }

    fn run(self, cx: &mut App) {
        match self {
            Self::Toggle => Awake::shared(cx).update(cx, Awake::toggle),
            Self::ShowSettings => preferences::show(cx),
            Self::Quit => cx.quit(),
        }
    }
}

/// An event from macOS. The handlers run outside the updates of GPUI.
enum Event {
    HotKey,
    Icon(StatusItemEvent),
}

struct MenuBar {
    status: Option<StatusItem>,
    hot_keys: Option<HotKeys>,
    registration: Registration,
}

impl Global for MenuBar {}

/// Decides when the app registers the shortcut, and which errors are new.
#[derive(Debug, Default)]
struct Registration {
    /// The shortcut that macOS got last.
    current: Option<Shortcut>,
    /// The unavailable shortcut whose error the user saw.
    reported: Option<Shortcut>,
    /// Whether the user records a new shortcut.
    is_suspended: bool,
}

impl Registration {
    /// Records that the app removed the shortcut until the end of the recording.
    fn suspend(&mut self) {
        self.current = None;
        self.is_suspended = true;
    }

    /// Registers the shortcut of the settings if it changed. Returns an error
    /// only if the user did not see it before.
    fn update(
        &mut self,
        shortcut: Option<Shortcut>,
        register: impl FnOnce(Option<Shortcut>) -> Option<HotKeyError>,
    ) -> Option<HotKeyError> {
        if self.is_suspended {
            return None;
        }
        let is_known = self.reported == shortcut;
        if !is_known {
            self.reported = None;
        }
        if self.current == shortcut {
            return None;
        }
        self.current = shortcut;
        let error = register(shortcut);
        self.reported = shortcut.filter(|_| error.is_some());
        error.filter(|_| !is_known)
    }
}

/// Adds the icon to the menu bar and registers the shortcut.
pub fn init(awake: &Entity<Awake>, cx: &mut App) {
    let (hot_key_sender, mut events) = mpsc::unbounded();
    let icon_sender = hot_key_sender.clone();
    // The receiver exists until the app quits.
    let hot_keys = HotKeys::new(move |_| {
        let _ = hot_key_sender.unbounded_send(Event::HotKey);
    });
    let status = StatusItem::new(APP_NAME, &Command::ALL.map(Command::title), move |event| {
        let _ = icon_sender.unbounded_send(Event::Icon(event));
    });
    cx.set_global(MenuBar {
        status,
        hot_keys,
        registration: Registration::default(),
    });
    update_shortcut(cx);
    update_icon(awake, cx);
    cx.observe_global::<Settings>(update_shortcut).detach();
    cx.observe(awake, |awake, cx| update_icon(&awake, cx))
        .detach();
    cx.spawn(async move |cx| {
        while let Ok(event) = events.recv().await {
            cx.update(|cx| match event {
                Event::HotKey => Awake::shared(cx).update(cx, Awake::toggle),
                Event::Icon(StatusItemEvent::Click(position)) => panel::toggle(position, cx),
                Event::Icon(StatusItemEvent::Command(index)) => {
                    if let Some(command) = Command::ALL.get(index) {
                        command.run(cx);
                    }
                }
            });
        }
    })
    .detach();
}

/// Opens the panel, for example because the user opened the running app again.
/// The app has no other window that it could show.
pub fn show_panel(cx: &mut App) {
    let position = status(cx).and_then(StatusItem::position);
    match position {
        Some(position) => panel::open(position, cx),
        None => preferences::show(cx),
    }
}

/// Shows the icon as pressed while the panel is open.
pub fn set_highlighted(is_highlighted: bool, cx: &App) {
    if let Some(status) = status(cx) {
        status.set_highlighted(is_highlighted);
    }
}

fn status(cx: &App) -> Option<&StatusItem> {
    cx.try_global::<MenuBar>()?.status.as_ref()
}

/// What the icon shows.
#[derive(Debug, PartialEq, Eq)]
struct Appearance {
    symbol: &'static str,
    /// The state for screen readers.
    description: &'static str,
    /// The text next to the pointer.
    tooltip: &'static str,
    /// The remaining time.
    title: String,
}

impl Appearance {
    fn new(awake: &Awake, cx: &App) -> Self {
        if awake.rejection().is_some() && !awake.is_awake() {
            const DESCRIPTION: &str = "Yoake cannot keep this Mac awake, because macOS rejected \
                                       the request. Click the icon, and click Try again";
            return Self {
                symbol: REJECTED_SYMBOL,
                description: DESCRIPTION,
                tooltip: DESCRIPTION,
                title: String::new(),
            };
        }
        let (symbol, description) = if awake.is_awake() {
            (AWAKE_SYMBOL, "Yoake keeps this Mac awake")
        } else {
            (IDLE_SYMBOL, "This Mac can sleep")
        };
        let remaining = awake
            .remaining()
            .filter(|_| cx.global::<Settings>().shows_time);
        Self {
            symbol,
            description,
            tooltip: APP_NAME,
            title: remaining
                .map(yoake_core::short_duration)
                .unwrap_or_default(),
        }
    }
}

fn update_icon(awake: &Entity<Awake>, cx: &App) {
    let Some(status) = status(cx) else {
        return;
    };
    let appearance = Appearance::new(awake.read(cx), cx);
    status.set_symbol(appearance.symbol, appearance.description);
    status.set_tooltip(appearance.tooltip);
    status.set_title(&appearance.title);
}

/// Registers the shortcut of the settings if it changed.
fn update_shortcut(cx: &mut App) {
    if cx.try_global::<MenuBar>().is_none() {
        return;
    }
    let shortcut = cx.global::<Settings>().shortcut();
    let MenuBar {
        hot_keys: Some(hot_keys),
        registration,
        ..
    } = cx.global_mut::<MenuBar>()
    else {
        return;
    };
    let error = registration.update(shortcut, |shortcut| hot_keys.replace(shortcut).pop());
    if let Some(error) = error {
        toast::show_error(&error, cx);
    }
}

/// Disables the shortcut while the user records a new one.
pub fn suspend_shortcut(cx: &mut App) {
    if cx.try_global::<MenuBar>().is_none() {
        return;
    }
    let menu_bar = cx.global_mut::<MenuBar>();
    if let Some(hot_keys) = &mut menu_bar.hot_keys {
        hot_keys.replace(None);
    }
    menu_bar.registration.suspend();
}

/// Enables the shortcut again.
pub fn resume_shortcut(cx: &mut App) {
    if cx.try_global::<MenuBar>().is_none() {
        return;
    }
    cx.global_mut::<MenuBar>().registration.is_suspended = false;
    update_shortcut(cx);
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::fixtures::FakeMac;

    /// Updates the registration on a Mac on which other apps use some shortcuts.
    /// Returns whether the app registered a shortcut and whether it shows an
    /// error.
    fn update(
        registration: &mut Registration,
        shortcut: Option<&str>,
        used: &[&str],
    ) -> (bool, bool) {
        let mut is_registered = false;
        let shortcut = shortcut.map(|text| text.parse().unwrap());
        let error = registration.update(shortcut, |shortcut| {
            is_registered = true;
            shortcut
                .filter(|shortcut| used.contains(&shortcut.to_string().as_str()))
                .map(HotKeyError::Unavailable)
        });
        (is_registered, error.is_some())
    }

    #[test]
    fn a_shortcut_is_registered_only_after_a_change() {
        const USED: &[&str] = &["⌘1", "⌘2"];
        let mut registration = Registration::default();
        for (shortcut, expected) in [
            (None, (false, false)),
            (Some("⌘1"), (true, true)),
            // Another setting changed.
            (Some("⌘1"), (false, false)),
            (Some("⌘2"), (true, true)),
            (Some("⌘3"), (true, false)),
            (Some("⌘3"), (false, false)),
            (Some("⌘2"), (true, true)),
            (None, (true, false)),
            (Some("⌘2"), (true, true)),
        ] {
            let result = update(&mut registration, shortcut, USED);
            assert_eq!(result, expected, "{shortcut:?}");
        }
    }

    #[test]
    fn a_canceled_recording_shows_no_error_again() {
        const USED: &[&str] = &["⌘1"];
        let mut registration = Registration::default();
        assert_eq!(update(&mut registration, Some("⌘1"), USED), (true, true));
        registration.suspend();
        // Another setting changes during the recording.
        assert_eq!(update(&mut registration, Some("⌘1"), USED), (false, false));
        registration.is_suspended = false;
        assert_eq!(update(&mut registration, Some("⌘1"), USED), (true, false));

        // The user removes the shortcut and selects it again.
        registration.suspend();
        registration.is_suspended = false;
        assert_eq!(update(&mut registration, None, USED), (false, false));
        assert_eq!(update(&mut registration, Some("⌘1"), USED), (true, true));
    }

    #[gpui_kit::test]
    fn the_icon_shows_the_state(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Settings::default()));
        let mac = FakeMac::new();
        let awake = cx.update(|cx| mac.awake(cx));
        let appearance = |cx: &mut TestAppContext| awake.read_with(cx, Appearance::new);
        assert_eq!(appearance(cx).symbol, IDLE_SYMBOL);
        awake.update(cx, |awake, cx| awake.start_for(Some(60), cx));
        let active = appearance(cx);
        assert_eq!(
            (active.symbol, active.title.as_str()),
            (AWAKE_SYMBOL, "1:00")
        );
        assert_eq!(active.tooltip, APP_NAME);

        mac.0.borrow_mut().rejects_requests = true;
        awake.update(cx, |awake, cx| {
            awake.set_screen(yoake_core::Screen::StaysOn, cx);
        });
        // The earlier request keeps the Mac awake.
        assert_eq!(appearance(cx), active);
        awake.update(cx, |awake, cx| {
            awake.stop(cx);
            awake.start_for(Some(60), cx);
        });
        let rejected = appearance(cx);
        assert_eq!(rejected.symbol, REJECTED_SYMBOL);
        assert_eq!(rejected.title, "", "the Mac can sleep in this time");
        assert!(rejected.tooltip.contains("Try again"));
    }
}
