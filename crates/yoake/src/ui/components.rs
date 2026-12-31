//! Stateless building blocks that several windows use.

use std::sync::Arc;

use gpui_kit::{
    AnyElement, AnyView, App, Div, ElementId, FontWeight, Hsla, MouseButton, Pixels, RenderImage,
    Role, SharedString, Size, Stateful, Toggled, Window,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        tooltip::Tooltip,
    },
    div, img,
    prelude::*,
    px, relative,
};
use jiff::{ToSpan as _, civil::Time};
use yoake_core::Place;

use crate::{
    actions::{CloseWindow, FocusNextControl, FocusPreviousControl, Minimize, WINDOW_CONTEXT},
    assets::IconName,
    theme::{BODY, CAPTION, tabular_digits},
};

/// The version of the app. `script/bundle` passes the version of a published
/// build to the compiler.
pub const VERSION: &str = match option_env!("YOAKE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// Identifies the build. `script/bundle` passes the value to the compiler.
pub const BUILD: Option<&str> = option_env!("YOAKE_BUILD");

/// The height of buttons.
pub const CONTROL_HEIGHT: Pixels = px(26.);
/// The largest width of a tooltip. A longer text has several lines, because the
/// panel does not show anything outside its window.
const TOOLTIP_WIDTH: Pixels = px(260.);
/// The height of a line in a list.
pub const ROW_HEIGHT: Pixels = px(32.);

/// Prevents a button from passing the Space key to the key bindings of the
/// window.
const BUTTON_CONTEXT: &str = "Button";

/// Creates the root element of a window, with the commands and the text style
/// that every window has.
///
/// The commands work only if this element or an element inside it has the
/// keyboard focus. Each window adds its own background and its own handler of
/// [`CloseWindow`].
pub fn window_root(cx: &App) -> Div {
    div()
        .key_context(WINDOW_CONTEXT)
        .on_action(|_: &Minimize, window, _| window.minimize_window())
        .on_action(|_: &FocusNextControl, window, cx| window.focus_next(cx))
        .on_action(|_: &FocusPreviousControl, window, cx| window.focus_prev(cx))
        .size_full()
        .text_color(cx.theme().foreground)
        .text_size(BODY)
        .line_height(relative(1.4))
}

/// Closes a window that has nothing to save.
pub fn close_window(_: &CloseWindow, window: &mut Window, _: &mut App) {
    window.remove_window();
}

/// Draws an icon in one color.
pub fn icon(name: IconName, color: Hsla) -> Icon {
    Icon::new(name).size_4().flex_none().text_color(color)
}

/// Creates the text of a control. The buttons of the library have larger text.
pub fn control_text(text: impl Into<SharedString>) -> Div {
    div().text_size(BODY).child(text.into())
}

/// Creates a button with a text, for example at the end of a line.
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    Button::new(id)
        .small()
        .accessibility_label(label.clone())
        .child(control_text(label))
}

/// Creates a button that shows only an icon. VoiceOver reads the label.
pub fn icon_button(
    id: impl Into<ElementId>,
    name: IconName,
    label: impl Into<SharedString>,
) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .icon(Icon::new(name))
        .accessibility_label(label)
}

/// Creates a line that reacts to clicks, for example in a list. The caller adds
/// the content, which contains [`row_text`].
pub fn row(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id)
        .ghost()
        .accessibility_label(label)
        .w_full()
        .h(ROW_HEIGHT)
        .px_2()
}

/// Creates the main text of a [`row`]. The text fills the space between the
/// other elements.
pub fn row_text(text: impl Into<SharedString>) -> Div {
    control_text(text).flex_1().min_w_0().truncate()
}

/// Creates the base of a control that reacts to clicks, Return, and Space.
///
/// Every control has a name for screen readers and a visible focus ring.
pub fn control(
    id: impl Into<ElementId>,
    role: Role,
    label: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let focus_ring = cx.theme().ring;
    let label = label.into();
    div()
        .id(id)
        // The tests find a control by its name.
        .debug_selector(|| label.to_string())
        .role(role)
        .aria_label(label)
        .key_context(BUTTON_CONTEXT)
        .tab_index(0)
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .focus_visible(move |style| style.border_color(focus_ring))
        // In the title bar, the event would also move the window.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Creates a row of options. Exactly one option is selected.
pub fn radio_group<T: Copy + PartialEq + 'static>(
    label: &'static str,
    options: &[T],
    selected: T,
    option_label: fn(T) -> &'static str,
    cx: &App,
    on_select: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let theme = cx.theme();
    let (selection, hover) = (theme.background, theme.accent);
    div()
        .id(label)
        .role(Role::RadioGroup)
        .aria_label(label)
        .flex()
        .flex_none()
        .p(px(2.))
        .rounded(px(7.))
        .bg(theme.secondary)
        .children(options.iter().map(|&option| {
            let is_selected = option == selected;
            let label = option_label(option);
            let on_select = on_select.clone();
            control(label, Role::RadioButton, label, cx)
                .aria_toggled(Toggled::from(is_selected))
                .flex()
                .items_center()
                .h(CONTROL_HEIGHT - px(4.))
                .px_2()
                .rounded(px(5.))
                .text_color(if is_selected {
                    theme.foreground
                } else {
                    theme.muted_foreground
                })
                .map(|this| {
                    if is_selected {
                        this.bg(selection)
                    } else {
                        this.hover(move |style| style.bg(hover))
                    }
                })
                .on_click(move |_, window, cx| on_select(option, window, cx))
                .child(label)
        }))
}

