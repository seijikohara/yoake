//! Tests of the windows with simulated input.

use std::{rc::Rc, time::Duration};

use gpui_kit::{
    Action, AnyWindowHandle, App, AppContext as _, Bounds, Entity, KeyUpEvent, Keystroke,
    Modifiers, Pixels, Render, Size, TestAppContext, VisualTestContext,
    base::Root,
    component::input,
    px, size,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use jiff::{SignedDuration, civil::time};
use yoake_core::{
    Afterwards, Condition, Days, EndReason, Load, PowerSource, Rule, Schedule, Screen, Unfinished,
    Until,
};
use yoake_macos::{ItemPosition, LoginItemStatus};

use crate::{
    actions,
    awake::{Awake, SLEEP_DELAY, describe},
    fixtures::{self, FakeMac},
    follow_notices,
    login_item::fake::FakeLoginItem,
    settings::Settings,
    theme,
    ui::{
        panel::{self, Panel},
        preferences::{self, LOGIN_ITEM_NAME, Preferences, Tab},
        toast::{self, Toast},
    },
    windows,
};

/// The panel needs less space than this height.
const PANEL: Size<Pixels> = size(px(340.), px(1_000.));

/// Creates the state that every window needs.
fn init(settings: Settings, cx: &mut App) -> (FakeMac, Entity<Awake>) {
    gpui_kit::init(cx);
    theme::init(cx);
    cx.set_reduce_motion(true);
    cx.set_global(settings);
    actions::init(cx);
    let mac = FakeMac::new();
    let awake = mac.awake(cx);
    (mac, awake)
}

fn open<V: Render + 'static>(
    size: Size<Pixels>,
    build: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::Context<V>) -> V,
    cx: &mut TestAppContext,
) -> (Entity<V>, &'static mut VisualTestContext) {
    let mut view = None;
    let window = cx.open_window(size, |window, cx| {
        let content = cx.new(|cx| build(window, cx));
        view = Some(content.clone());
        Root::new(content, window, cx)
    });
    let view = view.unwrap();
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.run_until_parked();
    (view, cx)
}

/// Returns the place of the control with this name for VoiceOver. A control that
/// is the last one is in front of the others.
fn control(name: &'static str, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    let bounds = cx.update(|window, cx| {
        window.render_frame(cx);
        let control = window.find_all_by_label(name).pop()?;
        Some(control.bounds())
    });
    bounds.or_else(|| cx.debug_bounds(name))
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let bounds = control(name, cx).unwrap_or_else(|| panic!("the window has no control {name:?}"));
    cx.simulate_click(bounds.center(), Modifiers::default());
}

/// Presses and releases a key. A focused control reacts to the release.
fn press(key: &'static str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
}

fn settings(cx: &mut VisualTestContext) -> Settings {
    cx.update(|_, cx| cx.global::<Settings>().clone())
}

// The panel

/// Opens the panel without rules.
fn open_panel(
    cx: &mut TestAppContext,
) -> (
    FakeMac,
    Entity<Awake>,
    Entity<Panel>,
    &'static mut VisualTestContext,
) {
    let (mac, awake) = cx.update(|cx| init(Settings::default(), cx));
    let (panel, cx) = open(PANEL, Panel::new, cx);
    (mac, awake, panel, cx)
}

/// Returns the end of the session as the panel shows it.
fn end(awake: &Entity<Awake>, cx: &VisualTestContext) -> Option<String> {
    awake.read_with(cx, |awake, _| {
        awake.session().map(|session| describe(&session.until))
    })
}

#[gpui_kit::test]
fn one_click_starts_a_session(cx: &mut TestAppContext) {
    let (mac, awake, _, cx) = open_panel(cx);
    assert!(control("Stop", cx).is_none());
    click("30 min", cx);
    assert_eq!(end(&awake, cx).as_deref(), Some("Until 23:18"));
    assert_eq!(mac.0.borrow().requests, [Screen::MayTurnOff]);

    click("Add 30 min", cx);
    assert_eq!(end(&awake, cx).as_deref(), Some("Until 23:48"));

    click("Stop", cx);
    assert_eq!(end(&awake, cx), None);
    assert!(mac.0.borrow().requests.is_empty());

    click("No end", cx);
    assert_eq!(end(&awake, cx).as_deref(), Some("Until you stop it"));
    assert!(control("Add 30 min", cx).is_none());
}

