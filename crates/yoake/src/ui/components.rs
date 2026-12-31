//! Stateless building blocks that several windows use.

use std::sync::Arc;

use gpui_kit::{
    AnyElement, AnyView, App, ClickEvent, Div, ElementId, FontWeight, Hsla, MouseButton, Pixels,
    RenderImage, Role, SharedString, Size, Stateful, Svg, Toggled, Window,
    component::{ActiveTheme as _, Theme},
    div, img,
    prelude::*,
    px, relative, svg,
};
use jiff::{ToSpan as _, civil::Time};
use yoake_core::Place;

use crate::{
    actions::{CloseWindow, FocusNextControl, FocusPreviousControl, Minimize, WINDOW_CONTEXT},
    assets::Icon,
    theme::tabular_digits,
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
/// The size of the text in controls.
pub const TEXT_SIZE: Pixels = px(12.5);
/// The size of explanations.
pub const NOTE_SIZE: Pixels = px(11.5);
/// The largest width of a tooltip. A longer text has several lines, because the
/// panel does not show anything outside its window.
const TOOLTIP_WIDTH: Pixels = px(260.);
/// The height of a line in a list.
pub const ROW_HEIGHT: Pixels = px(32.);

/// The opacity of the shadow below tooltips and messages.
const SHADOW_OPACITY: f32 = 0.3;

/// Prevents a button from passing the Space key to the key bindings of the
/// window.
const BUTTON_CONTEXT: &str = "Button";

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Creates the root element of a window, with the commands and the text style
/// that every window has.
///
/// The commands work only if this element or an element inside it has the
/// keyboard focus. Each window adds its own background and its own handler of
/// [`CloseWindow`].
pub fn window_root(theme: &Theme) -> Div {
    div()
        .key_context(WINDOW_CONTEXT)
        .on_action(|_: &Minimize, window, _| window.minimize_window())
        .on_action(|_: &FocusNextControl, window, cx| window.focus_next(cx))
        .on_action(|_: &FocusPreviousControl, window, cx| window.focus_prev(cx))
        .size_full()
        .text_color(theme.foreground)
        .text_size(TEXT_SIZE)
        .line_height(relative(1.4))
}

/// Closes a window that has nothing to save.
pub fn close_window(_: &CloseWindow, window: &mut Window, _: &mut App) {
    window.remove_window();
}

/// Draws an icon in one color.
pub fn icon(icon: Icon, color: Hsla) -> Svg {
    svg()
        .path(icon.path())
        .size(px(16.))
        .flex_none()
        .text_color(color)
}

/// Creates the base of a control that reacts to clicks, Return, and Space.
///
/// Every control has a name for screen readers and a visible focus ring.
pub fn control(
    id: impl Into<ElementId>,
    role: Role,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let focus_ring = theme.ring;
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

/// A button with an icon, a text, or both.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    hint: Option<SharedString>,
    icon: Option<Icon>,
    shows_label: bool,
    toggled: Option<bool>,
    is_primary: bool,
    is_enabled: bool,
    size: Pixels,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            hint: None,
            icon: None,
            shows_label: true,
            toggled: None,
            is_primary: false,
            is_enabled: true,
            size: CONTROL_HEIGHT,
            on_click: None,
        }
    }

    /// Creates a button that shows only an icon. A tooltip shows the label.
    pub fn icon_only(id: impl Into<ElementId>, label: impl Into<SharedString>, icon: Icon) -> Self {
        Self {
            shows_label: false,
            ..Self::new(id, label).icon(icon)
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds a shortcut to the tooltip.
    pub fn hint(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.hint = Some(shortcut.into());
        self
    }

    /// Turns the button into an on/off control.
    pub fn toggled(mut self, toggled: bool) -> Self {
        self.toggled = Some(toggled);
        self
    }

    /// Marks the most important button of a window.
    pub fn primary(mut self) -> Self {
        self.is_primary = true;
        self
    }

    pub fn enabled(mut self, is_enabled: bool) -> Self {
        self.is_enabled = is_enabled;
        self
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let is_inverted = self.is_primary || self.toggled == Some(true);
        let color = if is_inverted {
            theme.primary_foreground
        } else {
            theme.foreground
        };
        let (accent, background, hover) = (theme.primary, theme.secondary, theme.secondary_hover);
        let hint = match (self.shows_label, self.hint) {
            (true, hint) => hint,
            (false, None) => Some(self.label.clone()),
            (false, Some(hint)) => Some(format!("{}  {hint}", self.label).into()),
        };
        control(self.id, Role::Button, self.label.clone(), theme)
            .when_some(self.toggled, |this, toggled| {
                this.aria_toggled(Toggled::from(toggled))
            })
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap_1p5()
            .h(self.size)
            .min_w(self.size)
            .when(self.shows_label, |this| this.px_2p5())
            .rounded(px(6.))
            .text_color(color)
            .when(is_inverted, |this| this.bg(accent))
            .when(!is_inverted && self.shows_label, |this| this.bg(background))
            .when(self.is_enabled, |this| {
                this.hover(move |style| {
                    if is_inverted {
                        style.opacity(0.9)
                    } else {
                        style.bg(hover)
                    }
                })
            })
            .when(!self.is_enabled, |this| this.tab_stop(false).opacity(0.35))
            .when(self.is_enabled, |this| {
                this.active(|style| style.opacity(0.7))
                    .when_some(self.on_click, |this, handler| this.on_click(handler))
            })
            .when_some(self.icon, |this, name| this.child(icon(name, color)))
            .when(self.shows_label, |this| this.child(self.label))
            .when_some(hint, |this, hint| this.tooltip(tooltip(hint)))
    }
}

/// Creates a row of options. Exactly one option is selected.
pub fn radio_group<T: Copy + PartialEq + 'static>(
    label: &'static str,
    options: &[T],
    selected: T,
    option_label: fn(T) -> &'static str,
    theme: &Theme,
    on_select: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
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
            control(label, Role::RadioButton, label, theme)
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
    theme: &Theme,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    switch_control(label, label, is_on, theme, on_change)
        // The text is in line with a text without a focus ring.
        .mx(px(-1.))
        .justify_between()
        .child(label)
        .child(track(is_on, theme))
}

