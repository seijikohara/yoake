//! Colors of the user interface.
//!
//! The name of the app means "dawn". The panel shows the sky from the night to
//! the morning, and everything below the sky has the quiet indigo of the hour
//! before the sunrise. The only bright color is the orange of the horizon. It
//! marks what keeps the Mac awake.

use gpui::{App, Context, FontFeatures, Global, Hsla, Subscription, Window, WindowAppearance, rgb};

/// The colors of the sky. They have the same values in both appearances.
///
/// `light` is 0 at night, 0.5 at dawn, and 1 in the morning.
pub mod sky {
    use gpui::{Hsla, rgb};

    use super::mix;

    /// The heights of the colors. 0 is the upper edge, and 1 is the horizon. The
    /// upper part changes slowly, so white text is readable on it.
    const HEIGHTS: [f32; 4] = [0., 0.6, 0.82, 1.];

    /// The colors at night, at dawn, and in the morning, from the upper edge to
    /// the horizon. The horizon at dawn has the traditional color akebono.
    const SKIES: [[u32; 4]; 3] = [
        [0x12_17_33, 0x1E_24_4C, 0x29_2F_61, 0x3A_40_78],
        [0x23_2A_5C, 0x6A_47_80, 0xBE_66_7D, 0xF1_90_72],
        [0x2F_5A_A3, 0x54_7F_BE, 0xBF_A8_C4, 0xFC_D0_A0],
    ];

    /// Returns the heights and the colors of the sky.
    pub fn colors(light: f32) -> [(f32, Hsla); 4] {
        let [night, dawn, morning] = SKIES;
        let (from, to, part) = if light < 0.5 {
            (night, dawn, light * 2.)
        } else {
            (dawn, morning, light * 2. - 1.)
        };
        std::array::from_fn(|index| {
            let color = mix(rgb(from[index]).into(), rgb(to[index]).into(), part);
            (HEIGHTS[index], color)
        })
    }

    /// The color of the night, for the background of the buttons in the sky.
    pub fn night() -> Hsla {
        rgb(SKIES[0][0]).into()
    }

    /// The sun, the moon, the stars, and the mist.
    pub fn sun() -> Hsla {
        rgb(0xFF_E9_C4).into()
    }
}

/// The colors of one appearance.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// The background of windows.
    pub panel: Hsla,
    /// The background of the panel in the menu bar. The windows behind it are
    /// visible through it.
    pub glass: Hsla,
    /// The background of groups on a window.
    pub raised: Hsla,
    /// The background of controls.
    pub control: Hsla,
    /// The background of a control below the pointer.
    pub control_hover: Hsla,
    /// The background of a row below the pointer.
    pub hover: Hsla,
    /// The background of tooltips and messages.
    pub floating: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    /// Marks what keeps the Mac awake, and the most important button.
    pub accent: Hsla,
    /// The text on the accent color.
    pub on_accent: Hsla,
    pub focus_ring: Hsla,
    pub critical: Hsla,
    pub shadow: Hsla,
}

impl Global for Theme {}