#[gpui_kit::test]
fn one_click_continues_the_last_session(cx: &mut TestAppContext) {
    let (mac, awake) = cx.update(|cx| init(Settings::default(), cx));
    let last_run = awake.update(cx, |awake, cx| {
        awake.start_for(Some(60), cx);
        Unfinished {
            session: awake.session().cloned(),
            rules: Vec::new(),
            seen_at: mac.0.borrow().now.timestamp(),
        }
    });
    drop(awake);
    mac.advance(SignedDuration::from_mins(20));
    let awake = cx.update(|cx| mac.awake_after(Some(last_run), cx));
    let (_, cx) = open(PANEL, Panel::new, cx);
    assert_eq!(end(&awake, cx), None);
    // The section is the first one, so its control is also the first in the order.
    cx.simulate_keystrokes("tab");
    press("enter", cx);
    assert_eq!(end(&awake, cx).as_deref(), Some("Until 23:48"));
    assert!(control("Continue: Until 23:48", cx).is_none());
}

#[gpui_kit::test]
fn the_buttons_and_the_keys_change_the_time(cx: &mut TestAppContext) {
    let (_, awake, _, cx) = open_panel(cx);
    click("Until: later", cx);
    click("Until: later", cx);
    click("Until: earlier", cx);
    click("Start", cx);
    assert_eq!(end(&awake, cx).as_deref(), Some("Until 00:00"));

    // The time follows the six lengths in the order of the focus.
    click("Stop", cx);
    cx.simulate_keystrokes("tab tab tab tab tab tab tab");
    cx.simulate_keystrokes("up up down tab up up down");
    click("Start", cx);
    assert_eq!(end(&awake, cx).as_deref(), Some("Until 01:01"));

    // The field accepts only the times of a day.
    cx.simulate_keystrokes("shift-tab 2 9 7 5");
    click("Start", cx);
    assert_eq!(end(&awake, cx).as_deref(), Some("Until 09:05"));

    let button = control("Until: later", cx).unwrap().center();
    cx.simulate_click(button, Modifiers::shift());
    click("Start", cx);
    assert_eq!(end(&awake, cx).as_deref(), Some("Until 10:05"));
}

#[gpui_kit::test]
fn the_mac_sleeps_after_a_command(cx: &mut TestAppContext) {
    let (mac, awake, _, cx) = open_panel(cx);
    click("Sleep when the session ends", cx);
    click("Until cargo build ends", cx);
    assert_eq!(end(&awake, cx).as_deref(), Some("Until cargo build ends"));
    // A second click does not start another session.
    click("Until cargo build ends", cx);
    let count = awake.read_with(cx, |awake, _| awake.history().len());
    assert_eq!(count, fixtures::history().len());

    mac.0
        .borrow_mut()
        .processes
        .retain(|process| process.name != "cargo");
    awake.update(cx, Awake::refresh);
    cx.run_until_parked();
    assert_eq!(end(&awake, cx), None);
    assert!(control("Until cargo build ends", cx).is_none());
    click("Stay awake", cx);
    assert!(!awake.read_with(cx, |awake, _| awake.sleeps_soon()));
    assert!(control("Stay awake", cx).is_none());
    assert_eq!(mac.0.borrow().sleeps, 0);
}

#[gpui_kit::test]
fn the_panel_repeats_a_rejected_request(cx: &mut TestAppContext) {
    let (mac, awake, _, cx) = open_panel(cx);
    mac.0.borrow_mut().rejects_requests = true;
    click("1 hour", cx);
    assert!(control("Add 30 min", cx).is_none());
    click("Try again", cx);
    assert!(!awake.read_with(cx, |awake, _| awake.is_awake()));

    mac.0.borrow_mut().rejects_requests = false;
    click("Try again", cx);
    assert_eq!(mac.0.borrow().requests, [Screen::MayTurnOff]);
    assert_eq!(end(&awake, cx).as_deref(), Some("Until 23:48"));
    assert!(control("Try again", cx).is_none());

    // An earlier request can still keep the Mac awake. The user can also give up.
    mac.0.borrow_mut().rejects_requests = true;
    click("Keep the displays on", cx);
    assert!(awake.read_with(cx, |awake, _| awake.is_awake()));
    assert!(control("Try again", cx).is_some());
    click("Stop", cx);
    assert_eq!(end(&awake, cx), None);
    assert!(control("Stop", cx).is_none());
}

#[gpui_kit::test]
fn the_message_about_the_sleep_disappears_with_the_sleep(cx: &mut TestAppContext) {
    let (mac, awake) = cx.update(|cx| init(Settings::default(), cx));
    cx.update(|cx| follow_notices(&awake, cx));
    let commands: [fn(&mut Awake, &mut gpui_kit::Context<Awake>); 2] =
        [Awake::cancel_sleep, |awake, cx| awake.start_for(None, cx)];
    for command in commands {
        mac.0.borrow_mut().processes = fixtures::processes();
        awake.update(cx, |awake, cx| {
            awake.set_afterwards(Afterwards::Sleep, cx);
            let process = awake.suggestions()[0];
            let until = Until::ProcessEnds {
                id: process.id,
                name: process.title(),
            };
            awake.start(until, cx);
        });
        mac.0.borrow_mut().processes.clear();
        awake.update(cx, Awake::refresh);
        assert_eq!(messages(cx), [COUNTDOWN]);
        awake.update(cx, command);
        assert_eq!(messages(cx), [""; 0]);
    }
}