/// Creates a switch with a text on its left side. A click on the text also
/// changes the switch.
pub fn switch(
    label: &'static str,
    is_on: bool,
    cx: &App,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    switch_control(label, label, is_on, cx, on_change)
        // The text is in line with a text without a focus ring.
        .mx(px(-1.))
        .justify_between()
        .child(label)
        .child(track(is_on, cx))
}

/// Creates a control that acts as a switch. The caller adds the text and the
/// [`track`].
pub fn switch_control(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_on: bool,
    cx: &App,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    control(id, Role::Switch, label, cx)
        .aria_toggled(Toggled::from(is_on))
        .flex()
        .items_center()
        .gap_2()
        .min_h(CONTROL_HEIGHT)
        .rounded(px(6.))
        .active(|style| style.opacity(0.7))
        .on_click(move |_, window, cx| on_change(!is_on, window, cx))
}

/// Draws the state of a switch.
pub fn track(is_on: bool, cx: &App) -> Div {
    const TRACK: Size<Pixels> = gpui_kit::size(px(30.), px(18.));
    const KNOB: Pixels = px(14.);
    let theme = cx.theme();
    let (track, knob) = if is_on {
        (theme.primary, theme.primary_foreground)
    } else {
        (theme.secondary_hover, theme.muted_foreground)
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .when(is_on, |this| this.justify_end())
        .w(TRACK.width)
        .h(TRACK.height)
        .p(px(2.))
        .rounded_full()
        .bg(track)
        .child(div().size(KNOB).rounded_full().bg(knob))
}

/// Creates a control that changes a time in steps of 15 minutes. The up and down
/// keys also change the time. The Shift key makes the steps one hour long.
pub fn time_stepper(
    label: &'static str,
    time: Time,
    cx: &App,
    on_change: impl Fn(Time, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    const STEP: i64 = 15;
    const LONG_STEP: i64 = 60;
    let step = |is_long: bool| if is_long { LONG_STEP } else { STEP };
    let button = |name: &str, symbol, direction: i64| {
        let on_change = on_change.clone();
        icon_button(
            SharedString::from(format!("{label}: {name}")),
            symbol,
            format!("{label}: {name}"),
        )
        .tooltip("15 min, or 1 h with ⇧")
        .on_click(move |event, window, cx| {
            let minutes = direction * step(event.modifiers().shift);
            on_change(time.wrapping_add(minutes.minutes()), window, cx);
        })
    };
    let (earlier, later) = (
        button("earlier", IconName::Minus, -1),
        button("later", IconName::Plus, 1),
    );
    let text = format!("{:02}:{:02}", time.hour(), time.minute());
    div()
        .id(label)
        .role(Role::SpinButton)
        .aria_label(label)
        .aria_value(text.clone())
        .flex()
        .flex_none()
        .items_center()
        .rounded(px(6.))
        .bg(cx.theme().secondary)
        .on_key_down(move |event, window, cx| {
            let direction = match event.keystroke.key.as_str() {
                "up" => 1,
                "down" => -1,
                _ => return,
            };
            cx.stop_propagation();
            let minutes = direction * step(event.keystroke.modifiers.shift);
            on_change(time.wrapping_add(minutes.minutes()), window, cx);
        })
        .child(earlier)
        .child(
            div()
                .w(px(44.))
                .text_center()
                .font_features(tabular_digits())
                .child(text),
        )
        .child(later)
}

/// Creates the title of a group of controls.
pub fn section_title(title: impl Into<SharedString>) -> Stateful<Div> {
    let title = title.into();
    div()
        .id(title.clone())
        .role(Role::Heading)
        .aria_label(title.clone())
        .text_size(BODY)
        .font_weight(FontWeight::SEMIBOLD)
        .child(title)
}

/// Creates the surface of a group on a window.
pub fn surface(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(cx.theme().radius_lg)
        .bg(cx.theme().group_box)
        .border_1()
        .border_color(cx.theme().border)
}

/// Creates a text with less importance.
pub fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(CAPTION)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Draws the icon of an app, or a symbol if the app has none.
pub fn app_icon(image: Option<Arc<RenderImage>>, fallback: IconName, cx: &App) -> AnyElement {
    match image {
        Some(image) => img(image).size(px(20.)).flex_none().into_any_element(),
        None => div()
            .size(px(20.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .child(icon(fallback, cx.theme().muted_foreground))
            .into_any_element(),
    }
}

/// Returns the content for the `tooltip` method of an element. A long text has
/// several lines, which the tooltip of a button does not support.
pub fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |window, cx| {
        Tooltip::new(text.clone())
            .max_w(TOOLTIP_WIDTH)
            .build(window, cx)
    }
}

/// Adds a heading before the first app without an icon in the Dock. The apps in the
/// Dock must be the first. `inset` is the space on the left of the heading.
pub fn group_apps(
    rows: impl IntoIterator<Item = (Place, AnyElement)>,
    inset: Pixels,
    cx: &App,
) -> Vec<AnyElement> {
    let mut has_heading = false;
    let mut elements = Vec::new();
    for (place, row) in rows {
        if place == Place::MenuBar && !has_heading {
            has_heading = true;
            let heading = note("Not in the Dock", cx).flex_none().pl(inset).py_1();
            elements.push(heading.into_any_element());
        }
        elements.push(row);
    }
    elements
}
