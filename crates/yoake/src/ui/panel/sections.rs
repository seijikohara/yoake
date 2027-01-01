//! The controls below the sky.

use gpui_kit::{
    AnyElement, App, Context, Div, Hsla, Pixels, SharedString,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
    },
    div,
    prelude::*,
    px, text,
};
use jiff::{Timestamp, ToSpan as _, civil::Time};
use yoake_core::{
    Afterwards, AssertionKind, Explanation, Load, Process, RunningApp, Screen, Until, duration,
};

use super::Panel;
use crate::{
    actions::{Quit, ShowSettings},
    assets::IconName,
    awake::{Awake, describe, next_time},
    settings::{SESSION_LENGTHS, Settings},
    system::IconSource,
    theme::tabular_digits,
    ui::{
        components::{
            Described as _, ROW_HEIGHT, app_icon, button, button_note, control_text, group_apps,
            icon, note, row, row_text, section_title, surface, switch, time_field, tooltip,
        },
        preferences::{self, Tab},
    },
};

/// The time of little work after which the Mac can sleep, in minutes.
const QUIET_MINUTES: u32 = 10;
/// The number of lines that a list shows without scrolling. The half line shows
/// that the list continues.
const VISIBLE_ROWS: f32 = 5.5;
const COLUMNS: u16 = 3;
const SHORTCUT_HINT: &str = "The shortcut starts this session in every app";
/// The space on the left of an app, because the apps belong to the line above.
const APP_INSET: Pixels = px(28.);

/// Returns the quarter of an hour that is the nearest to the time in one hour.
pub(super) fn first_end(now: Time) -> Time {
    const QUARTER: i64 = 15;
    let minutes = i64::from(now.hour()) * 60 + i64::from(now.minute()) + 60;
    let quarters = (minutes + QUARTER / 2) / QUARTER;
    Time::midnight().wrapping_add((quarters * QUARTER).minutes())
}

impl Panel {
    /// The session that ended with the last run of the app.
    pub(super) fn last_session(&self, cx: &Context<Self>) -> Option<Div> {
        let awake = self.awake.read(cx);
        let session = awake.interrupted()?;
        let until = describe(&session.until);
        let time = match session.until {
            Until::Time(end) => {
                let wait = end.duration_since(awake.observation().now.timestamp());
                Some(SharedString::from(format!("in {}", duration(wait))))
            }
            _ => None,
        };
        let awake = self.awake.clone();
        let row = row("continue", format!("Continue: {until}"))
            .on_click(move |_, _, cx| awake.update(cx, Awake::continue_session))
            .child(icon(IconName::RotateCcwClock, cx.theme().primary))
            .child(row_text(until))
            .when_some(time, |this, time| {
                let note = button_note(time.clone(), cx)
                    .flex_none()
                    .font_features(tabular_digits());
                this.accessibility_description(time).child(note)
            });
        Some(section("Continue the last session").child(surface(cx).p_1().child(row)))
    }

    /// The sessions with a fixed length.
    pub(super) fn durations(&self, cx: &Context<Self>) -> Div {
        let settings = cx.global::<Settings>();
        let shortcut = settings.shortcut().map(yoake_macos::Shortcut::label);
        let quick_minutes = settings.quick_minutes;
        let buttons = SESSION_LENGTHS.map(|(minutes, label)| {
            let shortcut = shortcut.clone().filter(|_| minutes == quick_minutes);
            let awake = self.awake.clone();
            let button = Button::new(label)
                .outline()
                .small()
                .accessibility_label(label)
                .w_full()
                .h(ROW_HEIGHT)
                // The shortcut needs the space of the padding.
                .px_1()
                .on_click(move |_, _, cx| {
                    awake.update(cx, |awake, cx| awake.start_for(minutes, cx));
                })
                .child(control_text(label).flex_none());
            let cell = div().id(SharedString::from(format!("length-{label}")));
            match shortcut {
                Some(shortcut) => {
                    let description = format!("{shortcut}. {SHORTCUT_HINT}");
                    let note = button_note(shortcut, cx).min_w_0().truncate();
                    cell.tooltip(tooltip(SHORTCUT_HINT))
                        .child(button.accessibility_description(description).child(note))
                }
                None => cell.child(button),
            }
        });
        section("Keep awake for").child(div().grid().grid_cols(COLUMNS).gap_2().children(buttons))
    }

