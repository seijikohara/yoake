//! The ended sessions and the ended periods of rules.

use gpui_kit::{
    AnyElement, App, Context, Div, FontWeight, Window,
    component::{ActiveTheme as _, WindowExt as _, button::ButtonVariant},
    div,
    prelude::*,
    relative, text,
};
use jiff::{SignedDuration, ZonedDateTime, tz::TimeZone};
use yoake_core::{Afterwards, Entry, clock, duration, time_awake};

use super::Preferences;
use crate::{
    assets::IconName,
    awake::{describe_end, describe_entry},
    theme::{TITLE, tabular_digits},
    ui::components::{button, empty_page, note, surface},
};

/// The period of the total.
const WEEK: SignedDuration = SignedDuration::from_hours(7 * 24);

/// Returns a start such as "Today 19:48" or "Mon, Dec 28 19:48".
fn describe_start(start: &ZonedDateTime, now: &ZonedDateTime) -> String {
    let date = start.date();
    let day = if date == now.date() {
        "Today".to_owned()
    } else if now.date().yesterday().is_ok_and(|day| day == date) {
        "Yesterday".to_owned()
    } else {
        start.strftime("%a, %b %-d").to_string()
    };
    format!("{day} {}", clock(start))
}

impl Preferences {
    pub(super) fn history(&self, cx: &Context<Self>) -> AnyElement {
        let awake = self.awake.read(cx);
        let history = awake.history();
        let now = &awake.observation().now;
        if history.is_empty() {
            return empty_page(
                IconName::RotateCcwClock,
                "No history yet",
                "A session appears here after its end, and also the time in which a rule kept \
                 this Mac awake.",
                cx,
            )
            .into_any_element();
        }
        let end = now.timestamp();
        let total = duration(time_awake(history, end - WEEK, end));
        let last = history.len() - 1;
        let entries = history.iter().enumerate().map(|(index, entry)| {
            line(entry, now, cx)
                .id(("entry", index))
                .when(index < last, |this| {
                    this.border_b_1().border_color(cx.theme().border)
                })
        });
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_4()
            .px_6()
            .py_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .px_3()
                    .child(
                        div()
                            .flex_1()
                            .child(
                                div()
                                    .text_size(TITLE)
                                    .line_height(relative(1.2))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .font_features(tabular_digits())
                                    .child(text!(total)),
                            )
                            .child(note("Sessions and rules in the last 7 days", cx)),
                    )
                    .child(
                        button("clear-history", "Clear history")
                            .outline()
                            .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx))),
                    ),
            )
            .child(surface(cx).children(entries))
            .into_any_element()
    }

    fn clear(&self, window: &mut Window, cx: &mut App) {
        let awake = self.awake.clone();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let awake = awake.clone();
            alert
                .title("Clear the history?")
                .description("You cannot restore it.")
                .confirm()
                .ok_text("Clear history")
                .ok_variant(ButtonVariant::Danger)
                .cancel_text("Cancel")
                .on_ok(move |_, _, cx| {
                    awake.update(cx, |awake, cx| awake.clear_history(cx));
                    true
                })
        });
    }
}

/// Describes the kind of a period and the reason for its end.
fn describe_result(entry: &Entry) -> String {
    match entry {
        Entry::Session(record) if record.afterwards == Afterwards::Sleep => {
            format!("Session: {}, then sleep", describe_end(record.reason))
        }
        Entry::Session(record) => format!("Session: {}", describe_end(record.reason)),
        Entry::Rule(record) => format!("Rule: {}", describe_end(record.reason)),
    }
}

fn line(entry: &Entry, now: &ZonedDateTime, cx: &App) -> Div {
    let start = entry.started_at().to_zoned_datetime(TimeZone::system());
    div()
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(text!(describe_entry(entry))))
                .child(note(describe_result(entry), cx)),
        )
        .child(
            div()
                .flex_none()
                .text_right()
                .font_features(tabular_digits())
                .child(text!(duration(
                    entry.ended_at().duration_since(entry.started_at()),
                )))
                .child(note(describe_start(&start, now), cx)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    #[test]
    fn a_line_shows_the_kind_and_the_result() {
        let results: Vec<_> = fixtures::history().iter().map(describe_result).collect();
        assert_eq!(
            results,
            [
                "Session: completed",
                "Rule: completed",
                "Session: completed",
                "Session: stopped",
                "Session: completed, then sleep",
            ]
        );
    }

    #[test]
    fn the_start_has_the_shortest_clear_date() {
        let now = fixtures::now();
        let text = |hours| describe_start(&(&now - SignedDuration::from_hours(hours)), &now);
        assert_eq!(text(2), "Today 20:48");
        assert_eq!(text(23), "Yesterday 23:48");
        assert_eq!(text(48), "Sun, Dec 27 22:48");
    }
}
