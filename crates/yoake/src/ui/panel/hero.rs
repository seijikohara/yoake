//! The state of the Mac in one sentence, on the sky.

use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Context, FontWeight, Pixels, Role, SharedString,
    component::ActiveTheme as _, div, prelude::*, px, relative,
};
use jiff::{SignedDuration, SignedDurationRound, Unit};
use yoake_core::{Afterwards, Until, duration};

use super::{
    Panel,
    sky::{self, Sky},
};
use crate::{
    awake::{Awake, describe, describe_objection, describe_rules},
    theme::{sky as colors, tabular_digits},
    ui::components::{CONTROL_HEIGHT, control},
};

/// The time that the "Add 30 min" button adds.
const ADDED_MINUTES: u32 = 30;
/// The time in which the sun rises after the start of a session.
const SUNRISE: Duration = Duration::from_millis(600);

const PADDING: Pixels = px(20.);
const TITLE_SIZE: Pixels = px(21.);
const TITLE_LINE_HEIGHT: f32 = 1.2;
const TITLE_LINES: usize = 2;
const TEXT_SIZE: Pixels = px(12.5);
/// The width of the note at night. The moon is on the right side of the note.
const NIGHT_NOTE_WIDTH: Pixels = px(232.);
/// The number of lines of the note at night.
const NIGHT_NOTE_LINES: usize = 2;
/// The opacity of the buttons in front of the sky.
const BUTTON_OPACITY: f32 = 0.66;
const BUTTON_HOVER_OPACITY: f32 = 0.8;

/// The text on the sky.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Headline {
    pub title: String,
    pub note: Option<String>,
}

impl Headline {
    pub fn new(awake: &Awake, cx: &App) -> Self {
        let state = awake.state();
        if awake.sleeps_soon() {
            return Self {
                title: "The work is done".to_owned(),
                note: Some("This Mac sleeps in a few seconds".to_owned()),
            };
        }
        let is_rejected = awake.rejection().is_some();
        if is_rejected && !awake.is_awake() {
            return Self {
                title: "This Mac can still sleep".to_owned(),
                note: Some(
                    "macOS rejected the request to stay awake. Try again, or restart this Mac"
                        .to_owned(),
                ),
            };
        }
        // An earlier request can still keep the Mac awake.
        let problem = is_rejected.then(|| "macOS rejected the change for the displays".to_owned());
        if let (Some(session), true) = (&state.session, awake.is_awake()) {
            // The description starts with "Until".
            let title = format!("Awake u{}", &describe(&session.until)[1..]);
            let now = awake.observation().now.timestamp();
            let elapsed = now.duration_since(session.started_at);
            let time = match awake.remaining() {
                Some(remaining) => Some(format!("{} left", duration(round_up(remaining)))),
                None if elapsed < SignedDuration::from_mins(1) => None,
                None => Some(format!("{} so far", duration(elapsed))),
            };
            // A session that only the user can stop has no end of the work.
            let sleeps = session.afterwards == Afterwards::Sleep && session.until != Until::Stopped;
            let note = match (time, sleeps) {
                (Some(time), true) => Some(format!("{time}, then this Mac sleeps")),
                (None, true) => Some("Then this Mac sleeps".to_owned()),
                (time, false) => time,
            };
            return Self {
                title,
                note: problem.or(note),
            };
        }
        if awake.is_awake() {
            return Self {
                title: "A rule keeps this Mac awake".to_owned(),
                note: problem.or_else(|| describe_rules(&awake.active_rules(cx))),
            };
        }
        let sleep_time = awake.sleep_timers().system;
        Self {
            title: "This Mac can sleep".to_owned(),
            note: match (state.objection, sleep_time) {
                (Some(objection), _) => Some(format!(
                    "Rules wait, because {}",
                    describe_objection(objection)
                )),
                (None, _) if !awake.explanations().is_empty() => Some(match awake.explanations() {
                    [program] => format!("{} still keeps it awake", program.owner),
                    programs => format!("{} other programs still keep it awake", programs.len()),
                }),
                (None, Some(time)) => {
                    let time = SignedDuration::try_from(time).unwrap_or(SignedDuration::MAX);
                    Some(format!("It sleeps after {} without input", duration(time)))
                }
                (None, None) => None,
            },
        }
    }
}

/// Rounds a time up to a full minute, as the menu bar does. The last minute has
/// seconds.
fn round_up(time: SignedDuration) -> SignedDuration {
    if time <= SignedDuration::from_mins(1) {
        return time;
    }
    let minutes = SignedDurationRound::new()
        .smallest(Unit::Minute)
        .mode(jiff::RoundMode::Ceil);
    time.round(minutes).unwrap_or(time)
}

