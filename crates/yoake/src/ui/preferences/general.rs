//! The general settings.

use gpui_kit::{
    App, Context, Div, Keystroke, SharedString, Text, Window, component::ActiveTheme as _, div,
    prelude::*, px, text,
};
use yoake_macos::{LoginItemStatus, Shortcut};

use super::{Preferences, setting};
use crate::{
    actions::OpenWebsite,
    login_item, menu_bar,
    settings::{SESSION_LENGTHS, Settings, change},
    ui::components::{
        BUILD, Described as _, VERSION, button, choice, note, surface, switch_line, tooltip,
    },
};

/// The name of the setting that starts the app at login.
pub(in crate::ui) const LOGIN_ITEM_NAME: &str = "Start at login";
const SHORTCUT_NAME: &str = "Shortcut to start or stop";
const SHORTCUT_HINT: &str =
    "Click and press the new keys. Delete removes the shortcut. Esc cancels.";

/// The number of session lengths in a line.
const LENGTH_COLUMNS: u16 = 3;

/// Creates a line with a switch. A click on the text also changes the switch.
pub(super) fn switch_setting(
    label: &'static str,
    explanation: Option<(SharedString, gpui_kit::Hsla)>,
    is_on: bool,
    cx: &App,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> gpui_kit::Stateful<Div> {
    let (line, switch) = switch_line(label, label, is_on, on_change);
    // The switch has the same name. An explanation before the switch needs the name
    // for its context.
    let name = match explanation {
        Some(_) => text!(label),
        None => Text::new_inaccessible(label.into()),
    };
    line.px_3()
        .py_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(name)
                .children(explanation.map(|(text, color)| note(text, cx).text_color(color))),
        )
        .child(switch)
}

impl Preferences {
    pub(super) fn general(&self, cx: &Context<Self>) -> Div {
        let settings = cx.global::<Settings>();
        let version = match BUILD {
            Some(build) => format!("Yoake {VERSION} ({build})"),
            None => format!("Yoake {VERSION}"),
        };
        let lengths = choice(
            "Length of the session",
            &SESSION_LENGTHS,
            settings.quick_minutes,
            LENGTH_COLUMNS,
            |minutes, _, cx| change(cx, |settings| settings.quick_minutes = minutes),
        );
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_4()
            .px_6()
            .py_4()
            .child(
                surface(cx)
                    .py_1()
                    .child(self.login_setting(cx))
                    .child(switch_setting(
                        "Show the remaining time in the menu bar",
                        None,
                        settings.shows_time,
                        cx,
                        |is_on, _, cx| change(cx, |settings| settings.shows_time = is_on),
                    )),
            )
            .child(
                surface(cx)
                    .py_1()
                    .child(setting(
                        SHORTCUT_NAME,
                        Some("It works in every app.".into()),
                        cx,
                        self.shortcut_field(settings, cx),
                    ))
                    .child(setting(
                        "Length of the session",
                        Some("The shortcut starts it.".into()),
                        cx,
                        lengths,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .child(note(version, cx))
                    .child(
                        button("website", "Yoake on GitHub")
                            .outline()
                            .on_click(|_, _, cx| cx.dispatch_action(&OpenWebsite)),
                    ),
            )
    }

    fn login_setting(&self, cx: &Context<Self>) -> gpui_kit::Stateful<Div> {
        let explanation = match (&self.login_error, self.login_status) {
            (Some(error), _) => Some((error.clone(), cx.theme().danger)),
            (None, LoginItemStatus::Blocked) => Some((
                "macOS blocks the start. Turn this on, and allow Yoake in the System Settings."
                    .into(),
                cx.theme().muted_foreground,
            )),
            (None, LoginItemStatus::Off | LoginItemStatus::On) => None,
        };
        let preferences = cx.weak_entity();
        switch_setting(
            LOGIN_ITEM_NAME,
            explanation,
            self.login_status == LoginItemStatus::On,
            cx,
            move |is_enabled, _, cx| {
                // The window exists while the user clicks on it.
                let _ = preferences.update(cx, |this, cx| this.change_login_item(is_enabled, cx));
            },
        )
    }

    /// Reads the status of the login item again. The user can change it in the
    /// System Settings.
    pub(in crate::ui) fn update_login_status(&mut self, cx: &mut Context<Self>) {
        self.login_status = self.login_item.status();
        cx.notify();
    }

    fn change_login_item(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        self.login_error = login_item::change(&*self.login_item, is_enabled)
            .err()
            .map(|error| error.to_string().into());
        self.update_login_status(cx);
    }

    /// Creates the field that records the shortcut. The library has no such field,
    /// so the app reads the keys.
    fn shortcut_field(&self, settings: &Settings, cx: &Context<Self>) -> gpui_kit::Stateful<Div> {
        let text = match (self.is_recording, settings.shortcut()) {
            (true, _) => "Press the keys".to_owned(),
            (false, Some(shortcut)) => shortcut.label(),
            (false, None) => "None".to_owned(),
        };
        div()
            .id("shortcut-field")
            .flex_none()
            .tooltip(tooltip(SHORTCUT_HINT))
            .child(
                button("shortcut", text.clone())
                    .outline()
                    .accessibility_label(format!("{SHORTCUT_NAME}: {text}"))
                    .accessibility_description(SHORTCUT_HINT)
                    .toggled(self.is_recording)
                    .w(px(140.))
                    .when(self.is_recording, |this| this.border_color(cx.theme().ring))
                    .on_click(cx.listener(|this, _, window, cx| this.record(window, cx))),
            )
    }

    fn record(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_recording = true;
        self.focus.focus(window, cx);
        menu_bar::suspend_shortcut(cx);
        cx.notify();
    }

    pub(super) fn stop_recording(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.is_recording) {
            menu_bar::resume_shortcut(cx);
            cx.notify();
        }
    }

    /// Saves the pressed keys as the new shortcut.
    pub(super) fn record_key(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) {
        let key = keystroke.key.as_str();
        let shortcut = match (key, keystroke.modifiers.modified()) {
            ("escape", false) => {
                self.stop_recording(cx);
                return;
            }
            ("backspace" | "delete", false) => None,
            _ => match Shortcut::from_current_event() {
                Some(shortcut) => Some(shortcut.to_string()),
                // The user has pressed only a part of the shortcut.
                None => return,
            },
        };
        change(cx, |settings| settings.shortcut = shortcut);
        self.stop_recording(cx);
    }
}
