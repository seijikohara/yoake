//! The sky at the top of the panel.
//!
//! The lower edge is the horizon, so the rest of the panel is the land. The sun
//! rises behind bands of mist, which Japanese prints use between two places or
//! two times.

use std::f32::consts::TAU;

use gpui_kit::{
    Bounds, Canvas, Hsla, PathBuilder, Pixels, Point, Styled as _, Window, canvas, fill,
    linear_color_stop, linear_gradient, point, px, size,
};

use crate::theme::{mix, sky};

/// The height of the sky. The layout of the drawing depends on it.
pub const HEIGHT: Pixels = px(156.);

/// The light of the first moment of a session. The sun is already at the horizon.
const FIRST_LIGHT: f32 = 0.22;
/// The light of a session without a planned end.
const DAWN: f32 = 0.5;

/// The distance of the sun and the moon to the right edge.
const SUN_RIGHT: f32 = 66.;
const SUN_RADIUS: f32 = 21.;
/// The radius of the light around the sun.
const GLOW_RADIUS: f32 = 38.;
/// The number of circles in the glow. More circles have no visible effect.
const GLOW_STEPS: u8 = 17;
/// The opacity of one circle in the glow.
const GLOW_OPACITY: f32 = 0.024;
/// The way of the sun between the horizon and its highest position. The glow
/// stays below the text.
const SUN_WAY: f32 = 56.;
/// The distance of the sun below the horizon before a session starts.
const SUNKEN: f32 = 40.;

/// The stars, with the distances to the left and to the upper edge, the radius,
/// and the brightness.
const STARS: [(f32, f32, f32, f32); 17] = [
    (24., 96., 0.8, 0.6),
    (52., 107., 0.6, 0.4),
    (83., 88., 1.1, 0.8),
    (112., 148., 0.7, 0.4),
    (141., 104., 0.6, 0.5),
    (196., 129., 0.9, 0.6),
    (187., 82., 0.7, 0.5),
    (216., 108., 1.2, 0.9),
    (238., 71., 0.6, 0.5),
    (247., 24., 0.9, 0.7),
    (258., 133., 0.7, 0.4),
    (281., 98., 0.8, 0.6),
    (301., 14., 0.7, 0.6),
    (306., 122., 1., 0.7),
    (318., 78., 1.1, 0.8),
    (327., 38., 0.6, 0.5),
    (329., 104., 0.6, 0.4),
];

/// The bands of mist, with the distance of the left end to the right edge, the
/// distance to the lower edge, the length, and the thickness.
const MIST: [(f32, f32, f32, f32); 4] = [
    (124., 27., 78., 5.),
    (92., 19., 120., 6.),
    (148., 10., 96., 5.),
    (36., 10., 60., 5.),
];

/// What the sky shows. The library has no picture that changes with a session.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sky {
    Night,
    /// A session or a rule keeps the Mac awake. `progress` is the elapsed part of
    /// a session with a planned end.
    Awake {
        progress: Option<f32>,
    },
}

impl Sky {
    /// Returns the light of the sky, from 0 at night to 1 in the morning.
    pub fn light(self) -> f32 {
        match self {
            Self::Night => 0.,
            Self::Awake { progress: None } => DAWN,
            Self::Awake {
                progress: Some(progress),
            } => FIRST_LIGHT + (1. - FIRST_LIGHT) * progress,
        }
    }

    /// Returns the height of the center of the sun above the horizon.
    fn altitude(self) -> f32 {
        match self {
            Self::Night => -SUNKEN,
            Self::Awake { progress } => SUN_WAY * progress.unwrap_or(DAWN),
        }
    }

    /// Creates the element that draws the sky. `rise` is the finished part of the
    /// sunrise after the start of a session.
    pub fn element(self, rise: f32) -> Canvas<()> {
        let between = |from: f32, to: f32| from + (to - from) * rise;
        let light = between(Self::Night.light(), self.light());
        let altitude = between(Self::Night.altitude(), self.altitude());
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| paint(light, altitude, bounds, window),
        )
        .absolute()
        .size_full()
    }
}

fn paint(light: f32, altitude: f32, bounds: Bounds<Pixels>, window: &mut Window) {
    paint_air(light, bounds, window);
    let right = bounds.right() - px(SUN_RIGHT);
    // The stars and the moon disappear at dawn.
    let night = (1. - light / DAWN).max(0.);
    if night > 0. {
        for (x, y, radius, brightness) in STARS {
            let center = bounds.origin + point(px(x), px(y));
            let color = sky::sun().opacity(brightness * night);
            paint_circle(center, radius, color, window);
        }
        paint_moon(
            point(right + px(18.), bounds.top() + px(44.)),
            night,
            window,
        );
    }

    let sun = point(right, bounds.bottom() - px(altitude));
    for step in 0..GLOW_STEPS {
        let part = f32::from(step) / f32::from(GLOW_STEPS);
        let radius = GLOW_RADIUS + (SUN_RADIUS - GLOW_RADIUS) * part;
        paint_circle(sun, radius, sky::sun().opacity(GLOW_OPACITY), window);
    }
    paint_circle(sun, SUN_RADIUS, sky::sun(), window);

    let [.., (_, air), _] = sky::colors(light);
    let mist = mix(air, sky::sun(), 0.12 + 0.4 * light);
    for (right, bottom, length, thickness) in MIST {
        let origin = point(bounds.right() - px(right), bounds.bottom() - px(bottom));
        let area = Bounds::new(origin, size(px(length), px(thickness)));
        window.paint_quad(fill(area, mist.opacity(0.85)).corner_radii(px(thickness / 2.)));
    }
}

/// Paints the colors of the air as bands with a gradient.
fn paint_air(light: f32, bounds: Bounds<Pixels>, window: &mut Window) {
    for [(from, upper), (to, lower)] in sky::colors(light).array_windows() {
        let edge = |height: f32| bounds.top() + bounds.size.height * height;
        let band = Bounds::from_corners(
            point(bounds.left(), edge(*from)),
            point(bounds.right(), edge(*to)),
        );
        let gradient = linear_gradient(
            180.,
            linear_color_stop(*upper, 0.),
            linear_color_stop(*lower, 1.),
        );
        window.paint_quad(fill(band, gradient));
    }
}

fn paint_circle(center: Point<Pixels>, radius: f32, color: Hsla, window: &mut Window) {
    let radius = px(radius);
    let area = Bounds::centered_at(center, size(radius * 2., radius * 2.));
    window.paint_quad(fill(area, color).corner_radii(radius));
}

/// Paints a narrow crescent that is open to the upper right.
fn paint_moon(center: Point<Pixels>, opacity: f32, window: &mut Window) {
    const RADIUS: f32 = 13.;
    /// The radius of the shadow that cuts the crescent out of the circle.
    const SHADOW_RADIUS: f32 = 13.5;
    /// The directions of the two ends of the crescent, as parts of a turn.
    const ENDS: (f32, f32) = (0.71, 0.07);
    let at = |turn: f32| {
        let angle = turn * TAU;
        center + point(px(RADIUS * angle.cos()), px(RADIUS * angle.sin()))
    };
    let radii = |radius: f32| point(px(radius), px(radius));
    let mut path = PathBuilder::fill();
    path.move_to(at(ENDS.0));
    path.arc_to(radii(RADIUS), px(0.), true, false, at(ENDS.1));
    path.arc_to(radii(SHADOW_RADIUS), px(0.), false, true, at(ENDS.0));
    path.close();
    match path.build() {
        Ok(path) => window.paint_path(path, sky::sun().opacity(opacity)),
        Err(error) => log::error!("Cannot draw the moon: {error}"),
    }
}
