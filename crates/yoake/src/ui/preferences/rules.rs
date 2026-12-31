//! The list of the rules and the editor of one rule.

use gpui_kit::{
    App, Context, Div, Entity, Focusable as _, Role, SharedString, Stateful, Subscription, Toggled,
    Window,
    component::{ActiveTheme as _, Disableable as _, Icon, button::ButtonVariants as _},
    div,
    prelude::*,
    px,
};
use jiff::civil::Time;
use yoake_core::{Condition, Days, Place, Rule, RunningApp, Schedule, Screen};

use super::Preferences;
use crate::{
    assets::IconName,
    settings::{Settings, change},
    system::IconSource,
    ui::{
        components::{
            CONTROL_HEIGHT, ROW_HEIGHT, app_icon, button, control, group_apps, icon, icon_button,
            note, radio_group, row, row_text, section_title, surface, switch, switch_control,
            time_stepper, track,
        },
        text_input::{TextChanged, TextInput},
    },
};

const DAY_LABELS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
/// The loads that the user can select, in percent.
const LOADS: [(u8, &str); 4] = [(10, "10%"), (25, "25%"), (50, "50%"), (75, "75%")];
const DEFAULT_LOAD: u8 = 50;
/// The number of apps that the editor shows without scrolling.
const VISIBLE_APPS: f32 = 3.5;

/// The type of a condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    App,
    Command,
    Schedule,
    ExternalDisplay,
    PowerAdapter,
    Busy,
}

impl Kind {
    const ALL: [Self; 6] = [
        Self::App,
        Self::Command,
        Self::Schedule,
        Self::ExternalDisplay,
        Self::PowerAdapter,
        Self::Busy,
    ];

    const fn of(condition: &Condition) -> Self {
        match condition {
            Condition::AppRuns(_) => Self::App,
            Condition::CommandRuns(_) => Self::Command,
            Condition::Schedule(_) => Self::Schedule,
            Condition::ExternalDisplay => Self::ExternalDisplay,
            Condition::PowerAdapter => Self::PowerAdapter,
            Condition::Busy { .. } => Self::Busy,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::App => "An app runs",
            Self::Command => "A command runs",
            Self::Schedule => "Days and times",
            Self::ExternalDisplay => "External display",
            Self::PowerAdapter => "Power adapter",
            Self::Busy => "Busy processors",
        }
    }

    const fn icon(self) -> IconName {
        match self {
            Self::App => IconName::AppWindow,
            Self::Command => IconName::Terminal,
            Self::Schedule => IconName::Clock,
            Self::ExternalDisplay => IconName::Monitor,
            Self::PowerAdapter => IconName::Zap,
            Self::Busy => IconName::Gauge,
        }
    }
}

/// A rule that the user edits.
pub(super) struct Draft {
    /// The rule that the draft replaces. A new rule has none.
    id: Option<u32>,
    kind: Kind,
    app: Option<yoake_core::App>,
    command: Entity<TextInput>,
    schedule: Schedule,
    load: u8,
    screen: Screen,
    _changes: Subscription,
}

impl Draft {
    /// Creates a draft with the values of a rule, or with the default values.
    fn new(rule: Option<&Rule>, window: &mut Window, cx: &mut Context<Preferences>) -> Self {
        let command = cx.new(|cx| TextInput::new("Name of the command", "For example ffmpeg", cx));
        let changes = cx.subscribe(&command, |_, _, _: &TextChanged, cx| cx.notify());
        let mut draft = Self {
            id: rule.map(|rule| rule.id),
            kind: rule.map_or(Kind::App, |rule| Kind::of(&rule.condition)),
            app: None,
            command,
            schedule: Schedule {
                days: Days::WORKDAYS,
                from: Time::constant(9, 0, 0, 0),
                to: Time::constant(18, 0, 0, 0),
            },
            load: DEFAULT_LOAD,
            screen: rule.map_or_else(Screen::default, |rule| rule.screen),
            _changes: changes,
        };
        match rule.map(|rule| &rule.condition) {
            Some(Condition::AppRuns(app)) => draft.app = Some(app.clone()),
            Some(Condition::CommandRuns(name)) => draft
                .command
                .update(cx, |input, cx| input.set_text(name, window, cx)),
            Some(Condition::Schedule(schedule)) => draft.schedule = *schedule,
            Some(Condition::Busy { percent }) => draft.load = *percent,
            Some(Condition::ExternalDisplay | Condition::PowerAdapter) | None => {}
        }
        draft
    }