    /// The session that ends at a time of the day.
    pub(super) fn clock(&self, cx: &Context<Self>) -> Div {
        let until = self.until.read(cx).time();
        let now = &self.awake.read(cx).observation().now;
        let wait = next_time(now, until).map(|end| {
            let wait = duration(end.duration_since(now.timestamp()));
            note(format!("in {wait}"), cx).font_features(tabular_digits())
        });
        let awake = self.awake.clone();
        let start = button("start-until", "Start")
            .outline()
            .on_click(move |_, _, cx| {
                awake.update(cx, |awake, cx| awake.start_until(until, cx));
            });
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(section_title("Until"))
            .child(div().flex_1().children(wait))
            .child(time_field("Until", &self.until))
            .child(start)
    }

    /// The sessions that end with the work.
    pub(super) fn work(&self, cx: &mut Context<Self>) -> Div {
        let awake = self.awake.read(cx);
        let until = awake.session().map(|session| &session.until);
        let now = awake.observation().now.timestamp();
        let commands: Vec<_> = awake
            .suggestions()
            .into_iter()
            .map(|process| self.command(process, until, now, cx))
            .collect();
        let quiet = Until::Quiet {
            minutes: QUIET_MINUTES,
        };
        let is_quiet = until == Some(&quiet);
        let app = match until {
            Some(Until::AppQuits(app)) => Some(app.name.clone()),
            _ => None,
        };

        let hint = commands.is_empty().then(|| {
            note("Start a command in a terminal, and it appears here.", cx)
                .px_2()
                .py_1p5()
        });
        let panel = cx.weak_entity();
        let shows_apps = self.shows_apps;
        // VoiceOver on macOS does not receive the state from the attribute.
        let state = if shows_apps { "Expanded" } else { "Collapsed" };
        let description = match &app {
            Some(name) => format!("{state}, {name}"),
            None => state.to_owned(),
        };
        let apps = work_row("An app quits", app.is_some(), IconName::AppWindow, cx)
            .aria_expanded(shows_apps)
            .accessibility_description(description)
            .on_click(move |_, _, cx| {
                // The panel exists while the user clicks on it.
                let _ = panel.update(cx, |this, cx| {
                    this.shows_apps = !this.shows_apps;
                    cx.notify();
                });
            })
            .children(app.map(|name| button_note(name, cx).max_w(px(120.)).truncate()))
            .child(icon(
                if shows_apps {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                },
                cx.theme().muted_foreground,
            ));
        let quiet_limits = format!("For {QUIET_MINUTES} min: {}", Load::quiet_limits());
        let quiet_row = work_row("This Mac has little work", is_quiet, IconName::Gauge, cx)
            .accessibility_description(quiet_limits.clone())
            .on_click(self.start(quiet, is_quiet))
            .child(button_note(format!("for {QUIET_MINUTES} min"), cx));
        let quiet_row = div()
            .id("quiet")
            .tooltip(tooltip(quiet_limits))
            .child(quiet_row);
        section("Until this ends").child(
            surface(cx)
                .p_1()
                .children(hint)
                .child(list("commands", commands))
                .child(apps)
                .when(shows_apps, |this| this.child(self.apps(cx)))
                .child(quiet_row),
        )
    }