const COUNTDOWN: &str = "The work is done. This Mac sleeps in 15 s";

/// Returns the visible messages at the lower edge of the display.
fn messages(cx: &mut TestAppContext) -> Vec<String> {
    cx.run_until_parked();
    let windows = cx.windows();
    windows
        .iter()
        .filter_map(|window| window.downcast::<Toast>())
        .map(|window| {
            let read =
                |toast: &mut Toast, _: &mut gpui_kit::Window, _: &mut gpui_kit::Context<Toast>| {
                    toast.message().to_owned()
                };
            window.update(cx, read).unwrap()
        })
        .collect()
}

#[gpui_kit::test]
fn another_message_does_not_hide_the_countdown(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(Settings::default(), cx);
        toast::show_sleep_countdown(cx);
        toast::show("First", cx);
        toast::show_error("Second", cx);
    });
    assert_eq!(messages(cx), [COUNTDOWN]);
    cx.update(toast::dismiss_sleep_countdown);
    assert_eq!(messages(cx), ["Second"]);
    // The message stays, because it does not announce a sleep.
    cx.update(toast::dismiss_sleep_countdown);
    assert_eq!(messages(cx), ["Second"]);

    // Nobody sees a message after the start of the sleep.
    cx.update(|cx| {
        toast::show_sleep_countdown(cx);
        toast::show("First", cx);
    });
    assert_eq!(messages(cx), [COUNTDOWN]);
    cx.executor().advance_clock(SLEEP_DELAY);
    assert_eq!(messages(cx), [""; 0]);
}

#[gpui_kit::test]
fn a_message_appears_after_the_user_closes_the_countdown(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(Settings::default(), cx);
        toast::show_sleep_countdown(cx);
        toast::show("First", cx);
    });
    cx.run_until_parked();
    let window = cx.windows()[0];
    let mut window = VisualTestContext::from_window(window, cx);
    // The text is on the left of the button.
    window.simulate_click(gpui_kit::point(px(150.), px(32.)), Modifiers::default());
    assert_eq!(messages(cx), ["First"]);
    cx.update(|cx| toast::show("Second", cx));
    assert_eq!(messages(cx), ["Second"]);
}

#[gpui_kit::test]
fn the_mac_waits_for_an_app_or_little_work(cx: &mut TestAppContext) {
    let (_, awake, _, cx) = open_panel(cx);
    assert!(control("Until Safari quits", cx).is_none());
    click("An app quits", cx);
    click("Until Safari quits", cx);
    assert_eq!(end(&awake, cx).as_deref(), Some("Until Safari quits"));
    let dock = control("Until Xcode quits", cx).unwrap();
    let menu_bar = control("Until Beacon quits", cx).unwrap();
    // The heading of the apps outside the Dock is between both lines.
    assert!(menu_bar.top() > dock.bottom());
    assert!(control("Until Helper quits", cx).is_none());
    click("An app quits", cx);
    assert!(control("Until Safari quits", cx).is_none());

    click("This Mac has little work", cx);
    let until = awake.read_with(cx, |awake, _| awake.session().unwrap().until.clone());
    assert_eq!(until, Until::Quiet { minutes: 10 });
}

#[gpui_kit::test]
fn the_switches_change_the_session_and_the_settings(cx: &mut TestAppContext) {
    let (mac, awake, _, cx) = open_panel(cx);
    click("1 hour", cx);
    click("Keep the displays on", cx);
    click("Sleep when the session ends", cx);
    assert_eq!(mac.0.borrow().requests, [Screen::StaysOn]);
    let session = awake.read_with(cx, |awake, _| awake.session().unwrap().clone());
    assert_eq!(session.afterwards, Afterwards::Sleep);
    let saved = settings(cx);
    assert_eq!(
        (saved.screen, saved.afterwards),
        (Screen::StaysOn, Afterwards::Sleep)
    );

    click("Keep the displays on", cx);
    assert_eq!(settings(cx).screen, Screen::MayTurnOff);
    assert_eq!(mac.0.borrow().requests, [Screen::MayTurnOff]);
}

#[gpui_kit::test]
fn a_click_anywhere_on_the_line_changes_a_switch(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open_panel(cx);
    let switch = control("Keep the displays on", cx).unwrap();
    let text = gpui_kit::point(px(24.), switch.center().y);
    let space = gpui_kit::point(switch.left() - px(20.), switch.center().y);
    for (position, screen) in [
        (text, Screen::StaysOn),
        (space, Screen::MayTurnOff),
        (switch.center(), Screen::StaysOn),
    ] {
        cx.simulate_click(position, Modifiers::default());
        assert_eq!(settings(cx).screen, screen, "{position:?}");
    }
}

