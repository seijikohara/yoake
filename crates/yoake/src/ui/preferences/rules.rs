//! The list of the rules and the editor of one rule.

use gpui_kit::{
    AnyElement, App, Context, Div, Entity, Role, SharedString, Subscription, Window,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _,
        button::ButtonVariants as _,
        button::{Toggle, ToggleGroup, ToggleVariants as _},
        empty::EmptyContent,
        h_flex,
        input::{Input, InputEvent, InputState},
        radio::{Radio, RadioGroup},
        scroll::ScrollableElement as _,
        time_field::TimeFieldState,
    },
    div,
    prelude::*,
    px, text,
};
use jiff::civil::Time;
use yoake_core::{Condition, Days, Place, Rule, RunningApp, Schedule, Screen};

use super::Preferences;
use crate::{
    assets::IconName,
    settings::{Settings, change},
    system::IconSource,
    theme::BODY,
    ui::components::{
        ROW_HEIGHT, app_icon, button, choice, control_text, empty_page, group_apps, icon,
        icon_button, note, row, row_text, section_title, surface, switch, switch_line, time_field,
    },
};

const DAY_LABELS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
/// The loads that the user can select, in percent.
const LOADS: [(u8, &str); 4] = [(10, "10%"), (25, "25%"), (50, "50%"), (75, "75%")];
const DEFAULT_LOAD: u8 = 50;
const DEFAULT_SCHEDULE: Schedule = Schedule {
    days: Days::WORKDAYS,
    from: Time::constant(9, 0, 0, 0),
    to: Time::constant(18, 0, 0, 0),
};
/// The number of conditions in a line.
const KIND_COLUMNS: u16 = 3;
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
    command: Entity<InputState>,
    days: Days,
    from: Entity<TimeFieldState>,
    to: Entity<TimeFieldState>,
    load: u8,
    screen: Screen,
    _subscriptions: [Subscription; 3],
}

impl Draft {
    /// Creates a draft with the values of a rule, or with the default values.
    fn new(rule: Option<&Rule>, window: &mut Window, cx: &mut Context<Preferences>) -> Self {
        let command = cx.new(|cx| InputState::new(window, cx).placeholder("For example ffmpeg"));
        let events = cx.subscribe(&command, |this, _, event, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => this.save_draft(cx),
            _ => {}
        });
        let schedule = match rule.map(|rule| &rule.condition) {
            Some(Condition::Schedule(schedule)) => *schedule,
            _ => DEFAULT_SCHEDULE,
        };
        let mut field = |time| {
            cx.new(|cx| {
                let mut field = TimeFieldState::new(window, cx);
                field.set_time(time, window, cx);
                field
            })
        };
        let (from, to) = (field(schedule.from), field(schedule.to));
        let subscriptions = [
            events,
            cx.observe(&from, |_, _, cx| cx.notify()),
            cx.observe(&to, |_, _, cx| cx.notify()),
        ];
        let mut draft = Self {
            id: rule.map(|rule| rule.id),
            kind: rule.map_or(Kind::App, |rule| Kind::of(&rule.condition)),
            app: None,
            command,
            days: schedule.days,
            from,
            to,
            load: DEFAULT_LOAD,
            screen: rule.map_or_else(Screen::default, |rule| rule.screen),
            _subscriptions: subscriptions,
        };
        match rule.map(|rule| &rule.condition) {
            Some(Condition::AppRuns(app)) => draft.app = Some(app.clone()),
            Some(Condition::CommandRuns(name)) => draft
                .command
                .update(cx, |input, cx| input.set_value(name.clone(), window, cx)),
            Some(Condition::Busy { percent }) => draft.load = *percent,
            Some(Condition::Schedule(_) | Condition::ExternalDisplay | Condition::PowerAdapter)
            | None => {}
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
            Kind::Command => match self.command.read(cx).value().trim() {
                "" => Err("Enter the name of a command"),
                name => Ok(Condition::CommandRuns(name.to_owned())),
            },
            Kind::Schedule if self.days.is_empty() => Err("Select at least one day"),
            Kind::Schedule => Ok(Condition::Schedule(Schedule {
                days: self.days,
                from: self.from.read(cx).time(),
                to: self.to.read(cx).time(),
            })),
            Kind::ExternalDisplay => Ok(Condition::ExternalDisplay),
            Kind::PowerAdapter => Ok(Condition::PowerAdapter),
            Kind::Busy => Ok(Condition::Busy { percent: self.load }),
        }
    }
}