/// Creates a control that acts as a switch. The caller adds the text and the
/// [`track`].
pub fn switch_control(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_on: bool,
    theme: &Theme,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    control(id, Role::Switch, label, theme)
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
pub fn track(is_on: bool, theme: &Theme) -> Div {
    const TRACK: Size<Pixels> = gpui_kit::size(px(30.), px(18.));
    const KNOB: Pixels = px(14.);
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
    theme: &Theme,
    on_change: impl Fn(Time, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    const STEP: i64 = 15;
    const LONG_STEP: i64 = 60;
    let step = |is_long: bool| if is_long { LONG_STEP } else { STEP };
    let button = |name: &str, symbol, direction: i64| {
        let on_change = on_change.clone();
        Button::icon_only(
            SharedString::from(name.to_owned()),
            format!("{label}: {name}"),
            symbol,
        )
        .hint("15 min, or 1 h with ⇧")
        .on_click(move |event, window, cx| {
            let minutes = direction * step(event.modifiers().shift);
            on_change(time.wrapping_add(minutes.minutes()), window, cx);
        })
    };
    let (earlier, later) = (
        button("earlier", Icon::Minus, -1),
        button("later", Icon::Plus, 1),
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
        .bg(theme.secondary)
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
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(title)
}

/// Creates a line that reacts to clicks, for example in a list.
pub fn row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let hover = theme.accent;
    control(id, Role::Button, label, theme)
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .w_full()
        .h(ROW_HEIGHT)
        .px_2()
        .rounded(px(6.))
        .hover(move |style| style.bg(hover))
        .active(|style| style.opacity(0.7))
}

/// Creates the surface of a group on a window.
pub fn surface(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(10.))
        .bg(theme.group_box)
        .border_1()
        .border_color(theme.border)
}

/// Creates a text with less importance.
pub fn note(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_size(NOTE_SIZE)
        .text_color(theme.muted_foreground)
        .child(text.into())
}

/// Draws the icon of an app, or a symbol if the app has none.
pub fn app_icon(image: Option<Arc<RenderImage>>, fallback: Icon, theme: &Theme) -> AnyElement {
    match image {
        Some(image) => img(image).size(px(20.)).flex_none().into_any_element(),
        None => div()
            .size(px(20.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .child(icon(fallback, theme.muted_foreground))
            .into_any_element(),
    }
}

/// Returns the content for the `tooltip` method of an element, which shows
/// `text` next to the pointer.
pub fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tooltip(text.clone())).into()
}

/// A short explanation next to the pointer.
struct Tooltip(SharedString);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        floating(cx.theme())
            .px_2()
            .py_1()
            .max_w(TOOLTIP_WIDTH)
            .text_size(NOTE_SIZE)
            .child(self.0.clone())
    }
}

/// Adds a heading before the first app without an icon in the Dock. The apps in the
/// Dock must be the first. `inset` is the space on the left of the heading.
pub fn group_apps(
    rows: impl IntoIterator<Item = (Place, AnyElement)>,
    inset: Pixels,
    theme: &Theme,
) -> Vec<AnyElement> {
    let mut has_heading = false;
    let mut elements = Vec::new();
    for (place, row) in rows {
        if place == Place::MenuBar && !has_heading {
            has_heading = true;
            let heading = note("Not in the Dock", theme).flex_none().pl(inset).py_1();
            elements.push(heading.into_any_element());
        }
        elements.push(row);
    }
    elements
}

/// Creates a surface that appears above other content.
pub fn floating(theme: &Theme) -> Div {
    div()
        .bg(theme.popover)
        .border_1()
        .border_color(theme.border)
        .rounded(px(7.))
        .shadow(vec![gpui_kit::BoxShadow {
            color: gpui_kit::black().opacity(SHADOW_OPACITY),
            offset: gpui_kit::point(px(0.), px(4.)),
            blur_radius: px(14.),
            spread_radius: px(0.),
            inset: false,
        }])
        .text_color(theme.foreground)
}