#[gpui_kit::test]
fn the_tab_key_reaches_every_control(cx: &mut TestAppContext) {
    let (_, awake, _, cx) = open_panel(cx);
    cx.simulate_keystrokes("tab");
    press("enter", cx);
    assert_eq!(end(&awake, cx).as_deref(), Some("Until 23:03"));
    // The buttons in the sky are now before the focused one.
    cx.simulate_keystrokes("shift-tab shift-tab");
    press("space", cx);
    assert_eq!(end(&awake, cx), None);
    // "Stop" does not exist anymore, but the keys still work.
    let focused = |cx: &mut VisualTestContext| cx.update(|window, cx| window.focused(cx));
    cx.simulate_keystrokes("tab");
    let first = focused(cx).unwrap();
    let mut count = 1;
    loop {
        cx.simulate_keystrokes("tab");
        if focused(cx) == Some(first.clone()) {
            break;
        }
        count += 1;
        assert!(count < 100, "the focus never returns to the first control");
    }
    // Six lengths, the hour, the minute, "Start", three commands, two other ends, two
    // switches, and three commands at the lower edge.
    assert_eq!(count, 6 + 2 + 1 + 3 + 2 + 2 + 3);
}

const ICON: ItemPosition = ItemPosition {
    display: 1,
    x: 900.,
    y: 24.,
};

/// Opens the panel in the window that the app creates below the icon.
fn open_below_icon(cx: &mut TestAppContext) -> AnyWindowHandle {
    cx.update(|cx| panel::open(ICON, cx));
    cx.run_until_parked();
    let [window] = cx.windows()[..] else {
        panic!("one window is open");
    };
    // The window of a test does not report its new size, and does not get the focus.
    cx.update_window(window, |_, window, cx| {
        window.bounds_changed(cx);
        window.activate_window();
    })
    .unwrap();
    cx.run_until_parked();
    window
}

#[gpui_kit::test]
fn the_window_of_the_panel_has_the_height_of_its_content(cx: &mut TestAppContext) {
    /// The space below the commands at the lower edge.
    const PADDING: Pixels = px(8.);
    cx.update(|cx| init(Settings::default(), cx));
    let window = open_below_icon(cx);
    let cx = VisualTestContext::from_window(window, cx).into_mut();
    let height = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let end = control("Quit Yoake", cx).unwrap().bottom() + PADDING;
        let height = cx.update(|window, cx| {
            // The window of a test does not report its new size.
            window.bounds_changed(cx);
            window.viewport_size().height
        });
        assert_eq!(height, end.ceil());
        height
    };
    let closed = height(cx);
    click("An app quits", cx);
    let open = height(cx);
    assert!(open > closed);
    click("An app quits", cx);
    assert_eq!(height(cx), closed);
}

#[gpui_kit::test]
fn the_escape_key_closes_the_panel(cx: &mut TestAppContext) {
    let (_, awake) = cx.update(|cx| init(Settings::default(), cx));
    let window = open_below_icon(cx);
    cx.simulate_keystrokes(window, "escape");
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    // Without the panel and a session, the app does not observe the Mac.
    assert!(awake.read_with(cx, |awake, _| !awake.is_awake()));
}

#[gpui_kit::test]
fn the_panel_closes_when_another_window_gets_the_focus(cx: &mut TestAppContext) {
    cx.update(|cx| init(Settings::default(), cx));
    let window = open_below_icon(cx);
    VisualTestContext::from_window(window, cx)
        .into_mut()
        .deactivate_window();
    assert!(cx.windows().is_empty());
}

#[gpui_kit::test]
fn another_start_of_the_app_keeps_one_panel(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(Settings::default(), cx);
        // The window of the first panel does not exist yet.
        panel::open(ICON, cx);
    });
    open_below_icon(cx);
    cx.update(|cx| panel::open(ICON, cx));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    cx.update(panel::close);
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

#[gpui_kit::test]
fn the_panel_can_close_before_its_window_exists(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(Settings::default(), cx);
        panel::open(ICON, cx);
        panel::close(cx);
    });
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    open_below_icon(cx);
}

/// Checks that a command in the panel opens the settings and closes the panel.
fn check_settings_replace_panel(run: impl FnOnce(&mut VisualTestContext), cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(Settings::default(), cx);
        cx.on_action(|_: &actions::ShowSettings, cx| preferences::show(cx));
    });
    let panel = open_below_icon(cx);
    run(VisualTestContext::from_window(panel, cx).into_mut());
    cx.run_until_parked();
    let [settings] = cx.windows()[..] else {
        panic!("only the settings are open");
    };
    assert_ne!(settings, panel);
}

#[gpui_kit::test]
fn the_settings_command_closes_the_panel(cx: &mut TestAppContext) {
    check_settings_replace_panel(|cx| click("Settings", cx), cx);
}

