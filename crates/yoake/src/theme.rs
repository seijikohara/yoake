//! The colors and the text sizes of the user interface.
//!
//! The name of the app means "dawn". The panel shows the sky from the night to
//! the morning, and everything below the sky has the quiet indigo of the hour
//! before the sunrise. The only bright color is the orange of the horizon. It
//! marks what keeps the Mac awake.
//!
//! The file `theme.json` contains the colors of the components.

use std::{rc::Rc, sync::Arc};

use gpui_kit::{
    App, Context, FontFeatures, Global, Hsla, Rems, Rgba, Subscription, Window, WindowAppearance,
    component::{ActiveTheme as _, Theme, ThemeConfig, ThemeMode, ThemeSet},
    rems,
};

/// The text size of titles.
pub const TITLE: Rems = rems(1.3125);
/// The text size of lists and controls.
pub const BODY: Rems = rems(0.8125);
/// The text size of secondary information.
pub const CAPTION: Rems = rems(0.71875);

const THEMES: &str = include_str!("../assets/theme.json");
/// The opacity of the panel in the menu bar.
const GLASS_OPACITY: f32 = 0.9;

/// The colors of the sky. They have the same values in both appearances.
///
/// `light` is 0 at night, 0.5 at dawn, and 1 in the morning.
pub mod sky {
    use gpui_kit::{Hsla, rgb};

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

/// The themes of the light and the dark appearance.
struct Themes {
    light: Rc<ThemeConfig>,
    dark: Rc<ThemeConfig>,
}

impl Global for Themes {}

/// Installs the colors that match the appearance of macOS.
///
/// Call the function once, after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    let (light, dark) = load();
    cx.set_global(Themes {
        light: Rc::new(light),
        dark: Rc::new(dark),
    });
    apply(cx.window_appearance(), cx);
}

/// Changes the colors to an appearance.
pub fn apply(appearance: WindowAppearance, cx: &mut App) {
    let themes = cx.global::<Themes>();
    let (light, dark) = (themes.light.clone(), themes.dark.clone());
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
    Theme::change(appearance, None, cx);
}

fn load() -> (ThemeConfig, ThemeConfig) {
    let set: ThemeSet = serde_json::from_str(THEMES).expect("the embedded themes are valid");
    let find = |mode| {
        set.themes
            .iter()
            .find(|theme| theme.mode == mode)
            .expect("the file contains both themes")
            .clone()
    };
    (find(ThemeMode::Light), find(ThemeMode::Dark))
}

/// Keeps the colors in step with the appearance of macOS. The root view of every
/// window needs a subscription, because macOS reports the change to each window.
pub fn follow_appearance<T: 'static>(window: &mut Window, cx: &mut Context<T>) -> Subscription {
    cx.observe_window_appearance(window, |_, window, cx| {
        let appearance = window.appearance();
        if ThemeMode::from(appearance) != cx.theme().mode {
            apply(appearance, cx);
        }
    })
}

/// Returns the background of the panel in the menu bar. The windows behind the
/// panel are visible through it.
pub fn glass(cx: &App) -> Hsla {
    cx.theme().background.opacity(GLASS_OPACITY)
}

/// Gives every digit the same width, so changing values do not shift.
pub fn tabular_digits() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_owned(), 1)]))
}

/// Returns the color between two colors. `part` is 0 at the first color.
pub fn mix(from: Hsla, to: Hsla, part: f32) -> Hsla {
    let (from, to) = (from.to_rgb(), to.to_rgb());
    let channel = |from: f32, to: f32| from + (to - from) * part.clamp(0., 1.);
    Rgba {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: channel(from.a, to.a),
    }
    .into()
}

#[cfg(test)]
pub(crate) mod tests {
    use gpui_kit::TestAppContext;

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

    #[gpui_kit::test]
    fn texts_and_controls_are_visible(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            init(cx);
            for appearance in [WindowAppearance::Light, WindowAppearance::Dark] {
                apply(appearance, cx);
                let theme = cx.theme();
                let window = theme.background;
                for (color, background, minimum) in [
                    (theme.foreground, window, MIN_TEXT_CONTRAST),
                    (theme.muted_foreground, window, MIN_TEXT_CONTRAST),
                    (
                        theme.muted_foreground,
                        window.blend(theme.group_box),
                        MIN_TEXT_CONTRAST,
                    ),
                    (theme.popover_foreground, theme.popover, MIN_TEXT_CONTRAST),
                    (
                        theme.secondary_foreground,
                        window.blend(theme.secondary_active),
                        MIN_TEXT_CONTRAST,
                    ),
                    (
                        theme.tab_foreground,
                        window.blend(theme.tab_bar_segmented),
                        MIN_TEXT_CONTRAST,
                    ),
                    (theme.danger, window, MIN_TEXT_CONTRAST),
                    (theme.danger_foreground, theme.danger, MIN_TEXT_CONTRAST),
                    (theme.primary, window, MIN_TEXT_CONTRAST),
                    (theme.primary_foreground, theme.primary, MIN_TEXT_CONTRAST),
                    (
                        theme.primary_foreground,
                        theme.primary_hover,
                        MIN_TEXT_CONTRAST,
                    ),
                    (
                        theme.primary_foreground,
                        theme.primary_active,
                        MIN_TEXT_CONTRAST,
                    ),
                    (theme.ring, window, MIN_CONTROL_CONTRAST),
                    (theme.input, window, MIN_CONTROL_CONTRAST),
                    (theme.switch, window, MIN_CONTROL_CONTRAST),
                    (
                        theme.switch,
                        window.blend(theme.group_box),
                        MIN_CONTROL_CONTRAST,
                    ),
                    (theme.switch_thumb, theme.switch, MIN_CONTROL_CONTRAST),
                    (theme.switch_thumb, theme.primary, MIN_CONTROL_CONTRAST),
                ] {
                    let contrast = contrast(color, background);
                    assert!(
                        contrast >= minimum,
                        "{appearance:?}: {color} on {background}: {contrast}"
                    );
                }
            }
        });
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
