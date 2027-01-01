//! The settings that protect the battery.

use gpui_kit::{
    App, Context, Div, Hsla, Role, component::ActiveTheme as _, div, prelude::*, px, relative, text,
};
use yoake_core::{Power, PowerSource};

use super::{Preferences, general::switch_setting, setting};
use crate::{
    awake::{Awake, describe_objection},
    settings::{Settings, change},
    theme::{TITLE, tabular_digits},
    ui::components::{choice, note, surface},
};

/// The lowest charges that the user can select, in percent. `None` has no limit.
const LIMITS: [(Option<u8>, &str); 5] = [
    (None, "Off"),
    (Some(10), "10%"),
    (Some(20), "20%"),
    (Some(30), "30%"),
    (Some(50), "50%"),
];

impl Preferences {
    pub(super) fn battery(&self, cx: &Context<Self>) -> Div {
        let guard = cx.global::<Settings>().guard;
        let power = self.awake.read(cx).power();
        let limits = choice(
            "Lowest charge",
            &LIMITS,
            guard.minimum_charge,
            LIMITS.len() as u16,
            |limit, _, cx| change(cx, |settings| settings.guard.minimum_charge = limit),
        );
        let result = describe_effect(self.awake.read(cx));
        let muted = cx.theme().muted_foreground;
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
                    .flex_col()
                    .gap_2()
                    .px_3()
                    .child(charge(power, guard.minimum_charge, cx))
                    .child(note(result, cx)),
            )
            .child(
                surface(cx)
                    .py_1()
                    .child(setting(
                        "Lowest charge",
                        Some("Below it, this Mac can sleep.".into()),
                        cx,
                        limits,
                    ))
                    .child(switch_setting(
                        "Allow sleep in the low power mode",
                        Some(("Also with a power adapter.".into(), muted)),
                        guard.respects_low_power_mode,
                        cx,
                        |is_on, _, cx| {
                            change(cx, |settings| {
                                settings.guard.respects_low_power_mode = is_on
                            });
                        },
                    ))
                    .child(switch_setting(
                        "Stay awake only with a power adapter",
                        Some(("Without the adapter, this Mac can sleep.".into(), muted)),
                        guard.needs_adapter,
                        cx,
                        |is_on, _, cx| change(cx, |settings| settings.guard.needs_adapter = is_on),
                    )),
            )
    }
}

/// Describes the effect of the settings now.
fn describe_effect(awake: &Awake) -> String {
    if awake.rejection().is_some() && !awake.is_awake() {
        return "This Mac can sleep now, because macOS rejected the request to stay awake."
            .to_owned();
    }
    match awake.objection().map(describe_objection) {
        // The guard respects a session that the user started despite the limit.
        Some(reason) if awake.is_awake() => {
            format!("Your session keeps this Mac awake, although {reason}.")
        }
        Some(reason) => format!("This Mac can sleep now, because {reason}."),
        None => "Sessions and rules can keep this Mac awake now.".to_owned(),
    }
}

/// Shows the charge of the battery and the limit on one scale.
///
/// The progress bar of the library has no mark for a limit, and VoiceOver
/// announces it as the progress of a task.
fn charge(power: Power, limit: Option<u8>, cx: &App) -> Div {
    let source = match power.source {
        PowerSource::Adapter => "Power adapter",
        PowerSource::Battery => "Battery",
    };
    let mode = power.is_low_power_mode.then_some("low power mode");
    let state = mode.map_or(source.to_owned(), |mode| format!("{source}, {mode}"));
    let Some(charge) = power.charge else {
        return div()
            .child(text!("This Mac has no battery"))
            .child(note(state, cx));
    };
    let part = |percent: u8| relative(f32::from(percent.min(100)) / 100.);
    let mark: Hsla = cx.theme().foreground;
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .items_baseline()
                .gap_2()
                .child(
                    div()
                        .text_size(TITLE)
                        .line_height(relative(1.2))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .font_features(tabular_digits())
                        .child(text!(format!("{charge}%"))),
                )
                .child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(text!(state)),
                ),
        )
        .child(
            div()
                .id("charge")
                .role(Role::Meter)
                .aria_label("Charge of the battery")
                .aria_numeric_value(charge.into())
                .aria_min_numeric_value(0.)
                .aria_max_numeric_value(100.)
                .relative()
                .h(px(8.))
                .rounded_full()
                .bg(cx.theme().secondary_hover)
                .child(
                    div()
                        .h_full()
                        .w(part(charge))
                        .rounded_full()
                        .bg(cx.theme().muted_foreground),
                )
                .children(limit.map(|limit| {
                    div()
                        .absolute()
                        .top(px(-3.))
                        .left(part(limit))
                        .w(px(2.))
                        .h(px(14.))
                        .rounded_full()
                        .bg(mark)
                })),
        )
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::fixtures::FakeMac;

    #[gpui_kit::test]
    fn the_page_describes_the_real_state(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Settings::default()));
        let mac = FakeMac::new();
        let awake = cx.update(|cx| mac.awake(cx));
        let effect =
            |cx: &mut TestAppContext| awake.read_with(cx, |awake, _| describe_effect(awake));
        assert_eq!(
            effect(cx),
            "Sessions and rules can keep this Mac awake now."
        );

        mac.0.borrow_mut().power = Power {
            source: PowerSource::Battery,
            charge: Some(5),
            is_low_power_mode: false,
        };
        awake.update(cx, Awake::refresh);
        assert_eq!(
            effect(cx),
            "This Mac can sleep now, because the charge is below 20%."
        );

        awake.update(cx, |awake, cx| awake.start_for(None, cx));
        assert_eq!(
            effect(cx),
            "Your session keeps this Mac awake, although the charge is below 20%."
        );

        awake.update(cx, Awake::stop);
        mac.0.borrow_mut().rejects_requests = true;
        awake.update(cx, |awake, cx| awake.start_for(None, cx));
        assert_eq!(
            effect(cx),
            "This Mac can sleep now, because macOS rejected the request to stay awake."
        );
    }
}