#[gpui_kit::test]
fn the_rules_command_closes_the_panel(cx: &mut TestAppContext) {
    check_settings_replace_panel(|cx| click("Rules, 0 on", cx), cx);
}

#[gpui_kit::test]
fn the_shortcut_of_the_settings_closes_the_panel(cx: &mut TestAppContext) {
    check_settings_replace_panel(|cx| cx.simulate_keystrokes("cmd-,"), cx);
}

#[gpui_kit::test]
fn the_sun_rises_only_at_the_start_of_a_session(cx: &mut TestAppContext) {
    let (_, awake) = cx.update(|cx| init(Settings::default(), cx));
    awake.update(cx, |awake, cx| awake.start_for(Some(60), cx));
    let (panel, cx) = open(PANEL, Panel::new, cx);
    let rises = |cx: &VisualTestContext| panel.read_with(cx, |panel, _| panel.sunrise.is_some());
    assert!(!rises(cx), "the session started before");

    click("Stop", cx);
    assert!(!rises(cx));
    click("1 hour", cx);
    assert!(rises(cx));
    let first = panel.read_with(cx, |panel, _| panel.sunrise);
    click("Add 30 min", cx);
    assert_eq!(panel.read_with(cx, |panel, _| panel.sunrise), first);
}

#[gpui_kit::test]
fn a_low_display_shows_the_sky_and_the_commands(cx: &mut TestAppContext) {
    const HEIGHT: Pixels = px(420.);
    let (_, _, panel, cx) = open_panel(cx);
    let complete = control("Quit Yoake", cx).unwrap().bottom();
    assert!(complete > HEIGHT);
    panel.update(cx, |panel, cx| {
        panel.max_height = HEIGHT;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(control("Quit Yoake", cx).unwrap().bottom() < HEIGHT);
    click("15 min", cx);
    assert!(control("Stop", cx).is_some());
}

// The settings

/// The time that a dialog needs to disappear.
const DIALOG_TIME: Duration = Duration::from_secs(1);

fn open_settings(
    tab: Tab,
    settings: Settings,
    cx: &mut TestAppContext,
) -> (
    FakeMac,
    Entity<Awake>,
    Entity<Preferences>,
    &'static mut VisualTestContext,
) {
    let (mac, awake) = cx.update(|cx| init(settings, cx));
    let (preferences, cx) = open(preferences::SIZE, Preferences::new, cx);
    preferences.update(cx, |preferences, cx| preferences.select(tab, cx));
    cx.run_until_parked();
    (mac, awake, preferences, cx)
}

#[gpui_kit::test]
fn the_rules_command_opens_the_page_with_the_rules(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open_panel(cx);
    click("Rules, 0 on", cx);
    cx.run_until_parked();
    let (window, _) = cx
        .update(|_, cx| windows::find::<Preferences>(cx))
        .expect("the settings are open");
    let mut window = VisualTestContext::from_window(window, &cx.cx);
    window.run_until_parked();
    assert!(control("Add rule", &mut window).is_some());

    // The open window shows another page instead of a second window.
    window
        .cx
        .update(|cx| preferences::show_tab(Tab::History, cx));
    window.run_until_parked();
    assert!(control("Clear history", &mut window).is_some());
    // The panel is the other window.
    assert_eq!(window.windows().len(), 2);
}

#[gpui_kit::test]
fn the_general_page_changes_the_settings(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open_settings(Tab::General, Settings::default(), cx);
    click("Show the remaining time in the menu bar", cx);
    click("2 hours", cx);
    let saved = settings(cx);
    assert!(!saved.shows_time);
    assert_eq!(saved.quick_minutes, Some(120));
    click("No end", cx);
    assert_eq!(settings(cx).quick_minutes, None);
}

#[gpui_kit::test]
fn the_user_can_remove_the_shortcut(cx: &mut TestAppContext) {
    const FIELD: &str = "Shortcut to start or stop: ⌃⌥⌘Y";
    let (_, _, _, cx) = open_settings(Tab::General, fixtures::settings(), cx);
    click(FIELD, cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(settings(cx).shortcut, fixtures::settings().shortcut);
    assert_eq!(cx.windows().len(), 1, "Esc cancels only the recording");

    click(FIELD, cx);
    cx.simulate_keystrokes("backspace");
    assert_eq!(settings(cx).shortcut, None);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

/// Opens the settings with a login item that exists only in the test.
fn open_login_item(
    item: FakeLoginItem,
    cx: &mut TestAppContext,
) -> (
    Rc<FakeLoginItem>,
    Entity<Preferences>,
    &'static mut VisualTestContext,
) {
    let (_, _, preferences, cx) = open_settings(Tab::General, Settings::default(), cx);
    let item = Rc::new(item);
    preferences.update(cx, |preferences, cx| {
        preferences.login_item = item.clone();
        preferences.update_login_status(cx);
    });
    cx.run_until_parked();
    (item, preferences, cx)
}

fn login_status(preferences: &Entity<Preferences>, cx: &VisualTestContext) -> LoginItemStatus {
    preferences.read_with(cx, |preferences, _| preferences.login_status)
}

#[gpui_kit::test]
fn a_click_changes_the_login_item(cx: &mut TestAppContext) {
    let (item, preferences, cx) = open_login_item(FakeLoginItem::default(), cx);
    click(LOGIN_ITEM_NAME, cx);
    assert_eq!(login_status(&preferences, cx), LoginItemStatus::On);
    click(LOGIN_ITEM_NAME, cx);
    assert_eq!(login_status(&preferences, cx), LoginItemStatus::Off);
    assert_eq!(*item.calls.borrow(), ["add", "remove"]);
}

#[gpui_kit::test]
fn the_settings_show_why_the_login_item_did_not_change(cx: &mut TestAppContext) {
    let item = FakeLoginItem {
        error: Some("Operation not permitted"),
        ..FakeLoginItem::default()
    };
    let (_, preferences, cx) = open_login_item(item, cx);
    click(LOGIN_ITEM_NAME, cx);
    let error = preferences.read_with(cx, |preferences, _| preferences.login_error.clone());
    assert!(error.unwrap().contains("Operation not permitted"));
    assert_eq!(login_status(&preferences, cx), LoginItemStatus::Off);
}

#[gpui_kit::test]
fn the_settings_follow_the_system_settings(cx: &mut TestAppContext) {
    let (item, preferences, cx) = open_login_item(FakeLoginItem::new(LoginItemStatus::On), cx);
    cx.deactivate_window();
    item.status.set(LoginItemStatus::Blocked);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert_eq!(login_status(&preferences, cx), LoginItemStatus::Blocked);
    click(LOGIN_ITEM_NAME, cx);
    assert_eq!(*item.calls.borrow(), ["show_system_settings"]);
}

#[gpui_kit::test]
fn a_new_rule_starts_immediately(cx: &mut TestAppContext) {
    let (_, awake, _, cx) = open_settings(Tab::Rules, Settings::default(), cx);
    click("Add rule", cx);
    // The rule is not complete without a name.
    click("A command runs", cx);
    click("Save rule", cx);
    cx.simulate_keystrokes("enter");
    assert!(settings(cx).rules.is_empty());

    cx.simulate_input("rsync");
    click("Keep the displays on", cx);
    click("Save rule", cx);
    let expected = Rule {
        id: 1,
        condition: Condition::CommandRuns("rsync".to_owned()),
        screen: Screen::StaysOn,
        is_enabled: true,
    };
    assert_eq!(settings(cx).rules, [expected]);
    assert!(awake.read_with(cx, |awake, _| awake.is_awake()));

    click("While rsync runs", cx);
    assert!(!settings(cx).rules[0].is_enabled);
    assert!(!awake.read_with(cx, |awake, _| awake.is_awake()));
}

#[gpui_kit::test]
fn the_editor_offers_every_condition(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open_settings(Tab::Rules, Settings::default(), cx);
    let mut add = |clicks: &[&'static str]| {
        click("Add rule", cx);
        for name in clicks {
            click(name, cx);
        }
        click("Save rule", cx);
        settings(cx).rules.pop().unwrap().condition.description()
    };
    assert_eq!(add(&["Xcode"]), "While Xcode runs");
    assert_eq!(
        add(&["External display"]),
        "While an external display is connected"
    );
    assert_eq!(
        add(&["Power adapter"]),
        "While the Mac uses a power adapter"
    );
    assert_eq!(
        add(&["Busy processors", "25%"]),
        "While the processors are at least 25% busy"
    );
    let days = ["Days and times", "Fri", "Sun", "From: later", "To: earlier"];
    assert_eq!(
        add(&days),
        "Monday, Tuesday, Wednesday, Thursday, and Sunday, 09:15 to 17:45"
    );
}

#[gpui_kit::test]
fn the_arrow_keys_select_the_options(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open_settings(Tab::Rules, Settings::default(), cx);
    click("Add rule", cx);
    let is_selected = |name: &str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find_by_label(name).checked()
        })
    };
    // The pages are before the conditions in the order of the focus.
    cx.simulate_keystrokes("tab tab right");
    assert_eq!(is_selected("A command runs", cx), Some(true));
    // The text field of the command does not take the focus.
    cx.simulate_keystrokes("right");
    assert_eq!(is_selected("Days and times", cx), Some(true));
}

#[gpui_kit::test]
fn the_editor_lists_the_apps_in_the_menu_bar(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open_settings(Tab::Rules, Settings::default(), cx);
    click("Add rule", cx);
    let dock = control("Xcode", cx).unwrap();
    let menu_bar = control("Beacon", cx).unwrap();
    assert!(menu_bar.top() > dock.bottom());
    assert!(control("Helper", cx).is_none());
}

#[gpui_kit::test]
fn an_edited_rule_keeps_its_identity(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open_settings(Tab::Rules, fixtures::settings(), cx);
    click("Edit: While ffmpeg runs", cx);
    click("Name of the command", cx);
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("make");
    cx.simulate_keystrokes("enter");
    let rule = settings(cx).rules.pop().unwrap();
    assert_eq!(rule.condition, Condition::CommandRuns("make".to_owned()));
    assert_eq!((rule.id, rule.is_enabled), (3, false));

    // Esc closes the editor without a change, and then the window.
    click("Edit: Monday to Friday, 09:00 to 18:00", cx);
    click("Sat", cx);
    cx.simulate_keystrokes("escape");
    assert!(control("Save", cx).is_none());
    let schedule = Schedule {
        days: Days::WORKDAYS,
        from: time(9, 0, 0, 0),
        to: time(18, 0, 0, 0),
    };
    assert_eq!(
        settings(cx).rules[1].condition,
        Condition::Schedule(schedule)
    );
    click("Delete: While make runs", cx);
    assert_eq!(settings(cx).rules.len(), 2);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

#[gpui_kit::test]
fn the_edit_menu_changes_the_name_of_the_command(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open_settings(Tab::Rules, Settings::default(), cx);
    click("Add rule", cx);
    click("A command runs", cx);
    cx.simulate_input("make");
    let mut choose = |action: Box<dyn Action>| {
        cx.update(|window, cx| window.dispatch_action(action, cx));
        cx.run_until_parked();
        cx.update(|window, _| {
            let field = window.find_by_label("Name of the command");
            field.value().unwrap_or_default().to_owned()
        })
    };
    assert_eq!(choose(Box::new(input::SelectAll)), "make");
    assert_eq!(choose(Box::new(input::Cut)), "");
    assert_eq!(choose(Box::new(input::Undo)), "make");
    assert_eq!(choose(Box::new(input::Redo)), "");
    assert_eq!(choose(Box::new(input::Paste)), "make");
    choose(Box::new(input::SelectAll));
    choose(Box::new(input::Copy));
    choose(Box::new(input::Paste));
    assert_eq!(choose(Box::new(input::Paste)), "makemake");
}

#[gpui_kit::test]
fn the_battery_page_protects_the_battery(cx: &mut TestAppContext) {
    let (mac, awake, _, cx) = open_settings(Tab::Battery, Settings::default(), cx);
    awake.update(cx, |awake, cx| awake.start_for(Some(60), cx));
    mac.0.borrow_mut().power.source = PowerSource::Battery;
    mac.0.borrow_mut().power.charge = Some(40);
    awake.update(cx, Awake::refresh);
    assert!(awake.read_with(cx, |awake, _| awake.is_awake()));
    click("50%", cx);
    assert_eq!(settings(cx).guard.minimum_charge, Some(50));
    awake.read_with(cx, |awake, _| {
        assert!(!awake.is_awake());
        assert!(matches!(awake.history()[0].reason(), EndReason::Battery(_)));
    });

    click("Off", cx);
    click("Allow sleep in the low power mode", cx);
    click("Stay awake only with a power adapter", cx);
    let guard = settings(cx).guard;
    assert_eq!(guard.minimum_charge, None);
    assert!(guard.respects_low_power_mode && guard.needs_adapter);
}

#[gpui_kit::test]
fn the_app_asks_before_it_clears_the_history(cx: &mut TestAppContext) {
    let (_, awake, _, cx) = open_settings(Tab::History, Settings::default(), cx);
    let count = |cx: &VisualTestContext| awake.read_with(cx, |awake, _| awake.history().len());
    for (answer, remaining) in [("Cancel", fixtures::history().len()), ("Clear history", 0)] {
        click("Clear history", cx);
        // The dialog is in front of the page.
        click(answer, cx);
        cx.executor().advance_clock(DIALOG_TIME);
        cx.run_until_parked();
        assert_eq!(count(cx), remaining);
    }
    assert!(control("Clear history", cx).is_none());
}

#[gpui_kit::test]
fn the_keys_close_the_question_without_a_loss(cx: &mut TestAppContext) {
    let (_, awake, _, cx) = open_settings(Tab::History, Settings::default(), cx);
    for key in ["escape", "enter"] {
        click("Clear history", cx);
        assert!(control("Cancel", cx).is_some());
        press(key, cx);
        cx.executor().advance_clock(DIALOG_TIME);
        cx.run_until_parked();
        // The window of the settings stays open.
        assert!(control("Cancel", cx).is_none());
        assert!(control("Clear history", cx).is_some());
        let count = awake.read_with(cx, |awake, _| awake.history().len());
        assert_eq!(count, fixtures::history().len());
    }
}

#[gpui_kit::test]
fn the_keys_select_a_page_and_the_days(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open_settings(Tab::General, Settings::default(), cx);
    cx.simulate_keystrokes("tab right");
    assert!(control("Add rule", cx).is_none());
    press("space", cx);
    click("Add rule", cx);
    click("Days and times", cx);
    // The days follow the conditions in the order of the focus.
    cx.simulate_keystrokes("tab tab right");
    press("space", cx);
    click("Save rule", cx);
    let condition = settings(cx).rules.pop().unwrap().condition;
    let Condition::Schedule(schedule) = condition else {
        panic!("the rule has another condition: {condition:?}");
    };
    assert_ne!(schedule.days, Days::WORKDAYS);
    assert_eq!(
        (schedule.from, schedule.to),
        (time(9, 0, 0, 0), time(18, 0, 0, 0))
    );
}

#[gpui_kit::test]
fn the_history_contains_the_stopped_session(cx: &mut TestAppContext) {
    let (mac, awake, _, cx) = open_panel(cx);
    click("1 hour", cx);
    mac.advance(SignedDuration::from_mins(20));
    click("Stop", cx);
    let record = awake.read_with(cx, |awake, _| awake.history()[0].clone());
    assert_eq!(record.reason(), EndReason::Stopped);
    let length = record.ended_at().duration_since(record.started_at());
    assert_eq!(length, SignedDuration::from_mins(20));
}

// VoiceOver

/// Returns the names, the values, and the descriptions that VoiceOver reads.
fn spoken(cx: &mut VisualTestContext) -> Vec<String> {
    cx.simulate_accessibility_activation();
    let tree = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.debug_a11y_tree_json().unwrap()
    });
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap().values();
    nodes
        .flat_map(|node| ["label", "value", "description"].map(|key| node["aria"][key].as_str()))
        .flatten()
        .map(str::to_owned)
        .collect()
}

