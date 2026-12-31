//! The panel below the icon in the menu bar.

mod hero;
mod sections;
mod sky;

use gpui_kit::{
    App, Context, Entity, FocusHandle, Pixels, Render, ScrollHandle, Size, Subscription, Window,
    component::{scroll::ScrollableElement as _, time_field::TimeFieldState},
    div,
    prelude::*,
    px, size,
};
use jiff::Timestamp;
use yoake_macos::{ItemPosition, reduces_motion};

use crate::{
    actions::CloseWindow,
    awake::Awake,
    menu_bar,
    popover::{self, fit_to_content},
    theme::{follow_appearance, glass},
    ui::{app_icons::AppIcons, components::window_root},
};

/// The size before the first measurement of the content.
pub const SIZE: Size<Pixels> = size(px(340.), px(520.));

/// The view of the panel.
pub struct Panel {
    focus: FocusHandle,
    awake: Entity<Awake>,
    icons: Entity<AppIcons>,
    /// The end of a session that the user prepares.
    until: Entity<TimeFieldState>,
    /// Whether the panel lists the running apps.
    shows_apps: bool,
    was_awake: bool,
    /// The start of the session that began while the panel was open. The sun
    /// rises once for it.
    pub(super) sunrise: Option<Timestamp>,
    scroll: ScrollHandle,
    /// The space on the display. A higher content scrolls.
    pub max_height: Pixels,
    _subscriptions: [Subscription; 6],
}

/// Opens or closes the panel.
pub fn toggle(position: ItemPosition, cx: &mut App) {
    cx.set_reduce_motion(reduces_motion());
    popover::toggle(position, SIZE, cx, Panel::new);
}

/// Opens the panel.
pub fn open(position: ItemPosition, cx: &mut App) {
    cx.set_reduce_motion(reduces_motion());
    popover::open(position, SIZE, cx, Panel::new);
}

/// Closes the panel, for example before a window opens.
pub fn close(cx: &mut App) {
    popover::close(cx);
}

impl Panel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let awake = Awake::shared(cx);
        awake.update(cx, |awake, cx| awake.set_panel_open(true, cx));
        menu_bar::set_highlighted(true, cx);
        let icons = AppIcons::shared(cx);
        let end = sections::first_end(awake.read(cx).observation().now.time());
        let until = cx.new(|cx| {
            let mut field = TimeFieldState::new(window, cx);
            field.set_time(end, window, cx);
            field
        });
        Self {
            focus,
            shows_apps: false,
            was_awake: awake.read(cx).is_awake(),
            sunrise: None,
            scroll: ScrollHandle::new(),
            max_height: popover::max_height(window, cx),
            _subscriptions: [
                follow_appearance(window, cx),
                // The keys work only while a control or the window has the focus.
                // For example, "Stop" disappears after its click.
                cx.on_focus_lost(window, |this, window, cx| this.focus.focus(window, cx)),
                cx.observe(&awake, |this, _, cx| this.follow_awake(cx)),
                cx.observe(&until, |_, _, cx| cx.notify()),
                cx.observe(&icons, |_, _, cx| cx.notify()),
                cx.on_release(|this, cx| {
                    this.awake
                        .update(cx, |awake, cx| awake.set_panel_open(false, cx));
                    menu_bar::set_highlighted(false, cx);
                }),
            ],
            awake,
            icons,
            until,
        }
    }

    fn follow_awake(&mut self, cx: &mut Context<Self>) {
        let awake = self.awake.read(cx);
        let is_awake = awake.is_awake();
        if is_awake != self.was_awake {
            self.was_awake = is_awake;
            self.sunrise = is_awake.then(|| awake.observation().now.timestamp());
        }
        cx.notify();
    }
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sections = div()
            .id("sections")
            .flex()
            .flex_col()
            .min_h_0()
            .gap_4()
            .p_4()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(self.last_session(cx))
            .child(self.durations(cx))
            .child(self.clock(cx))
            .child(self.work(cx))
            .child(self.switches(cx))
            .children(self.other_programs(cx));
        let sections = div()
            .flex()
            .flex_col()
            .min_h_0()
            .relative()
            .child(sections)
            .vertical_scrollbar(&self.scroll);
        let content = div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .max_h(self.max_height)
            .child(self.hero(cx))
            .child(sections)
            .child(self.footer(cx));
        window_root(cx)
            .track_focus(&self.focus)
            .on_action(|_: &CloseWindow, _, cx| cx.defer(close))
            .bg(glass(cx))
            .flex()
            .flex_col()
            .on_children_prepainted(|children, window, cx| {
                if let Some(content) = children.first() {
                    fit_to_content(content.size.height, window, cx);
                }
            })
            .child(content)
    }
}