impl Theme {
    /// Returns the theme that matches the appearance of macOS.
    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::light(),
        }
    }

    pub fn dark() -> Self {
        Self {
            panel: color(0x1A_1D_30),
            glass: color(0x1A_1D_30).opacity(0.9),
            raised: color(0xE6_E8_FA).opacity(0.05),
            control: color(0xE6_E8_FA).opacity(0.1),
            control_hover: color(0xE6_E8_FA).opacity(0.17),
            hover: color(0xE6_E8_FA).opacity(0.08),
            floating: color(0x2A_2E_48),
            border: color(0xE6_E8_FA).opacity(0.1),
            text: color(0xEE_EF_F8),
            text_muted: color(0xA6_AA_C6),
            accent: color(0xF1_90_72),
            on_accent: color(0x27_13_10),
            focus_ring: color(0xF7_B3_9D),
            critical: color(0xF5_84_7C),
            shadow: gpui::black().opacity(0.45),
        }
    }

    pub fn light() -> Self {
        Self {
            panel: color(0xF5_F6_FB),
            glass: color(0xF5_F6_FB).opacity(0.9),
            raised: color(0xFF_FF_FF).opacity(0.75),
            control: color(0x1D_22_44).opacity(0.07),
            control_hover: color(0x1D_22_44).opacity(0.13),
            hover: color(0x1D_22_44).opacity(0.05),
            floating: color(0xFF_FF_FF),
            border: color(0x1D_22_44).opacity(0.1),
            text: color(0x1D_22_44),
            text_muted: color(0x59_5F_80),
            accent: color(0xB8_44_25),
            on_accent: color(0xFF_FF_FF),
            focus_ring: color(0xC9_5A_3C),
            critical: color(0xBD_26_2C),
            shadow: color(0x1D_22_44).opacity(0.22),
        }
    }
}

/// Access to the current theme.
pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}

/// Keeps the theme in step with the appearance of macOS. The root view of every
/// window needs a subscription, because macOS reports the change to each window.
pub fn follow_appearance<T: 'static>(window: &mut Window, cx: &mut Context<T>) -> Subscription {
    cx.observe_window_appearance(window, |_, window, cx| {
        let theme = Theme::for_appearance(window.appearance());
        if *cx.theme() != theme {
            cx.set_global(theme);
            cx.refresh_windows();
        }
    })
}

/// Gives every digit the same width, so changing values do not shift.
pub fn tabular_digits() -> FontFeatures {
    FontFeatures(std::sync::Arc::new(vec![("tnum".to_owned(), 1)]))
}

/// Returns the color between two colors. `part` is 0 at the first color.
pub fn mix(from: Hsla, to: Hsla, part: f32) -> Hsla {
    let (from, to) = (from.to_rgb(), to.to_rgb());
    let channel = |from: f32, to: f32| from + (to - from) * part.clamp(0., 1.);
    gpui::Rgba {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: channel(from.a, to.a),
    }
    .into()
}

fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

#[cfg(test)]
pub(crate) mod tests {
    use gpui::Rgba;

    use super::*;

    /// The contrast that WCAG 2 requires for small text.
    pub(crate) const MIN_TEXT_CONTRAST: f32 = 4.5;
    /// The contrast that WCAG 2 requires for large text and controls.
    const MIN_CONTROL_CONTRAST: f32 = 3.;

    fn luminance(color: Hsla) -> f32 {
        let Rgba { r, g, b, .. } = color.into();
        let [r, g, b] = [r, g, b].map(|channel| {
            if channel <= 0.040_45 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    pub(crate) fn contrast(a: Hsla, b: Hsla) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn texts_and_controls_are_visible() {
        for theme in [Theme::dark(), Theme::light()] {
            for (color, background, minimum) in [
                (theme.text, theme.panel, MIN_TEXT_CONTRAST),
                (theme.text_muted, theme.panel, MIN_TEXT_CONTRAST),
                (theme.text_muted, theme.floating, MIN_TEXT_CONTRAST),
                (theme.critical, theme.panel, MIN_TEXT_CONTRAST),
                (theme.accent, theme.panel, MIN_TEXT_CONTRAST),
                (theme.on_accent, theme.accent, MIN_TEXT_CONTRAST),
                (theme.focus_ring, theme.panel, MIN_CONTROL_CONTRAST),
            ] {
                let contrast = contrast(color, background);
                assert!(contrast >= minimum, "{color} on {background}: {contrast}");
            }
        }
    }

    #[test]
    fn the_sky_becomes_brighter() {
        for steps in [(0., 0.5), (0.5, 1.)] {
            let (before, after) = (sky::colors(steps.0), sky::colors(steps.1));
            for ((_, before), (_, after)) in before.into_iter().zip(after) {
                assert!(luminance(before) < luminance(after), "{steps:?}");
            }
        }
    }
}
