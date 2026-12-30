//! The general settings.

use gpui::{
    App, Context, Div, Keystroke, Role, SharedString, Toggled, Window, div, prelude::*, px,
};
use yoake_macos::{LoginItemStatus, Shortcut};

use super::{Preferences, setting};
use crate::{
    actions::OpenWebsite,
    login_item, menu_bar,
    settings::{SESSION_LENGTHS, Settings, change},
    theme::Theme,
    ui::components::{
        BUILD, Button, CONTROL_HEIGHT, VERSION, control, note, radio_group, surface,
        switch_control, tooltip, track,
    },
};

/// The name of the setting that starts the app at login.
pub(in crate::ui) const LOGIN_ITEM_NAME: &str = "Start at login";
const SHORTCUT_NAME: &str = "Shortcut to start or stop";

/// Creates a line with a switch. A click on the text also changes the switch.
pub(super) fn switch_setting(
    label: &'static str,
    explanation: Option<(SharedString, gpui::Hsla)>,
    is_on: bool,
    theme: &Theme,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    switch_control(label, label, is_on, theme, on_change)
        // With the border of the focus ring, the distance is 12.
        .px(px(11.))
        .py_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(label)
                .children(explanation.map(|(text, color)| note(text, theme).text_color(color))),
        )
        .child(track(is_on, theme))
}

impl Preferences {
    pub(super) fn general(&self, theme: &Theme, cx: &Context<Self>) -> Div {
        let settings = cx.global::<Settings>();
        let version = match BUILD {
            Some(build) => format!("Yoake {VERSION} ({build})"),
            None => format!("Yoake {VERSION}"),
        };
        let selected = SESSION_LENGTHS
            .into_iter()
            .find(|(minutes, _)| *minutes == settings.quick_minutes)
            .unwrap_or((settings.quick_minutes, ""));
        let lengths = radio_group(
            "Length of the session",
            &SESSION_LENGTHS,
            selected,
            |(_, label)| label,
            theme,
            |(minutes, _), _, cx| change(cx, |settings| settings.quick_minutes = minutes),
        );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .px_6()
            .py_4()
            .child(
                surface(theme)
                    .py_1()
                    .child(self.login_setting(theme, cx))
                    .child(switch_setting(
                        "Show the remaining time in the menu bar",
                        None,
                        settings.shows_time,
                        theme,
                        |is_on, _, cx| change(cx, |settings| settings.shows_time = is_on),
                    )),
            )
            .child(
                surface(theme)
                    .py_1()
                    .child(setting(
                        SHORTCUT_NAME,
                        Some("It works in every app.".into()),
                        theme,
                        self.shortcut_field(settings, theme, cx),
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .px_3()
                            .py_2()
                            .child("Length of the session")
                            .child(div().flex().child(lengths)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .child(note(version, theme))
                    .child(
                        Button::new("website", "Yoake on GitHub")
                            .on_click(|_, _, cx| cx.dispatch_action(&OpenWebsite)),
                    ),
            )
    }

    fn login_setting(&self, theme: &Theme, cx: &Context<Self>) -> gpui::Stateful<Div> {
        let explanation = match (&self.login_error, self.login_status) {
            (Some(error), _) => Some((error.clone(), theme.critical)),
            (None, LoginItemStatus::Blocked) => Some((
                "macOS blocks the start. Turn this on, and allow Yoake in the System Settings."
                    .into(),
                theme.text_muted,
            )),
            (None, LoginItemStatus::Off | LoginItemStatus::On) => None,
        };
        let preferences = cx.weak_entity();
        switch_setting(
            LOGIN_ITEM_NAME,
            explanation,
            self.login_status == LoginItemStatus::On,
            theme,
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

    fn shortcut_field(
        &self,
        settings: &Settings,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let text = match (self.is_recording, settings.shortcut()) {
            (true, _) => "Press the keys".to_owned(),
            (false, Some(shortcut)) => shortcut.label(),
            (false, None) => "None".to_owned(),
        };
        let hover = theme.control_hover;
        control("shortcut", Role::Button, SHORTCUT_NAME, theme)
            .aria_toggled(Toggled::from(self.is_recording))
            .aria_value(text.clone())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(140.))
            .h(CONTROL_HEIGHT)
            .rounded(px(6.))
            .bg(theme.control)
            .hover(move |style| style.bg(hover))
            .active(|style| style.opacity(0.7))
            .when(self.is_recording, |this| {
                this.border_color(theme.focus_ring)
            })
            .tooltip(tooltip(
                "Click and press the new keys. Delete removes the shortcut. Esc cancels.",
            ))
            .on_click(cx.listener(|this, _, window, cx| this.record(window, cx)))
            .child(text)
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