    /// Returns the condition, or what the user must still enter.
    fn condition(&self, cx: &App) -> Result<Condition, &'static str> {
        match self.kind {
            Kind::App => self
                .app
                .clone()
                .map(Condition::AppRuns)
                .ok_or("Select an app"),
            Kind::Command => match self.command.read(cx).text().trim() {
                "" => Err("Enter the name of a command"),
                name => Ok(Condition::CommandRuns(name.to_owned())),
            },
            Kind::Schedule if self.schedule.days.is_empty() => Err("Select at least one day"),
            Kind::Schedule => Ok(Condition::Schedule(self.schedule)),
            Kind::ExternalDisplay => Ok(Condition::ExternalDisplay),
            Kind::PowerAdapter => Ok(Condition::PowerAdapter),
            Kind::Busy => Ok(Condition::Busy { percent: self.load }),
        }
    }
}

impl Preferences {
    pub(super) fn rules(&self, cx: &mut Context<Self>) -> Div {
        let rules = cx.global::<Settings>().rules.clone();
        let is_adding = self.draft.as_ref().is_some_and(|draft| draft.id.is_none());
        let add = button("add-rule", "Add rule")
            .outline()
            .icon(Icon::new(IconName::Plus))
            .disabled(self.draft.is_some())
            .on_click(cx.listener(|this, _, window, cx| this.edit(None, window, cx)));
        let page = div().flex().flex_col().gap_3().px_6().py_4();
        if rules.is_empty() && !is_adding {
            return page
                .items_start()
                .px_8()
                .child(div().child("No rules yet").child(note(
                    "A rule keeps this Mac awake without a click, for example while an app \
                         or a command runs.",
                    cx,
                )))
                .child(add);
        }
        let last = rules.len().saturating_sub(1);
        let lines: Vec<_> = rules
            .iter()
            .enumerate()
            .map(|(index, rule)| {
                let is_edited = self
                    .draft
                    .as_ref()
                    .is_some_and(|draft| draft.id == Some(rule.id));
                let line = if is_edited {
                    self.editor(cx)
                } else {
                    self.rule(rule, cx)
                };
                line.when(index < last, |this| {
                    this.border_b_1().border_color(cx.theme().border)
                })
            })
            .collect();
        let new_rule = is_adding.then(|| surface(cx).child(self.editor(cx)));
        page.child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .pl_3()
                .child(
                    note(
                        "This Mac stays awake while the condition of a rule is true.",
                        cx,
                    )
                    .flex_1(),
                )
                .child(add),
        )
        .children(new_rule)
        .when(!lines.is_empty(), |this| {
            this.child(surface(cx).children(lines))
        })
    }

    /// Shows a rule as a sentence.
    fn rule(&self, rule: &Rule, cx: &Context<Self>) -> Div {
        let id = rule.id;
        let description = rule.condition.description();
        let awake = self.awake.read(cx);
        let is_met = awake.state().active_rules.contains(&id);
        // The battery guard or macOS can prevent the effect of the rule.
        let is_active = is_met && awake.is_awake() && awake.objection().is_none();
        let state = match (is_active, rule.screen) {
            _ if is_met && !is_active => {
                Some("The condition is true, but the rule has no effect now")
            }
            (true, Screen::StaysOn) => Some("Active now, and the displays stay on"),
            (true, Screen::MayTurnOff) => Some("Active now"),
            (false, Screen::StaysOn) => Some("The displays stay on"),
            (false, Screen::MayTurnOff) => None,
        };
        let state_color = if is_active {
            cx.theme().primary
        } else {
            cx.theme().muted_foreground
        };
        let is_editing = self.draft.is_some();
        let color = if rule.is_enabled {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let toggle = switch_control(
            ("rule", id),
            description.clone(),
            rule.is_enabled,
            cx,
            move |is_on, _, cx| {
                change(cx, |settings| {
                    if let Some(rule) = settings.rules.iter_mut().find(|rule| rule.id == id) {
                        rule.is_enabled = is_on;
                    }
                });
            },
        )
        .flex_1()
        .min_w_0()
        .gap_3()
        .child(track(rule.is_enabled, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(color)
                .child(description.clone())
                .children(state.map(|state| note(state, cx).text_color(state_color))),
        );
        div()
            .flex()
            .items_center()
            .gap_1()
            .pl_3()
            .pr_2()
            .py_2()
            .child(toggle)
            .child(
                icon_button(
                    ("edit", id),
                    IconName::Pencil,
                    format!("Edit: {description}"),
                )
                .tooltip("Edit rule")
                .disabled(is_editing)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.edit(Some(id), window, cx);
                })),
            )
            .child(
                icon_button(
                    ("delete", id),
                    IconName::Trash,
                    format!("Delete: {description}"),
                )
                .tooltip("Delete rule")
                .disabled(is_editing)
                .on_click(move |_, _, cx| {
                    change(cx, |settings| settings.rules.retain(|rule| rule.id != id));
                }),
            )
    }

    /// Opens the editor for a rule, or for a new one.
    fn edit(&mut self, id: Option<u32>, window: &mut Window, cx: &mut Context<Self>) {
        let rules = &cx.global::<Settings>().rules;
        let rule = rules.iter().find(|rule| Some(rule.id) == id).cloned();
        self.draft = Some(Draft::new(rule.as_ref(), window, cx));
        cx.notify();
    }

    pub(super) fn cancel_draft(&mut self, cx: &mut Context<Self>) {
        self.draft = None;
        cx.notify();
    }

    fn save_draft(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = &self.draft else {
            return;
        };
        let Ok(condition) = draft.condition(cx) else {
            return;
        };
        let (id, screen) = (draft.id, draft.screen);
        change(cx, |settings| {
            let existing = settings.rules.iter_mut().find(|rule| Some(rule.id) == id);
            match existing {
                Some(rule) => {
                    rule.condition = condition;
                    rule.screen = screen;
                }
                None => settings.add_rule(Rule {
                    id: 0,
                    condition,
                    screen,
                    is_enabled: true,
                }),
            }
        });
        self.cancel_draft(cx);
    }

    fn set_kind(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        draft.kind = kind;
        if kind == Kind::Command {
            draft.command.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    /// Returns a handler that changes the draft.
    fn change_draft<T: 'static>(
        cx: &Context<Self>,
        change: impl Fn(&mut Draft, T) + Clone + 'static,
    ) -> impl Fn(T, &mut Window, &mut App) + Clone + 'static {
        let preferences = cx.weak_entity();
        move |value, _, cx| {
            // The window exists while the user clicks on it.
            let _ = preferences.update(cx, |this, cx| {
                if let Some(draft) = &mut this.draft {
                    change(draft, value);
                    cx.notify();
                }
            });
        }
    }

    fn editor(&self, cx: &mut Context<Self>) -> Div {
        let Some(draft) = &self.draft else {
            return div();
        };
        let selected = draft.kind;
        let kinds = Kind::ALL.map(|kind| {
            let is_selected = kind == selected;
            let hover = cx.theme().accent;
            let color = if is_selected {
                cx.theme().foreground
            } else {
                cx.theme().muted_foreground
            };
            control(kind.label(), Role::RadioButton, kind.label(), cx)
                .aria_toggled(Toggled::from(is_selected))
                .flex()
                .items_center()
                .gap_2()
                .h(ROW_HEIGHT)
                .px_2()
                .rounded(px(6.))
                .text_color(color)
                .when(is_selected, |this| this.bg(cx.theme().secondary_hover))
                .when(!is_selected, |this| {
                    this.hover(move |style| style.bg(hover))
                })
                .active(|style| style.opacity(0.7))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_kind(kind, window, cx);
                }))
                .child(icon(kind.icon(), color))
                .child(kind.label())
        });
        let details = match draft.kind {
            Kind::App => Some(self.app_details(draft, cx).into_any_element()),
            Kind::Command => Some(draft.command.clone().into_any_element()),
            Kind::Schedule => Some(Self::schedule_details(draft, cx).into_any_element()),
            Kind::Busy => Some(Self::load_details(draft, cx).into_any_element()),
            Kind::ExternalDisplay | Kind::PowerAdapter => None,
        };
        let condition = draft.condition(cx);
        let is_complete = condition.is_ok();
        let sentence = match condition {
            Ok(condition) => condition.description(),
            Err(hint) => hint.to_owned(),
        };
        let set_screen = Self::change_draft(cx, |draft, is_on| {
            draft.screen = if is_on {
                Screen::StaysOn
            } else {
                Screen::MayTurnOff
            };
        });
        let (title, save) = match draft.id {
            Some(_) => ("Edit rule", "Save"),
            None => ("New rule", "Save rule"),
        };
        let command = draft.command.focus_handle(cx);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .on_key_down(
                cx.listener(move |this, event: &gpui_kit::KeyDownEvent, window, cx| {
                    // Return on a button clicks the button.
                    if event.keystroke.key == "enter" && command.is_focused(window) {
                        // The field would add a line break to the name.
                        cx.stop_propagation();
                        this.save_draft(cx);
                    }
                }),
            )
            .child(section_title(title))
            .child(
                div()
                    .id("kinds")
                    .role(Role::RadioGroup)
                    .aria_label("Condition")
                    .grid()
                    .grid_cols(3)
                    .gap_1()
                    .children(kinds),
            )
            .children(details)
            .child(switch(
                "Keep the displays on",
                draft.screen == Screen::StaysOn,
                cx,
                set_screen,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(note(sentence, cx).flex_1().min_w_0())
                    .child(
                        button("cancel-rule", "Cancel")
                            .outline()
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_draft(cx))),
                    )
                    .child(
                        button("save-rule", save)
                            .primary()
                            .disabled(!is_complete)
                            .on_click(cx.listener(|this, _, _, cx| this.save_draft(cx))),
                    ),
            )
    }

    /// Lists the running apps, and the app of the rule although it does not run.
    fn app_details(&self, draft: &Draft, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut apps = self.awake.read(cx).visible_apps();
        if let Some(app) = &draft.app
            && !apps
                .iter()
                .any(|running| running.app.identifier == app.identifier)
        {
            let app = app.clone();
            let place = Place::Dock;
            apps.insert(0, RunningApp { app, place });
        }
        let selected = draft.app.as_ref().map(|app| app.identifier.clone());
        let set_app = Self::change_draft(cx, |draft, app| draft.app = Some(app));
        let rows: Vec<_> = apps
            .into_iter()
            .map(|RunningApp { app, place }| {
                let is_selected = selected.as_ref() == Some(&app.identifier);
                let source = IconSource::App(app.identifier.clone());
                let image = self.icons.update(cx, |icons, cx| icons.icon(source, cx));
                let set_app = set_app.clone();
                let name = app.name.clone();
                let row = row(SharedString::from(app.identifier.clone()), name.clone())
                    .toggled(is_selected)
                    .on_click(move |_, window, cx| set_app(app.clone(), window, cx))
                    .child(app_icon(image, IconName::AppWindow, cx))
                    .child(row_text(name))
                    .when(is_selected, |this| {
                        this.child(icon(IconName::Check, cx.theme().primary))
                    });
                (place, row.into_any_element())
            })
            .collect();
        let is_empty = rows.is_empty();
        div()
            .id("apps")
            .role(Role::Group)
            .aria_label("Apps")
            .flex()
            .flex_col()
            .max_h(ROW_HEIGHT * VISIBLE_APPS)
            .overflow_y_scroll()
            .children(group_apps(rows, px(8.), cx))
            .when(is_empty, |this| {
                this.child(note("Open the app, and it appears here.", cx).px_2())
            })
    }

    fn schedule_details(draft: &Draft, cx: &Context<Self>) -> Div {
        let days = draft.schedule.days;
        let toggle = Self::change_draft(cx, |draft, index| {
            draft.schedule.days = draft.schedule.days.toggled(index);
        });
        let buttons = (0..).zip(DAY_LABELS).map(|(index, label)| {
            let is_selected = days.contains(index);
            let toggle = toggle.clone();
            let (background, hover) = if is_selected {
                (cx.theme().secondary_hover, cx.theme().secondary_hover)
            } else {
                (gpui_kit::transparent_black(), cx.theme().accent)
            };
            control(label, Role::CheckBox, label, cx)
                .aria_toggled(Toggled::from(is_selected))
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h(CONTROL_HEIGHT)
                .rounded(px(6.))
                .bg(background)
                .hover(move |style| style.bg(hover))
                .active(|style| style.opacity(0.7))
                .text_color(if is_selected {
                    cx.theme().foreground
                } else {
                    cx.theme().muted_foreground
                })
                .on_click(move |_, window, cx| toggle(index, window, cx))
                .child(label)
        });
        let from = Self::change_draft(cx, |draft, time| draft.schedule.from = time);
        let to = Self::change_draft(cx, |draft, time| draft.schedule.to = time);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().flex().gap_1().children(buttons))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child("From")
                    .child(time_stepper("From", draft.schedule.from, cx, from))
                    .child("to")
                    .child(time_stepper("To", draft.schedule.to, cx, to)),
            )
    }

    fn load_details(draft: &Draft, cx: &Context<Self>) -> Div {
        let selected = LOADS
            .into_iter()
            .find(|(load, _)| *load == draft.load)
            .unwrap_or((draft.load, ""));
        let set_load = Self::change_draft(cx, |draft, (load, _): (u8, &str)| draft.load = load);
        div()
            .flex()
            .items_center()
            .gap_3()
            .child("At least")
            .child(radio_group(
                "Lowest load",
                &LOADS,
                selected,
                |(_, label)| label,
                cx,
                set_load,
            ))
    }
}