    fn command(
        &self,
        process: &Process,
        until: Option<&Until>,
        now: Timestamp,
        cx: &App,
    ) -> AnyElement {
        let is_current = matches!(until, Some(Until::ProcessEnds { id, .. }) if *id == process.id);
        let title = process.title();
        let folder = process
            .folder
            .as_deref()
            .and_then(|folder| Some(folder.file_name()?.to_string_lossy().into_owned()));
        let time = Timestamp::from_microsecond(process.id.started_at)
            .ok()
            .map(|start| duration(now.duration_since(start)));
        let details: Vec<_> = folder.iter().chain(&time).map(String::as_str).collect();
        let description = details.join(", ");
        let end = Until::ProcessEnds {
            id: process.id,
            name: title.clone(),
        };
        let id = format!("command-{}", process.id.number);
        row(SharedString::from(id), format!("Until {title} ends"))
            .when(!description.is_empty(), |this| {
                this.accessibility_description(description)
            })
            .toggled(is_current)
            .on_click(self.start(end, is_current))
            // The color marks the end that no other app offers.
            .child(state_icon(
                is_current,
                IconName::Terminal,
                cx.theme().primary,
                cx,
            ))
            .child(row_text(title))
            .children(folder.map(|folder| {
                button_note(folder, cx)
                    .flex_none()
                    .max_w(px(88.))
                    .truncate()
            }))
            .children(time.map(|time| {
                button_note(time, cx)
                    .flex_none()
                    .min_w(px(64.))
                    .text_right()
                    .font_features(tabular_digits())
            }))
            .into_any_element()
    }

    /// Lists the running apps.
    fn apps(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let awake = self.awake.read(cx);
        let apps = awake.visible_apps();
        let until = awake.session().map(|session| session.until.clone());
        let rows = apps.into_iter().map(|RunningApp { app, place }| {
            let source = IconSource::App(app.identifier.clone());
            let image = self.icons.update(cx, |icons, cx| icons.icon(source, cx));
            let end = Until::AppQuits(app.clone());
            let is_current = until.as_ref() == Some(&end);
            let row = row(
                SharedString::from(app.identifier),
                format!("Until {} quits", app.name),
            )
            .pl(APP_INSET)
            .toggled(is_current)
            .on_click(self.start(end, is_current))
            .child(app_icon(image, IconName::AppWindow, cx))
            .child(row_text(app.name))
            .when(is_current, |this| {
                this.child(icon(IconName::Check, cx.theme().primary))
            });
            (place, row.into_any_element())
        });
        let rows: Vec<_> = rows.collect();
        list("apps", group_apps(rows, APP_INSET, cx))
    }