fn expect_spoken(texts: &[&str], cx: &mut VisualTestContext) {
    let spoken = spoken(cx);
    for text in texts {
        assert!(
            spoken.iter().any(|spoken| spoken == text),
            "VoiceOver does not read {text:?}: {spoken:#?}"
        );
    }
}

#[gpui_kit::test]
fn voiceover_reads_the_texts_of_the_panel(cx: &mut TestAppContext) {
    cx.update(|cx| init(fixtures::settings(), cx));
    let (_, cx) = open(PANEL, Panel::new, cx);
    expect_spoken(
        &[
            // The end at a time of the day
            "in 57 min",
            // The details of the buttons
            "⌃⌥⌘Y. The shortcut starts this session in every app",
            "orchard, 12 min",
            "Collapsed",
            &format!("For 10 min: {}", Load::quiet_limits()),
            // The other programs
            "Safari",
            "A video plays. The displays stay on",
            "backupd",
            "Time Machine makes a backup",
        ],
        cx,
    );
    // The title and the field have the same name.
    let names = spoken(cx).into_iter().filter(|text| text == "Until");
    assert_eq!(names.count(), 2);
    click("An app quits", cx);
    expect_spoken(&["Expanded"], cx);
}

#[gpui_kit::test]
fn voiceover_reads_the_texts_of_the_settings(cx: &mut TestAppContext) {
    let (_, _, preferences, cx) = open_settings(Tab::General, fixtures::settings(), cx);
    let pages: [(Tab, &[&str]); 4] = [
        (
            Tab::General,
            &[
                "Shortcut to start or stop",
                "It works in every app.",
                "Length of the session",
                "The shortcut starts it.",
            ],
        ),
        (
            Tab::Rules,
            &[
                "This Mac stays awake while the condition of a rule is true.",
                "While Final Cut Pro runs",
                "The displays stay on",
            ],
        ),
        (
            Tab::Battery,
            &[
                "86%",
                "Power adapter",
                "Sessions and rules can keep this Mac awake now.",
                "Below it, this Mac can sleep.",
                "Also with a power adapter.",
            ],
        ),
        (
            Tab::History,
            &[
                "Sessions and rules in the last 7 days",
                "While Final Cut Pro runs",
                "3 h 40 min",
                "Rule: completed",
                "Until npm run build ends",
                "26 min",
                "Session: completed",
            ],
        ),
    ];
    for (tab, texts) in pages {
        preferences.update(cx, |preferences, cx| preferences.select(tab, cx));
        cx.run_until_parked();
        expect_spoken(texts, cx);
    }
}

#[gpui_kit::test]
fn voiceover_reads_the_explanation_of_an_empty_page(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open_settings(Tab::Rules, Settings::default(), cx);
    expect_spoken(
        &[
            "No rules yet",
            "A rule keeps this Mac awake without a click, for example while an app or a command \
             runs.",
        ],
        cx,
    );
}
