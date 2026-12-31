//! Renders the windows with synthetic data and saves the images.
//!
//! The example uses the headless renderer of GPUI, so it needs no permission to
//! record the screen. The images contain no data of this Mac.
//!
//! ```sh
//! cargo run --example screenshots --features fixtures -- docs/images
//! ```
//!
//! With `--all` after the directory, the example also renders the states that
//! the documentation does not show.

use std::{fs::File, io::BufWriter, path::Path, sync::Arc};

use anyhow::{Context as _, Result};
use gpui_kit::{
    AppContext as _, Context, HeadlessAppContext, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, Render, Size, Styled as _, Window,
    WindowAppearance, base::Root, component::ActiveTheme as _, point, px,
};
use image::{
    DynamicImage, RgbaImage,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};
use jiff::SignedDuration;
use yoake::{
    actions,
    assets::Assets,
    awake::{Awake, end_message},
    fixtures::{self, FakeMac},
    settings::Settings,
    theme,
    ui::{
        panel::{self, Panel},
        preferences::{self, Preferences, Tab},
        toast::{self, Toast},
    },
};
use yoake_core::{Afterwards, Power, PowerSource, Screen, Session, Unfinished, Until};

/// The radius that macOS gives to the corners of a window, in points.
const CORNER_RADIUS: f32 = 12.;

/// The state of the fake Mac and of the app in one picture.
#[derive(Clone)]
struct Scene {
    settings: Settings,
    mac: FakeMac,
    /// The work that the app could not finish before it ended.
    last_run: Option<Unfinished>,
    /// Changes the state after the start of the app.
    act: fn(&mut Awake, &FakeMac, &mut Context<Awake>),
    clicks: Vec<Point<Pixels>>,
}

impl Scene {
    /// Creates the state in which no rule is active.
    fn new() -> Self {
        let mac = FakeMac::new();
        mac.0.borrow_mut().apps.remove(0);
        Self {
            settings: fixtures::settings(),
            mac,
            last_run: None,
            act: |_, _, _| {},
            clicks: Vec::new(),
        }
    }

    fn act(mut self, act: fn(&mut Awake, &FakeMac, &mut Context<Awake>)) -> Self {
        self.act = act;
        self
    }

    fn click(mut self, x: f32, y: f32) -> Self {
        self.clicks.push(point(px(x), px(y)));
        self
    }
}

/// Starts a session for a command, some minutes ago.
fn wait_for_command(awake: &mut Awake, mac: &FakeMac, cx: &mut Context<Awake>) {
    let process = fixtures::processes()[3].clone();
    let name = process.title();
    awake.set_afterwards(Afterwards::Sleep, cx);
    awake.start(
        Until::ProcessEnds {
            id: process.id,
            name,
        },
        cx,
    );
    mac.advance(SignedDuration::from_mins(9));
    awake.refresh(cx);
}

/// Starts a session of two hours that is in its last part.
fn reach_the_morning(awake: &mut Awake, mac: &FakeMac, cx: &mut Context<Awake>) {
    awake.start_for(Some(120), cx);
    mac.advance(SignedDuration::from_mins(104));
    awake.refresh(cx);
}

struct Output<'a> {
    directory: &'a Path,
}

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let directory = arguments
        .next()
        .context("Pass the directory for the images")?;
    let output = Output {
        directory: Path::new(&directory),
    };
    output.panel("panel-night", Scene::new())?;
    output.panel("panel-dawn", Scene::new().act(wait_for_command))?;
    output.panel("panel-morning", Scene::new().act(reach_the_morning))?;
    output.settings("settings-general", Tab::General, Scene::new())?;
    output.settings("settings-rules", Tab::Rules, Scene::new())?;
    output.settings("settings-battery", Tab::Battery, Scene::new())?;
    output.settings("settings-history", Tab::History, Scene::new())?;
    if arguments.any(|argument| argument == "--all") {
        output.other_states()?;
    }
    Ok(())
}

