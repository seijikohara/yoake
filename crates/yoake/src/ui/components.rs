//! Stateless building blocks that several windows use.

use std::{panic::Location, rc::Rc, sync::Arc};

use gpui_kit::{
    AnyElement, AnyView, App, Div, ElementId, Entity, FontWeight, Hsla, Interactivity, Pixels,
    RenderImage, Role, SharedString, Stateful, Text, Window,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle},
        radio::{Radio, RadioGroup},
        switch::Switch,
        time_field::{TimeField, TimeFieldState},
        tooltip::Tooltip,
    },
    div, img,
    prelude::*,
    px, relative, text,
};
use jiff::ToSpan as _;
use yoake_core::Place;

use crate::{
    actions::{CloseWindow, Minimize, WINDOW_CONTEXT},
    assets::IconName,
    theme::{BODY, CAPTION, TITLE},
};

/// The version of the app. `script/bundle` passes the version of a published
/// build to the compiler.
pub const VERSION: &str = match option_env!("YOAKE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// Identifies the build. `script/bundle` passes the value to the compiler.
pub const BUILD: Option<&str> = option_env!("YOAKE_BUILD");

/// The height of a line with a switch.
const SWITCH_LINE_HEIGHT: Pixels = px(26.);
/// The largest width of a tooltip. A longer text has several lines, because the
/// panel does not show anything outside its window.
const TOOLTIP_WIDTH: Pixels = px(260.);
/// The height of a line in a list.
pub const ROW_HEIGHT: Pixels = px(32.);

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

/// Gives a button a description for VoiceOver.
pub trait Described {
    /// Sets the text that VoiceOver reads after the name.
    fn accessibility_description(self, description: impl Into<SharedString>) -> Self;
}

impl Described for Button {
    fn accessibility_description(mut self, description: impl Into<SharedString>) -> Self {
        // The button of the library has no such method. Its tooltip also sets the
        // description, but the tooltip is visible.
        struct Node<'a>(&'a mut Button);

        impl InteractiveElement for Node<'_> {
            fn interactivity(&mut self) -> &mut Interactivity {
                self.0.interactivity()
            }
        }

        impl StatefulInteractiveElement for Node<'_> {}

        Node(&mut self).aria_description(description);
        self
    }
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

/// Gives a control a name for VoiceOver. Some controls of the library have no
/// name of their own.
fn named(label: &'static str, control: impl IntoElement) -> Stateful<Div> {
    div()
        // A title beside the control can have the same text as its ID.
        .id((ElementId::from(label), "control"))
        .role(Role::Group)
        .aria_label(label)
        .child(control)
}

/// Creates a group of options. Exactly one option is selected. `columns` is the
/// number of options in a line.
pub fn choice<T: Copy + PartialEq + 'static>(
    label: &'static str,
    options: &'static [(T, &'static str)],
    selected: T,
    columns: u16,
    on_select: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let index = options.iter().position(|(value, _)| *value == selected);
    let radios = options
        .iter()
        .map(|&(_, text)| Radio::new(text).small().label(text).text_size(BODY));
    let group = RadioGroup::horizontal((ElementId::from(label), "options"))
        .grid()
        .grid_cols(columns)
        .gap_x_4()
        .gap_y_2()
        .selected_index(index)
        .children(radios)
        .on_change(move |&index, window, cx| on_select(options[index].0, window, cx));
    named(label, group).flex_none()
}

/// Creates a line and its switch. A click anywhere on the line changes the switch.
/// The caller adds a text and the switch to the line.
pub fn switch_line(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_on: bool,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> (Stateful<Div>, Switch) {
    let id = id.into();
    let on_change = Rc::new(on_change);
    let line = div()
        .id((id.clone(), "line"))
        .flex()
        .items_center()
        .gap_3()
        .on_click({
            let on_change = on_change.clone();
            move |_, window, cx| on_change(!is_on, window, cx)
        });
    let switch = Switch::new(id)
        .small()
        .flex_none()
        .checked(is_on)
        .accessibility_label(label)
        .on_change(move |&is_on, window, cx| {
            // The line must not change the switch back.
            cx.stop_propagation();
            on_change(is_on, window, cx);
        });
    (line, switch)
}

/// Creates a line with a text on the left and a switch on the right.
///
/// VoiceOver reads the text as the name of the switch, so the text has no node of
/// its own.
pub fn switch(
    label: &'static str,
    is_on: bool,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (line, switch) = switch_line(label, label, is_on, on_change);
    line.min_h(SWITCH_LINE_HEIGHT)
        .child(div().flex_1().child(label))
        .child(switch)
}

/// Creates a field for a time, between two buttons that move the time by 15
/// minutes. With the Shift key, the buttons move the time by one hour.
///
/// The arrow keys change only the hour or the minute, and the field has no
/// buttons. The app therefore adds the buttons for the pointer.
pub fn time_field(label: &'static str, state: &Entity<TimeFieldState>) -> Stateful<Div> {
    const STEP: i64 = 15;
    const LONG_STEP: i64 = 60;
    let button = |name: &str, symbol, direction: i64| {
        let state = state.clone();
        let name = SharedString::from(format!("{label}: {name}"));
        icon_button(name.clone(), symbol, name)
            .tooltip("15 min, or 1 h with ⇧")
            // The keyboard changes the time in the field.
            .tab_stop(false)
            .on_click(move |event, window, cx| {
                let is_long = event.modifiers().shift;
                let step = direction * if is_long { LONG_STEP } else { STEP };
                state.update(cx, |state, cx| {
                    let time = state.time().wrapping_add(step.minutes());
                    state.set_time(time, window, cx);
                });
            })
    };
    let field = div()
        .flex()
        .items_center()
        .gap_0p5()
        .child(button("earlier", IconName::Minus, -1))
        .child(TimeField::new(state).small().text_size(BODY))
        .child(button("later", IconName::Plus, 1));
    named(label, field).flex_none()
}

/// Creates the title of a group of controls.
///
/// The titles of the library are part of a larger component, and VoiceOver does
/// not announce them as headings.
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
///
/// The group box of the library puts a space around and between its elements.
/// The lines of the app reach both edges, and a border separates them.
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
///
/// The place of the call identifies the text for VoiceOver. A call that runs
/// several times needs a parent with a different ID each time.
#[track_caller]
pub fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    let id = ElementId::CodeLocation(*Location::caller());
    note_style(cx).child(Text::new(id, text.into()))
}

/// Creates a [`note`] inside a button.
///
/// VoiceOver reads only the name and the description of a button. The caller adds
/// the text to one of them.
pub fn button_note(text: impl Into<SharedString>, cx: &App) -> Div {
    note_style(cx).child(text.into())
}

fn note_style(cx: &App) -> Div {
    div()
        .text_size(CAPTION)
        .text_color(cx.theme().muted_foreground)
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

/// Shows an explanation on a page without content.
pub fn empty_page(
    name: IconName,
    title: &'static str,
    explanation: &'static str,
    cx: &App,
) -> Empty {
    let media = EmptyMedia::new().child(
        Icon::new(name)
            .size_8()
            .text_color(cx.theme().muted_foreground),
    );
    let title = EmptyTitle::new()
        .text_size(TITLE)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text!(title));
    let explanation = EmptyDescription::new()
        .text_size(BODY)
        .child(text!(explanation));
    Empty::new().header(
        EmptyHeader::new()
            .media(media)
            .title(title)
            .description(explanation),
    )
}
