//! The panel below the icon in the menu bar.
//!
//! The panel behaves like a menu. It gets the keyboard focus, but the app of the
//! user stays active. It closes when the user clicks somewhere else.

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, Bounds, Context, Global, Pixels, Render, Size, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, point, px,
    size,
};
use yoake_macos::{ItemPosition, NativeWindow};

use crate::windows::{display, display_size};

/// The distance to the menu bar and to the edges of the display.
const MARGIN: Pixels = px(6.);
/// A click on the icon also takes the focus away from an open panel, which
/// closes the panel. The same click must not open it again.
const CLICK_TIME: Duration = Duration::from_millis(250);

/// The panel that is open, and the time when the last one closed.
struct Popover<V: 'static> {
    window: Option<WindowHandle<V>>,
    closed_at: Option<Instant>,
}

impl<V> Global for Popover<V> {}

impl<V> Default for Popover<V> {
    fn default() -> Self {
        Self {
            window: None,
            closed_at: None,
        }
    }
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
    let popover = cx.default_global::<Popover<V>>();
    let has_closed_now = popover
        .closed_at
        .take()
        .is_some_and(|time| time.elapsed() < CLICK_TIME);
    if popover.window.is_some() {
        close::<V>(cx);
    } else if !has_closed_now {
        open(position, initial_size, cx, build);
    }
}

/// Opens the panel below the icon.
pub fn open<V: Render + 'static>(
    position: ItemPosition,
    initial_size: Size<Pixels>,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) {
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
        cx.new(|cx| {
            cx.observe_window_activation(window, |_, window, cx| {
                if !window.is_window_active() {
                    cx.defer(|cx| {
                        close::<V>(cx);
                    });
                }
            })
            .detach();
            build(window, cx)
        })
    });
    cx.spawn(async move |cx| match window.await {
        Ok(window) => cx.update(|cx| cx.default_global::<Popover<V>>().window = Some(window)),
        Err(error) => log::error!("Cannot open the panel: {error}"),
    })
    .detach();
}

/// Closes the panel. Returns whether it was open.
pub fn close<V: 'static>(cx: &mut App) -> bool {
    let popover = cx.default_global::<Popover<V>>();
    let Some(window) = popover.window.take() else {
        return false;
    };
    popover.closed_at = Some(Instant::now());
    crate::windows::close(window, cx);
    true
}

/// Returns the panel while it is open.
pub fn window<V: 'static>(cx: &App) -> Option<WindowHandle<V>> {
    cx.try_global::<Popover<V>>()?.window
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