impl Output<'_> {
    /// Renders the states that show problems of the layout.
    fn other_states(&self) -> Result<()> {
        self.panel(
            "other-start",
            Scene::new().act(|awake, _, cx| awake.start_for(Some(60), cx)),
        )?;
        let scene = Scene::new().act(|awake, mac, cx| {
            awake.start_for(Some(60), cx);
            mac.advance(SignedDuration::from_mins(15));
            awake.refresh(cx);
        });
        self.panel("other-quarter", scene)?;
        let scene = Scene::new().act(|awake, _, cx| awake.start_for(None, cx));
        self.panel("other-no-end", scene)?;
        let scene = Scene::new();
        scene.mac.0.borrow_mut().apps = fixtures::apps();
        self.panel("other-rule", scene)?;

        let now = fixtures::now().timestamp();
        let process = fixtures::processes().remove(4);
        for (name, until) in [
            (
                "other-continue-time",
                Until::Time(now + SignedDuration::from_mins(100)),
            ),
            (
                "other-continue-command",
                Until::ProcessEnds {
                    id: process.id,
                    name: "a-command with-a-long-name of-a-target".to_owned(),
                },
            ),
        ] {
            let mut scene = Scene::new();
            scene.last_run = Some(Unfinished {
                session: Some(Session {
                    until,
                    screen: Screen::MayTurnOff,
                    afterwards: Afterwards::Nothing,
                    started_at: now - SignedDuration::from_mins(20),
                    deadline: None,
                    sleeps: Vec::new(),
                }),
                rules: Vec::new(),
                seen_at: now,
            });
            self.panel(name, scene)?;
        }

        let mut scene = Scene::new();
        scene.settings = Settings::default();
        {
            let mut mac = scene.mac.0.borrow_mut();
            mac.processes.clear();
            mac.assertions.clear();
        }
        self.panel("other-empty", scene.clone())?;
        self.settings("other-empty-rules", Tab::Rules, scene.clone())?;
        let scene = scene.act(|awake, _, cx| awake.clear_history(cx));
        self.settings("other-empty-history", Tab::History, scene)?;

        let mut scene = Scene::new().click(170., 471.);
        {
            let mut mac = scene.mac.0.borrow_mut();
            for (index, process) in mac.processes.iter_mut().enumerate().skip(3) {
                process.folder = Some("/Users/mika/a-folder-with-a-very-long-name".into());
                process
                    .arguments
                    .push(format!("a-long-name-of-a-target-{index}"));
            }
            let mut program = mac.assertions[1].clone();
            program.process = 800;
            program.process_name = "A helper with a very long name of its process".to_owned();
            program.name = "Work that has a long description, because the author of the \
                            program wrote everything that the program does at the moment"
                .to_owned();
            mac.assertions.push(program);
        }
        scene.act = |awake, _, cx| {
            let app = yoake_core::App {
                identifier: "com.apple.FinalCut".to_owned(),
                name: "An app with a very long name that needs more than two lines".to_owned(),
            };
            awake.set_screen(Screen::StaysOn, cx);
            let process = fixtures::processes().remove(4);
            let name = format!("rsync {}", app.name);
            awake.start(
                Until::ProcessEnds {
                    id: process.id,
                    name,
                },
                cx,
            );
        };
        self.panel("other-long-names", scene)?;

        let mut scene = Scene::new();
        scene.settings.guard.needs_adapter = true;
        scene.mac.0.borrow_mut().apps = fixtures::apps();
        scene.mac.0.borrow_mut().power = Power {
            source: PowerSource::Battery,
            charge: Some(14),
            is_low_power_mode: true,
        };
        self.panel("other-objection", scene.clone())?;
        self.settings("other-battery", Tab::Battery, scene)?;

        let mut scene = Scene::new().act(|awake, _, cx| awake.start_for(None, cx));
        scene.mac.0.borrow_mut().apps = fixtures::apps();
        scene.mac.0.borrow_mut().power.source = PowerSource::Battery;
        scene.mac.0.borrow_mut().power.charge = Some(14);
        self.settings("other-exempt-battery", Tab::Battery, scene.clone())?;
        self.settings("other-exempt-rules", Tab::Rules, scene.clone())?;
        scene = Scene::new().act(|awake, _, cx| awake.start_for(Some(60), cx));
        scene.mac.0.borrow_mut().rejects_requests = true;
        self.panel("other-rejected", scene.clone())?;
        self.settings("other-rejected-battery", Tab::Battery, scene)?;
        let scene = Scene::new().act(|awake, mac, cx| {
            awake.start_for(Some(60), cx);
            mac.0.borrow_mut().rejects_requests = true;
            awake.set_screen(Screen::StaysOn, cx);
        });
        self.panel("other-rejected-displays", scene)?;
        self.messages()?;

        for (name, height) in [("other-low", 520.), ("other-very-low", 400.)] {
            let window = move |window: &mut Window, cx: &mut Context<Panel>| {
                let mut panel = Panel::new(window, cx);
                panel.max_height = px(height);
                panel
            };
            self.window(
                name,
                panel::SIZE,
                Scene::new().act(wait_for_command),
                true,
                window,
            )?;
        }

        for (name, clicks) in [
            ("other-new-rule", vec![(486., 76.)]),
            ("other-schedule", vec![(486., 76.), (440., 151.)]),
            ("other-command", vec![(486., 76.), (270., 151.)]),
            ("other-busy", vec![(486., 76.), (440., 179.)]),
        ] {
            let scene = clicks
                .into_iter()
                .fold(Scene::new(), |scene, (x, y)| scene.click(x, y));
            self.settings(name, Tab::Rules, scene)?;
        }
        let scene = Scene::new().click(476., 85.);
        self.settings("other-clear-history", Tab::History, scene)
    }

    /// Renders the longest messages.
    fn messages(&self) -> Result<()> {
        let mut scene = Scene::new();
        scene.mac.0.borrow_mut().apps = fixtures::apps();
        scene.mac.0.borrow_mut().rejects_requests = true;
        let rejected = |_: &mut Window, cx: &mut Context<Toast>| {
            let awake = Awake::shared(cx).read(cx);
            let error = awake.rejection().expect("macOS rejects the request");
            Toast::new(error.to_string(), false)
        };
        self.window(
            "other-message-rejected",
            toast::SIZE,
            scene,
            false,
            rejected,
        )?;
        scene = Scene::new();
        scene.mac.0.borrow_mut().apps = fixtures::apps();
        let ended = |_: &mut Window, cx: &mut Context<Toast>| {
            let record = fixtures::sessions().remove(0);
            Toast::new(end_message(Awake::shared(cx).read(cx), &record, cx), false)
        };
        self.window(
            "other-message-ended",
            toast::SIZE,
            scene.clone(),
            false,
            ended,
        )?;
        let countdown = |_: &mut Window, _: &mut Context<Toast>| {
            Toast::new("The work is done. This Mac sleeps in 15 s", true)
        };
        self.window("other-message-sleep", toast::SIZE, scene, false, countdown)
    }

    fn panel(&self, name: &str, scene: Scene) -> Result<()> {
        self.window(name, panel::SIZE, scene, true, Panel::new)
    }

    fn settings(&self, name: &str, tab: Tab, scene: Scene) -> Result<()> {
        self.window(name, preferences::SIZE, scene, false, move |window, cx| {
            let mut preferences = Preferences::new(window, cx);
            preferences.select(tab, cx);
            preferences
        })
    }

    /// Renders a window in both appearances.
    fn window<V: Render + 'static>(
        &self,
        name: &str,
        size: Size<Pixels>,
        scene: Scene,
        has_corners: bool,
        build: impl Fn(&mut Window, &mut Context<V>) -> V + Clone + 'static,
    ) -> Result<()> {
        for (suffix, appearance) in [
            ("dark", WindowAppearance::Dark),
            ("light", WindowAppearance::Light),
        ] {
            let name = format!("{name}-{suffix}");
            let image = render(appearance, size, &scene, build.clone())
                .with_context(|| format!("Failed to render {name}"))?;
            self.save(&name, image, has_corners)?;
        }
        Ok(())
    }

    fn save(&self, name: &str, mut image: RgbaImage, has_corners: bool) -> Result<()> {
        let image = if has_corners {
            round_corners(&mut image);
            DynamicImage::from(image)
        } else {
            // The window is opaque, so the image needs no transparency.
            DynamicImage::from(DynamicImage::from(image).into_rgb8())
        };
        let path = self.directory.join(format!("{name}.png"));
        let file = BufWriter::new(File::create(&path)?);
        image.write_with_encoder(PngEncoder::new_with_quality(
            file,
            CompressionType::Best,
            FilterType::Adaptive,
        ))?;
        println!("{}", path.display());
        Ok(())
    }
}

