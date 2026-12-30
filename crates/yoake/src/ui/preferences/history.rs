//! The ended sessions.

use gpui::{Context, Div, FontWeight, PromptLevel, Window, div, prelude::*, px, relative};
use jiff::{SignedDuration, Timestamp, ZonedDateTime, tz::TimeZone};
use yoake_core::{Afterwards, Record, clock, duration};

use super::Preferences;
use crate::{
    awake::{describe, describe_end},
    theme::{Theme, tabular_digits},
    ui::components::{Button, note, surface},
};

/// The period of the total.
const WEEK: SignedDuration = SignedDuration::from_hours(7 * 24);

/// Returns the time of all sessions in the week before `now`.
fn total_of_week(history: &[Record], now: Timestamp) -> SignedDuration {
    let start = now - WEEK;
    history
        .iter()
        .map(|record| record.ended_at.duration_since(record.started_at.max(start)))
        .filter(SignedDuration::is_positive)
        .sum()
}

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
    pub(super) fn history(&self, theme: &Theme, cx: &Context<Self>) -> Div {
        let awake = self.awake.read(cx);
        let history = awake.history();
        let now = &awake.observation().now;
        let page = div().flex().flex_col().gap_4().px_6().py_4();
        if history.is_empty() {
            return page.px_8().gap_0().child("No sessions yet").child(note(
                "Click the sun in the menu bar to start one. It appears here after its end.",
                theme,
            ));
        }
        let total = duration(total_of_week(history, now.timestamp()));
        let last = history.len() - 1;
        let records = history.iter().enumerate().map(|(index, record)| {
            line(record, now, theme).when(index < last, |this| {
                this.border_b_1().border_color(theme.border)
            })
        });
        page.child(
            div()
                .flex()
                .items_center()
                .px_3()
                .child(
                    div()
                        .flex_1()
                        .child(
                            div()
                                .text_size(px(21.))
                                .line_height(relative(1.2))
                                .font_weight(FontWeight::SEMIBOLD)
                                .font_features(tabular_digits())
                                .child(total),
                        )
                        .child(note("Length of all sessions in the last 7 days", theme)),
                )
                .child(
                    Button::new("clear-history", "Clear history")
                        .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx))),
                ),
        )
        .child(surface(theme).children(records))
    }

    fn clear(&self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = window.prompt(
            PromptLevel::Warning,
            "Clear the history?",
            Some("You cannot restore it."),
            &["Clear history", "Cancel"],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                // The window can close before the answer.
                let _ = this.update(cx, |this, cx| {
                    this.awake.update(cx, |awake, cx| awake.clear_history(cx));
                });
            }
        })
        .detach();
    }
}

fn line(record: &Record, now: &ZonedDateTime, theme: &Theme) -> Div {
    let start = record.started_at.to_zoned_datetime(TimeZone::system());
    let end = match record.afterwards {
        Afterwards::Nothing => describe_end(record.reason).to_owned(),
        Afterwards::Sleep => format!("{}, then sleep", describe_end(record.reason)),
    };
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
                .child(div().truncate().child(describe(&record.until)))
                .child(note(end, theme)),
        )
        .child(
            div()
                .flex_none()
                .text_right()
                .font_features(tabular_digits())
                .child(duration(record.ended_at.duration_since(record.started_at)))
                .child(note(describe_start(&start, now), theme)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    #[test]
    fn the_total_contains_only_the_last_seven_days() {
        let now = fixtures::now().timestamp();
        let hours = SignedDuration::from_hours;
        let record = |start: i64, length: i64| Record {
            started_at: now - hours(start),
            ended_at: now - hours(start - length),
            ..fixtures::history().remove(0)
        };
        assert_eq!(total_of_week(&[], now), SignedDuration::ZERO);
        // The second session started before the period, and the third ended before.
        let history = [record(5, 2), record(170, 5), record(200, 10)];
        assert_eq!(total_of_week(&history, now), hours(2 + 3));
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
