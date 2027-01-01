//! The panel below the icon in the menu bar.
//!
//! The panel behaves like a menu. It gets the keyboard focus, but the app of the
//! user stays active. It closes when the user clicks somewhere else.

use std::time::{Duration, Instant};

use gpui_kit::{
    App, AppContext as _, Bounds, Context, Global, Pixels, Render, Size, Styled as _, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, base::Root,
    point, px, size, transparent_black,
};
use yoake_macos::{ItemPosition, NativeWindow};

use crate::windows::{display, display_size};

/// The distance to the menu bar and to the edges of the display.
const MARGIN: Pixels = px(6.);
/// A click on the icon also takes the focus away from an open panel, which
/// closes the panel. The same click must not open it again.
const CLICK_TIME: Duration = Duration::from_millis(250);

/// The state of the panel, and the time when the last one closed.
#[derive(Default)]
struct Popover {
    state: State,
    closed_at: Option<Instant>,
}

impl Global for Popover {}

#[derive(Default)]
enum State {
    #[default]
    Closed,
    /// The framework creates the window after the current update.
    Opening,
    Open(WindowHandle<Root>),
}

/// Opens the panel below the icon, or closes it if it is open.
///
/// `initial_size` is the size before the first measurement of the content. See
/// [`fit_to_content`].
pub fn toggle<V: Render + 'static>(
    position: ItemPosition,
    initial_size: Size<Pixels>,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) {
    let closed_at = cx.default_global::<Popover>().closed_at.take();
    let has_closed_now = closed_at.is_some_and(|time| time.elapsed() < CLICK_TIME);
    if !close(cx) && !has_closed_now {
        open(position, initial_size, cx, build);
    }
}

/// Opens the panel below the icon. An open panel stays, for example after another
/// start of the app.
pub fn open<V: Render + 'static>(
    position: ItemPosition,
    initial_size: Size<Pixels>,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) {
    let popover = cx.default_global::<Popover>();
    if !matches!(popover.state, State::Closed) {
        return;
    }
    popover.state = State::Opening;
    let display_id = display(position.display, cx);
    let available = display_size(display_id, cx);
    let left = px(position.x as f32) - initial_size.width / 2.;
    let origin = point(
        left.min(available.width - initial_size.width - MARGIN)
            .max(MARGIN),
        px(position.y as f32) + MARGIN,
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, initial_size))),
        titlebar: None,
        kind: WindowKind::PopUp,
        display_id,
        is_movable: false,
        is_resizable: false,
        window_background: WindowBackgroundAppearance::Blurred,
        ..WindowOptions::default()
    };
    let window = cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| build(window, cx));
        cx.new(|cx| {
            cx.observe_window_activation(window, |_, window, cx| {
                if !window.is_window_active() {
                    close(cx);
                }
            })
            .detach();
            // The panel has its own translucent background.
            Root::new(view, window, cx).bg(transparent_black())
        })
    });
    cx.spawn(async move |cx| {
        let result = window.await;
        cx.update(|cx| {
            let state = &mut cx.default_global::<Popover>().state;
            let is_opening = matches!(state, State::Opening);
            match result {
                Ok(window) if is_opening => *state = State::Open(window),
                // The panel closed before its window existed.
                Ok(window) => crate::windows::close(window, cx),
                Err(error) => {
                    if is_opening {
                        *state = State::Closed;
                    }
                    log::error!("Cannot open the panel: {error}");
                }
            }
        });
    })
    .detach();
}

/// Closes the panel. Returns whether it was open.
pub fn close(cx: &mut App) -> bool {
    let popover = cx.default_global::<Popover>();
    let state = std::mem::take(&mut popover.state);
    if matches!(state, State::Closed) {
        return false;
    }
    popover.closed_at = Some(Instant::now());
    if let State::Open(window) = state {
        crate::windows::close(window, cx);
    }
    true
}

/// Returns the largest height of the panel on its display.
pub fn max_height(window: &Window, cx: &App) -> Pixels {
    let height = window.display(cx).map_or_else(
        || display_size(None, cx).height,
        |display| display.visible_bounds().size.height,
    );
    height - MARGIN * 2.
}

/// Gives the window the height of its content. The upper edge stays in place.
///
/// Call the function with the height that the content needs, for example from
/// `on_children_prepainted`.
pub fn fit_to_content(height: Pixels, window: &mut Window, cx: &mut App) {
    let height = height.ceil();
    if window.viewport_size().height == height {
        return;
    }
    // A headless window has no native window. The size changes directly.
    let Some(native) = NativeWindow::new(window) else {
        let width = window.viewport_size().width;
        window.resize(size(width, height));
        return;
    };
    // AppKit reports the new size immediately, so the framework must not update
    // the app during the change.
    cx.spawn(async move |_| native.set_height(f64::from(height)))
        .detach();
}