    /// Returns a handler that starts a session. A click on the current session
    /// changes nothing.
    fn start(
        &self,
        until: Until,
        is_current: bool,
    ) -> impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut App) + use<> {
        let awake = self.awake.clone();
        move |_, _, cx| {
            if !is_current {
                awake.update(cx, |awake, cx| awake.start(until.clone(), cx));
            }
        }
    }

    pub(super) fn switches(&self, cx: &Context<Self>) -> Div {
        // A running session can have other values than the settings.
        let settings = cx.global::<Settings>();
        let session = self.awake.read(cx).session();
        let screen = session.map_or(settings.screen, |session| session.screen);
        let afterwards = session.map_or(settings.afterwards, |session| session.afterwards);
        let (first, second) = (self.awake.clone(), self.awake.clone());
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(switch(
                "Keep the displays on",
                screen == Screen::StaysOn,
                move |is_on, _, cx| {
                    let screen = if is_on {
                        Screen::StaysOn
                    } else {
                        Screen::MayTurnOff
                    };
                    first.update(cx, |awake, cx| awake.set_screen(screen, cx));
                },
            ))
            .child(switch(
                "Sleep when the session ends",
                afterwards == Afterwards::Sleep,
                move |is_on, _, cx| {
                    let afterwards = if is_on {
                        Afterwards::Sleep
                    } else {
                        Afterwards::Nothing
                    };
                    second.update(cx, |awake, cx| awake.set_afterwards(afterwards, cx));
                },
            ))
    }

    /// Explains which other programs keep the Mac awake.
    pub(super) fn other_programs(&self, cx: &mut Context<Self>) -> Option<Div> {
        let awake = self.awake.read(cx);
        let title = if awake.is_awake() {
            "Also keeping this Mac awake"
        } else {
            "Keeping this Mac awake"
        };
        let explanations = awake.explanations().to_vec();
        if explanations.is_empty() {
            return None;
        }
        let programs = explanations
            .into_iter()
            .enumerate()
            .map(|(index, explanation)| self.program(explanation, cx).id(("program", index)))
            .collect::<Vec<_>>();
        Some(section(title).children(programs))
    }

    fn program(&self, explanation: Explanation, cx: &mut Context<Self>) -> Div {
        let source = IconSource::Process {
            number: explanation.process,
            name: explanation.owner.clone(),
        };
        let image = self.icons.update(cx, |icons, cx| icons.icon(source, cx));
        let reason = match explanation.kind {
            AssertionKind::Display => format!("{}. The displays stay on", explanation.reason),
            AssertionKind::Idle | AssertionKind::System => explanation.reason,
        };
        div()
            .flex()
            .gap_2()
            .child(app_icon(image, IconName::Settings, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(text!(explanation.owner)))
                    .child(note(reason, cx).line_clamp(2).text_ellipsis()),
            )
    }

    pub(super) fn footer(&self, cx: &App) -> Div {
        let rules = &cx.global::<Settings>().rules;
        let count = rules.iter().filter(|rule| rule.is_enabled).count();
        let enabled = format!("{count} on");
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            // The text of the commands is in line with the sections.
            .px_2()
            .py_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                command("Rules", format!("Rules, {enabled}"))
                    .on_click(|_, _, cx| preferences::show_tab(Tab::Rules, cx))
                    .child(button_note(enabled, cx)),
            )
            .child(div().flex_1())
            .child(
                command("Settings", "Settings")
                    .tooltip_with_action("Show the settings", &ShowSettings, None)
                    .on_click(|_, _, cx| preferences::show(cx)),
            )
            .child(
                command("Quit", "Quit Yoake")
                    .tooltip_with_action("Quit Yoake", &Quit, None)
                    .on_click(|_, _, cx| cx.quit()),
            )
    }
}

/// Creates a command at the lower edge of the panel.
fn command(text: &'static str, label: impl Into<SharedString>) -> Button {
    Button::new(text)
        .ghost()
        .small()
        .accessibility_label(label)
        .child(control_text(text))
}

fn section(title: &'static str) -> Div {
    div().flex().flex_col().gap_2().child(section_title(title))
}

/// Creates a line for an end that does not depend on a command.
fn work_row(label: &'static str, is_current: bool, symbol: IconName, cx: &App) -> Button {
    row(label, label)
        .toggled(is_current)
        .child(state_icon(
            is_current,
            symbol,
            cx.theme().muted_foreground,
            cx,
        ))
        .child(row_text(label))
}

/// Draws the symbol of an end. The end of the current session has a check mark.
fn state_icon(is_current: bool, symbol: IconName, color: Hsla, cx: &App) -> Icon {
    if is_current {
        icon(IconName::Check, cx.theme().primary)
    } else {
        icon(symbol, color)
    }
}

/// Creates a list that scrolls if it has many lines.
fn list(id: &'static str, rows: Vec<AnyElement>) -> impl IntoElement {
    let height: Pixels = ROW_HEIGHT * VISIBLE_ROWS;
    div()
        .flex()
        .flex_col()
        .flex_none()
        // The scroll area would otherwise fill the parent.
        .h_auto()
        .max_h(height)
        .overflow_y_scrollbar()
        .id(id)
        .children(rows)
}

#[cfg(test)]
mod tests {
    use jiff::civil::time;

    use super::*;

    #[test]
    fn the_first_end_is_a_quarter_of_an_hour_about_one_hour_later() {
        for (now, end) in [
            (time(22, 48, 0, 0), time(23, 45, 0, 0)),
            (time(22, 53, 0, 0), time(0, 0, 0, 0)),
            (time(9, 0, 0, 0), time(10, 0, 0, 0)),
            (time(23, 59, 59, 0), time(1, 0, 0, 0)),
        ] {
            assert_eq!(first_end(now), end, "{now}");
        }
    }
}
