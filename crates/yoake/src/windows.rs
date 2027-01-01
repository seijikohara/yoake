//! Opens the windows of the app.

use std::time::Duration;

use gpui_kit::{
    ActivationPolicy, AnyWindowHandle, App, AppContext as _, Bounds, Context, DisplayId, Entity,
    Global, Pixels, Render, Size, TitlebarOptions, WeakEntity, Window, WindowBounds, WindowHandle,
    WindowOptions, point, px, size,
};
use yoake_macos::{free_closed_windows, pointer_display};

use crate::ui::preferences::Preferences;

/// The size of a display that macOS does not report.
const UNKNOWN_DISPLAY: Size<Pixels> = size(px(1_440.), px(900.));

/// The time that macOS needs to remove a closed window from the display.
const CLOSE_TIME: Duration = Duration::from_millis(60);

/// Returns the display that contains the pointer.
pub fn display_with_pointer(cx: &App) -> Option<DisplayId> {
    display(pointer_display()?, cx)
}

/// Returns the display with an identifier of Core Graphics.
pub fn display(id: u32, cx: &App) -> Option<DisplayId> {
    cx.displays()
        .into_iter()
        .map(|display| display.id())
        .find(|display| u64::from(*display) == u64::from(id))
}

/// Returns the size of a display, or of the main display.
pub fn display_size(id: Option<DisplayId>, cx: &App) -> Size<Pixels> {
    cx.displays()
        .into_iter()
        .find(|display| Some(display.id()) == id)
        .or_else(|| cx.primary_display())
        .map_or(UNKNOWN_DISPLAY, |display| display.bounds().size)
}

/// The latest window with a view of this type.
struct Single<V: 'static> {
    window: AnyWindowHandle,
    view: WeakEntity<V>,
}

impl<V> Global for Single<V> {}

/// Returns the open window that [`show_single`] created for this type of view.
pub fn find<V: 'static>(cx: &App) -> Option<(AnyWindowHandle, Entity<V>)> {
    let single = cx.try_global::<Single<V>>()?;
    let view = single.view.upgrade()?;
    let window = single.window;
    cx.windows()
        .iter()
        .any(|open| open.window_id() == window.window_id())
        .then_some((window, view))
}

/// Opens a window of a fixed size, or shows the existing window of this type.
pub fn show_single<V: Render + 'static>(
    title: &'static str,
    content: Size<Pixels>,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) {
    if let Some((window, _)) = find::<V>(cx) {
        cx.activate(true);
        let result = window.update(cx, |_, window, _| window.activate_window());
        if let Err(error) = result {
            log::warn!("Cannot show the window: {error}");
        }
        return;
    }
    let display_id = display_with_pointer(cx);
    let available = display_size(display_id, cx);
    let origin = point(
        (available.width - content.width) / 2.,
        (available.height - content.height) / 3.,
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, content))),
        display_id,
        is_resizable: false,
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..TitlebarOptions::default()
        }),
        ..WindowOptions::default()
    };
    // An app without a Dock icon has no menu bar and is not in the app switcher.
    cx.default_global::<Opening>().0 += 1;
    update_activation_policy(cx);
    let window = gpui_kit::open_window(options, cx, |window, cx| {
        let view = cx.new(|cx| build(window, cx));
        cx.set_global(Single {
            window: window.window_handle(),
            view: view.downgrade(),
        });
        view
    });
    cx.spawn(async move |cx| {
        let result = window.await;
        cx.update(|cx| {
            cx.default_global::<Opening>().0 -= 1;
            match result {
                Ok(_) => cx.activate(true),
                Err(error) => {
                    log::error!("Cannot open a window: {error}");
                    update_activation_policy(cx);
                }
            }
        });
    })
    .detach();
}

/// The number of windows with a title bar that the framework creates now.
#[derive(Default)]
struct Opening(usize);

impl Global for Opening {}

/// Shows the app in the Dock only while it has a normal window, and frees the
/// memory of closed windows.
pub fn follow_open_windows(cx: &mut App) {
    free_closed_windows();
    update_activation_policy(cx);
    cx.on_window_closed(|cx, _| {
        cx.spawn(async move |cx| {
            // The app loses the keyboard focus with the change. AppKit frees a
            // window only if the window has the focus until its end.
            cx.background_executor().timer(CLOSE_TIME).await;
            cx.update(update_activation_policy);
        })
        .detach();
    })
    .detach();
}

/// Returns whether the app has or opens a window with a title bar. The panel and
/// a message are not such windows.
pub fn has_normal_window(cx: &App) -> bool {
    let is_opening = cx.try_global::<Opening>().is_some_and(|count| count.0 > 0);
    is_opening || find::<Preferences>(cx).is_some()
}

fn update_activation_policy(cx: &mut App) {
    cx.set_activation_policy(if has_normal_window(cx) {
        ActivationPolicy::Regular
    } else {
        ActivationPolicy::Accessory
    });
}

/// Closes a window. The window can already be closed.
///
/// The window closes after the current update. The framework rejects the change of a
/// window during its own update, for example while one of its buttons handles a click.
pub fn close<V: 'static>(window: WindowHandle<V>, cx: &mut App) {
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, _| window.remove_window());
    });
}
