//! The window with the settings.

mod battery;
mod general;
mod history;
mod rules;

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, Entity, FocusHandle, KeystrokeEvent, Pixels, Render, Role,
    SharedString, Size, Stateful, Subscription, Window, div, prelude::*, px, size,
};
use yoake_macos::LoginItemStatus;

use crate::{
    assets::Icon,
    awake::Awake,
    login_item::{LoginItem, MainApp},
    menu_bar,
    settings::Settings,
    theme::{ActiveTheme as _, Theme, follow_appearance},
    ui::{
        app_icons::AppIcons,
        components::{close_window, control, icon, note, window_root},
    },
    windows,
};

#[cfg(test)]
pub(super) use general::LOGIN_ITEM_NAME;
use rules::Draft;

pub const SIZE: Size<Pixels> = size(px(560.), px(480.));

/// A page of the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    General,
    Rules,
    Battery,
    History,
}

impl Tab {
    const ALL: [Self; 4] = [Self::General, Self::Rules, Self::Battery, Self::History];

    const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Rules => "Rules",
            Self::Battery => "Battery",
            Self::History => "History",
        }
    }

    const fn icon(self) -> Icon {
        match self {
            Self::General => Icon::Settings,
            Self::Rules => Icon::Rules,
            Self::Battery => Icon::Bolt,
            Self::History => Icon::History,
        }
    }
}

/// The view of the settings.
pub struct Preferences {
    focus: FocusHandle,
    tab: Tab,
    awake: Entity<Awake>,
    icons: Entity<AppIcons>,
    /// Whether the window waits for a new shortcut.
    is_recording: bool,
    /// The rule that the user edits.
    draft: Option<Draft>,
    pub(super) login_item: Rc<dyn LoginItem>,
    /// The status of the login item when the window last read it.
    pub(super) login_status: LoginItemStatus,
    /// The reason why the last change of the login item failed.
    pub(super) login_error: Option<SharedString>,
    _subscriptions: [Subscription; 8],
}

/// Shows the window with the settings.
pub fn show(cx: &mut App) {
    crate::ui::panel::close(cx);
    windows::show_single("Yoake Settings", SIZE, cx, Preferences::new);
}

/// Shows one page of the settings.
pub fn show_tab(tab: Tab, cx: &mut App) {
    crate::ui::panel::close(cx);
    let existing = cx
        .windows()
        .into_iter()
        .find_map(|window| window.downcast::<Preferences>());
    if let Some(window) = existing {
        // The window can close at the same time.
        let _ = window.update(cx, |this, _, cx| this.select(tab, cx));
    }
    windows::show_single("Yoake Settings", SIZE, cx, move |window, cx| {
        let mut this = Preferences::new(window, cx);
        this.tab = tab;
        this
    });
}

impl Preferences {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let awake = Awake::shared(cx);
        // Without a session, the app does not observe the Mac regularly.
        awake.update(cx, Awake::refresh);
        let icons = AppIcons::shared(cx);
        let (this, handle) = (cx.weak_entity(), window.window_handle());
        Self {
            focus,
            tab: Tab::default(),
            is_recording: false,
            draft: None,
            login_status: MainApp.status(),
            login_item: Rc::new(MainApp),
            login_error: None,
            _subscriptions: [
                follow_appearance(window, cx),
                // The keys work only while a control or the window has the focus.
                // For example, "Save rule" disappears after its click.
                cx.on_focus_lost(window, |this, window, cx| this.focus.focus(window, cx)),
                cx.observe_global::<Settings>(|_, cx| cx.notify()),
                cx.observe(&awake, |_, _, cx| cx.notify()),
                cx.observe(&icons, |_, _, cx| cx.notify()),
                cx.observe_window_activation(window, |this, window, cx| {
                    if window.is_window_active() {
                        this.update_login_status(cx);
                        this.awake.update(cx, Awake::refresh);
                    } else {
                        // The shortcut must work in the other apps.
                        this.stop_recording(cx);
                    }
                }),
                // The key bindings have priority over the key events of an
                // element, so Esc would close the window.
                cx.intercept_keystrokes(move |event, window, cx| {
                    if window.window_handle() == handle {
                        this.update(cx, |this, cx| this.intercept_key(event, cx))
                            .ok();
                    }
                }),
                // The shortcut must work again after the window closes.
                cx.on_release(|this, cx| {
                    if this.is_recording {
                        menu_bar::resume_shortcut(cx);
                    }
                }),
            ],
            awake,
            icons,
        }
    }

    /// Shows another page.
    pub fn select(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.stop_recording(cx);
        self.tab = tab;
        cx.notify();
    }

    /// Uses the keys that belong to the shortcut field or to the open editor.
    fn intercept_key(&mut self, event: &KeystrokeEvent, cx: &mut Context<Self>) {
        if self.is_recording {
            cx.stop_propagation();
            self.record_key(&event.keystroke, cx);
            return;
        }
        let is_escape = event.keystroke.key == "escape" && !event.keystroke.modifiers.modified();
        if is_escape && self.tab == Tab::Rules && self.draft.is_some() {
            cx.stop_propagation();
            self.cancel_draft(cx);
        }
    }

    fn tabs(&self, theme: &Theme, cx: &Context<Self>) -> Stateful<Div> {
        let tabs = Tab::ALL.map(|tab| {
            let is_selected = tab == self.tab;
            let hover = theme.hover;
            let color = if is_selected {
                theme.text
            } else {
                theme.text_muted
            };
            control(tab.label(), Role::Tab, tab.label(), theme)
                .aria_selected(is_selected)
                .flex()
                .items_center()
                .gap_1p5()
                .h(px(30.))
                .px_3()
                .rounded(px(6.))
                .text_color(color)
                .when(is_selected, |this| this.bg(theme.control))
                .when(!is_selected, |this| {
                    this.hover(move |style| style.bg(hover))
                })
                .active(|style| style.opacity(0.7))
                .on_click(cx.listener(move |this, _, _, cx| this.select(tab, cx)))
                .child(icon(tab.icon(), color))
                .child(tab.label())
        });
        div()
            .id("tabs")
            .role(Role::TabList)
            .aria_label("Settings")
            .flex()
            .flex_none()
            .justify_center()
            .gap_1()
            .pt_3()
            .pb_1()
            .children(tabs)
    }
}

/// Creates a line with a name, an optional explanation, and a control.
fn setting(
    label: &'static str,
    explanation: Option<SharedString>,
    theme: &Theme,
    control: impl IntoElement,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_4()
        .px_3()
        .py_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(label)
                .children(explanation.map(|text| note(text, theme))),
        )
        .child(control)
}

impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let page: AnyElement = match self.tab {
            Tab::General => self.general(&theme, cx).into_any_element(),
            Tab::Rules => self.rules(&theme, cx).into_any_element(),
            Tab::Battery => self.battery(&theme, cx).into_any_element(),
            Tab::History => self.history(&theme, cx).into_any_element(),
        };
        window_root(&theme)
            .bg(theme.panel)
            .track_focus(&self.focus)
            .on_action(close_window)
            .flex()
            .flex_col()
            .child(self.tabs(&theme, cx))
            .child(
                div()
                    // Each page has its own scroll position.
                    .id(SharedString::from(format!("page-{}", self.tab.label())))
                    .role(Role::TabPanel)
                    .aria_label(self.tab.label())
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(page.into_any_element()),
            )
    }
}