impl Preferences {
    pub(super) fn rules(&self, cx: &mut Context<Self>) -> AnyElement {
        let rules = cx.global::<Settings>().rules.clone();
        let is_adding = self.draft.as_ref().is_some_and(|draft| draft.id.is_none());
        let add = button("add-rule", "Add rule")
            .outline()
            .icon(Icon::new(IconName::Plus))
            .disabled(self.draft.is_some())
            .on_click(cx.listener(|this, _, window, cx| this.edit(None, window, cx)));
        if rules.is_empty() && !is_adding {
            return empty_page(
                IconName::SlidersHorizontal,
                "No rules yet",
                "A rule keeps this Mac awake without a click, for example while an app or a \
                 command runs.",
                cx,
            )
            .content(EmptyContent::new().child(add))
            .into_any_element();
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
        let page = div().flex().flex_none().flex_col().gap_3().px_6().py_4();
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
        .into_any_element()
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
        let (line, switch) = switch_line(
            ("rule", id),
            description.clone(),
            rule.is_enabled,
            move |is_on, _, cx| {
                change(cx, |settings| {
                    if let Some(rule) = settings.rules.iter_mut().find(|rule| rule.id == id) {
                        rule.is_enabled = is_on;
                    }
                });
            },
        );
        let line = line.flex_1().min_w_0().child(switch).child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(color)
                // VoiceOver reads the sentence as the name of the switch.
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
            .child(line)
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
        // The arrow keys select the next condition, so the focus must stay there.
        if kind == Kind::Command && !window.last_input_was_keyboard() {
            draft
                .command
                .update(cx, |input, cx| input.focus(window, cx));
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
        let selected = Kind::ALL.iter().position(|kind| *kind == draft.kind);
        let kinds = Kind::ALL.map(|kind| {
            Radio::new(kind.label())
                .small()
                .accessibility_label(kind.label())
                .child(
                    h_flex()
                        .gap_1p5()
                        .child(icon(kind.icon(), cx.theme().muted_foreground))
                        .child(control_text(kind.label())),
                )
        });
        let kinds = RadioGroup::horizontal("kinds")
            .grid()
            .grid_cols(KIND_COLUMNS)
            .gap_x_2()
            .gap_y_3()
            .selected_index(selected)
            .children(kinds)
            .on_change(cx.listener(|this, &index: &usize, window, cx| {
                this.set_kind(Kind::ALL[index], window, cx);
            }));
        let details = match draft.kind {
            Kind::App => Some(self.app_details(draft, cx).into_any_element()),
            Kind::Command => Some(
                Input::new(&draft.command)
                    .small()
                    .text_size(BODY)
                    .aria_label("Name of the command")
                    .into_any_element(),
            ),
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
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .child(section_title(title))
            .child(
                div()
                    .id("condition")
                    .role(Role::Group)
                    .aria_label("Condition")
                    .child(kinds),
            )
            .children(details)
            .child(switch(
                "Keep the displays on",
                draft.screen == Screen::StaysOn,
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
    fn app_details(&self, draft: &Draft, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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
            .flex_none()
            // The scroll area would otherwise fill the parent.
            .h_auto()
            .max_h(ROW_HEIGHT * VISIBLE_APPS)
            .overflow_y_scrollbar()
            .children(group_apps(rows, px(8.), cx))
            .when(is_empty, |this| {
                this.child(note("Open the app, and it appears here.", cx).px_2())
            })
    }

    fn schedule_details(draft: &Draft, cx: &Context<Self>) -> Div {
        let days = draft.days;
        let set_days = Self::change_draft(cx, |draft, days| draft.days = days);
        let toggles = (0..).zip(DAY_LABELS).map(|(index, label)| {
            let is_selected = days.contains(index);
            Toggle::new(label)
                .label(label)
                .checked(is_selected)
                .flex_1()
                .text_size(BODY)
                // The usual color of a pressed toggle is almost the background.
                .when(is_selected, |this| {
                    this.bg(cx.theme().primary)
                        .text_color(cx.theme().primary_foreground)
                })
        });
        let group = ToggleGroup::new("days")
            .accessibility_label("Days")
            .segmented()
            .outline()
            .small()
            .w_full()
            .children(toggles)
            .on_click(move |states, window, cx| {
                let changed = (0..)
                    .zip(states)
                    .filter(|&(index, state)| days.contains(index) != *state)
                    .fold(days, |days, (index, _)| days.toggled(index));
                set_days(changed, window, cx);
            });
        div().flex().flex_col().gap_3().child(group).child(
            div()
                .flex()
                .items_center()
                .gap_2()
                // The fields have the words as their names.
                .child("From")
                .child(time_field("From", &draft.from))
                .child("to")
                .child(time_field("To", &draft.to)),
        )
    }

    fn load_details(draft: &Draft, cx: &Context<Self>) -> Div {
        let set_load = Self::change_draft(cx, |draft, load| draft.load = load);
        let loads = choice(
            "Lowest load",
            &LOADS,
            draft.load,
            LOADS.len() as u16,
            set_load,
        );
        div()
            .flex()
            .items_center()
            .gap_4()
            .child(text!("At least"))
            .child(loads)
    }
}
