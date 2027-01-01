//! The window with the settings.

mod battery;
mod general;
mod history;
mod rules;

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, Context, Div, Entity, FocusHandle, KeystrokeEvent, Pixels, Render, Role,
    SharedString, Size, Stateful, Subscription, Window,
    component::{
        ActiveTheme as _, Icon, h_flex,
        scroll::ScrollableElement as _,
        tab::{Tab as TabItem, TabBar},
    },
    div,
    prelude::*,
    px, size, text,
};
use yoake_macos::LoginItemStatus;

use crate::{
    assets::IconName,
    awake::Awake,
    login_item::{LoginItem, MainApp},
    menu_bar,
    settings::Settings,
    theme::follow_appearance,
    ui::{
        app_icons::AppIcons,
        components::{close_window, control_text, note, window_root},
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

    const fn icon(self) -> IconName {
        match self {
            Self::General => IconName::Settings,
            Self::Rules => IconName::SlidersHorizontal,
            Self::Battery => IconName::Zap,
            Self::History => IconName::RotateCcwClock,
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
    if let Some((_, preferences)) = windows::find::<Preferences>(cx) {
        preferences.update(cx, |this, cx| this.select(tab, cx));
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

    fn tabs(&self, cx: &Context<Self>) -> Div {
        let selected = Tab::ALL.iter().position(|tab| *tab == self.tab);
        let tabs = Tab::ALL.map(|tab| {
            TabItem::new().aria_label(tab.label()).child(
                h_flex()
                    .gap_1p5()
                    .child(Icon::new(tab.icon()).size_4())
                    .child(control_text(tab.label())),
            )
        });
        let bar = TabBar::new("tabs")
            .segmented()
            .selected_index(selected.unwrap_or_default())
            .children(tabs)
            .on_click(cx.listener(|this, &index: &usize, _, cx| {
                this.select(Tab::ALL[index], cx);
            }));
        div()
            .flex()
            .flex_none()
            .justify_center()
            .pt_3()
            .pb_1()
            .child(bar)
    }
}

/// Creates a line with a name, an optional explanation, and a control.
fn setting(
    label: &'static str,
    explanation: Option<SharedString>,
    cx: &App,
    control: impl IntoElement,
) -> Stateful<Div> {
    div()
        .id(label)
        .flex()
        .items_center()
        .gap_4()
        .px_3()
        .py_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(text!(label))
                .children(explanation.map(|text| note(text, cx))),
        )
        .child(control)
}

impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page: AnyElement = match self.tab {
            Tab::General => self.general(cx).into_any_element(),
            Tab::Rules => self.rules(cx),
            Tab::Battery => self.battery(cx).into_any_element(),
            Tab::History => self.history(cx),
        };
        window_root(cx)
            .bg(cx.theme().background)
            .track_focus(&self.focus)
            .on_action(close_window)
            .flex()
            .flex_col()
            .child(self.tabs(cx))
            .child(
                div()
                    .id("page")
                    .role(Role::TabPanel)
                    .aria_label(self.tab.label())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    // Each page has its own scroll position.
                    .id(SharedString::from(format!("page-{}", self.tab.label())))
                    .child(page),
            )
    }
}