impl Panel {
    pub(super) fn hero(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let awake = self.awake.read(cx);
        let headline = Headline::new(awake, cx);
        let is_awake = awake.is_awake();
        let sky = if is_awake {
            Sky::Awake {
                progress: awake.progress(),
            }
        } else {
            Sky::Night
        };
        let label = match &headline.note {
            Some(note) => format!("{}. {note}", headline.title),
            None => headline.title.clone(),
        };
        let air = div().absolute().top_0().left_0().size_full();
        let air = match self.sunrise {
            Some(start) => air
                .with_animation(
                    ("sunrise", start.as_millisecond().cast_unsigned()),
                    Animation::new(SUNRISE).with_easing(gpui_kit::ease_out_quint()),
                    move |air, rise| air.child(sky.element(rise)),
                )
                .into_any_element(),
            None => air.child(sky.element(1.)).into_any_element(),
        };
        div()
            .id("state")
            .role(Role::Group)
            .aria_label(label)
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .h(sky::HEIGHT)
            .p(PADDING)
            .pb_4()
            .overflow_hidden()
            .text_color(gpui_kit::white())
            .child(air)
            .child(
                div()
                    .relative()
                    .line_clamp(TITLE_LINES)
                    .text_ellipsis()
                    .text_size(TITLE_SIZE)
                    .line_height(relative(TITLE_LINE_HEIGHT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_features(tabular_digits())
                    .child(headline.title),
            )
            .children(headline.note.map(|note| {
                div()
                    .relative()
                    .map(|this| {
                        if is_awake {
                            this.truncate()
                        } else {
                            this.max_w(NIGHT_NOTE_WIDTH)
                                .line_clamp(NIGHT_NOTE_LINES)
                                .text_ellipsis()
                        }
                    })
                    .text_size(TEXT_SIZE)
                    .font_features(tabular_digits())
                    .child(note)
            }))
            .child(div().flex_1())
            .child(
                div()
                    .relative()
                    .flex()
                    .gap_2()
                    .children(self.sky_buttons(cx)),
            )
    }

    /// Returns the commands that fit the current state.
    fn sky_buttons(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let awake = self.awake.read(cx);
        let mut buttons = Vec::new();
        if awake.sleeps_soon() {
            buttons.push(self.sky_button("Stay awake", cx, Awake::cancel_sleep));
        } else if awake.rejection().is_some() {
            buttons.push(self.sky_button("Try again", cx, Awake::retry));
            buttons.push(self.sky_button("Stop", cx, Awake::stop));
        } else if awake.is_awake() {
            buttons.push(self.sky_button("Stop", cx, Awake::stop));
            if awake.remaining().is_some() {
                buttons.push(self.sky_button("Add 30 min", cx, |awake, cx| {
                    awake.add_minutes(ADDED_MINUTES, cx);
                }));
            }
        }
        buttons
    }

    fn sky_button(
        &self,
        label: &'static str,
        cx: &App,
        command: fn(&mut Awake, &mut Context<Awake>),
    ) -> AnyElement {
        let awake = self.awake.clone();
        control(label, Role::Button, SharedString::from(label), cx.theme())
            .flex()
            .items_center()
            .h(CONTROL_HEIGHT)
            .px_3()
            .rounded(px(6.))
            .bg(colors::night().opacity(BUTTON_OPACITY))
            .hover(|style| style.bg(colors::night().opacity(BUTTON_HOVER_OPACITY)))
            .active(|style| style.opacity(0.7))
            // The focus color of the theme is not visible in front of each sky.
            .focus_visible(|style| style.border_color(gpui_kit::white()))
            .on_click(move |_, _, cx| awake.update(cx, command))
            .child(label)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Hsla, white};

    use super::*;
    use crate::theme::{
        mix,
        tests::{MIN_TEXT_CONTRAST, contrast},
    };

    /// Returns the color of the air at a height. 0 is the upper edge.
    fn air(light: f32, height: f32) -> Hsla {
        let colors = colors::colors(light);
        let [(from, upper), (to, lower)] = colors
            .array_windows()
            .find(|[_, (to, _)]| height <= *to)
            .expect("the height is not below the horizon");
        mix(*upper, *lower, (height - from) / (to - from))
    }

    /// Returns the lower edge of the text as a part of the height of the sky.
    fn text_end(title_lines: f32, note_lines: f32) -> f32 {
        const NOTE_LINE_HEIGHT: f32 = 1.4;
        let title = TITLE_SIZE * TITLE_LINE_HEIGHT * title_lines;
        (PADDING + title + TEXT_SIZE * NOTE_LINE_HEIGHT * note_lines) / sky::HEIGHT
    }

    fn assert_readable(sky: Sky, title_lines: f32, note_lines: f32) {
        for step in 0..=20 {
            let height = text_end(title_lines, note_lines) * step as f32 / 20.;
            let contrast = contrast(white(), air(sky.light(), height));
            assert!(
                contrast >= MIN_TEXT_CONTRAST,
                "{sky:?} {height}: {contrast}"
            );
        }
    }

    #[test]
    fn the_text_is_readable_on_each_sky() {
        for step in 0..=100 {
            let progress = Some(step as f32 / 100.);
            // The title of a session with a planned end has one line.
            assert_readable(Sky::Awake { progress }, 1., 1.);
        }
        assert_readable(Sky::Awake { progress: None }, TITLE_LINES as f32, 1.);
        // The titles at night have one line.
        assert_readable(Sky::Night, 1., NIGHT_NOTE_LINES as f32);
    }

    #[test]
    fn the_buttons_are_readable_on_each_sky() {
        for step in 0..=100 {
            let sky = Sky::Awake {
                progress: Some(step as f32 / 100.),
            };
            for height in [0.7, 0.8, 0.9, 1.] {
                for opacity in [BUTTON_OPACITY, BUTTON_HOVER_OPACITY] {
                    let background = mix(air(sky.light(), height), colors::night(), opacity);
                    assert!(contrast(white(), background) >= MIN_TEXT_CONTRAST);
                }
            }
        }
    }

    #[test]
    fn the_remaining_time_agrees_with_the_menu_bar() {
        for (seconds, text) in [(45, "45 s"), (60, "1 min"), (61, "2 min"), (3_541, "1 h")] {
            let time = round_up(SignedDuration::from_secs(seconds));
            assert_eq!(duration(time), text, "{seconds} s");
        }
    }
}