/// Opens a window, performs the clicks, and returns the image.
fn render<V: Render + 'static>(
    appearance: WindowAppearance,
    size: Size<Pixels>,
    scene: &Scene,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V,
) -> Result<RgbaImage> {
    let text_system = gpui_kit::platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(Assets), || {
        gpui_kit::platform::current_headless_renderer()
    });
    // Each picture starts with the same time.
    let mac = FakeMac::default();
    mac.0.replace(scene.mac.0.borrow().clone());
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        theme::apply(appearance, cx);
        cx.set_global(scene.settings.clone());
        cx.set_reduce_motion(true);
        actions::init(cx);
        let awake = mac.awake_after(scene.last_run.clone(), cx);
        awake.update(cx, |awake, cx| (scene.act)(awake, &mac, cx));
    });
    let window = cx.open_window(size, |window, cx| {
        let view = cx.new(|cx| build(window, cx));
        // The image has no windows behind the panel.
        let background = cx.theme().background;
        cx.new(|cx| Root::new(view, window, cx).bg(background))
    })?;
    cx.run_until_parked();
    // GPUI announces the appearance of a new window, which replaces the colors.
    cx.update(|cx| theme::apply(appearance, cx));
    for position in &scene.clicks {
        for event in click(*position) {
            cx.update_window(window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                window.dispatch_event(event, cx);
            })?;
            cx.run_until_parked();
        }
    }
    // The first drawing measures the content, and the second one has its size.
    for _ in 0..3 {
        cx.update_window(window.into(), |_, window, cx| {
            // A headless window does not report its new size.
            window.bounds_changed(cx);
            window.draw(cx).clear(cx);
        })?;
        cx.run_until_parked();
    }
    cx.capture_screenshot(window.into())
}

fn click(position: Point<Pixels>) -> [PlatformInput; 4] {
    let modifiers = Modifiers::default();
    let button = MouseButton::Left;
    let move_to = |position| {
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers,
        })
    };
    [
        move_to(position),
        PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers,
            click_count: 1,
            first_mouse: false,
        }),
        PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers,
            click_count: 1,
        }),
        move_to(point(px(1.), px(1.))),
    ]
}

/// Makes the corners transparent, as macOS does for the panel.
fn round_corners(image: &mut RgbaImage) {
    let (width, height) = (image.width() as f32, image.height() as f32);
    let radius = CORNER_RADIUS * width / f32::from(panel::SIZE.width);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let distance = |at: u32, length: f32| {
            let at = at as f32 + 0.5;
            (radius - at).max(at - (length - radius)).max(0.)
        };
        let outside = distance(x, width).hypot(distance(y, height)) - radius;
        let opacity = (0.5 - outside).clamp(0., 1.);
        pixel.0[3] = (f32::from(pixel.0[3]) * opacity) as u8;
    }
}
