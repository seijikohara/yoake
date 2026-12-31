//! A short message at the lower edge of the display.

use std::{fmt::Display, time::Duration};

use gpui_kit::{
    App, Bounds, Context, Global, Render, SharedString, Window, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, component::ActiveTheme as _, div, point,
    prelude::*, px, size,
};
use jiff::{SignedDuration, Timestamp};
use yoake_macos::NativeWindow;

use crate::{
    awake::{Awake, SLEEP_DELAY},
    theme::BODY,
    ui::components::button,
    windows,
};

pub const SIZE: gpui_kit::Size<gpui_kit::Pixels> = size(px(560.), px(64.));
/// The number of lines that fit into the height.
const MESSAGE_LINES: usize = 2;
/// The distance to the lower edge of the display.
const MARGIN: gpui_kit::Pixels = px(110.);
const DURATION: Duration = Duration::from_secs(4);
/// The user needs more time to read an error.
const ERROR_DURATION: Duration = Duration::from_secs(8);

/// The current message.
#[derive(Default)]
struct Current {
    window: Option<WindowHandle<Toast>>,
    /// The number of messages that disappeared. A window that opens after the
    /// end of its message must close again.
    generation: usize,
    /// Whether the message announces the sleep.
    is_countdown: bool,
    /// The latest message that arrived while [`Self::is_countdown`] was true.
    waiting: Option<Waiting>,
}

/// A message that must not hide the announcement of the sleep.
struct Waiting {
    toast: Toast,
    duration: Duration,
    since: Timestamp,
}

impl Waiting {
    /// Returns whether the message is older than a countdown. The Mac then slept,
    /// and the message describes an earlier state.
    fn is_outdated(&self, now: Timestamp) -> bool {
        SignedDuration::try_from(SLEEP_DELAY)
            .is_ok_and(|limit| now.duration_since(self.since) > limit)
    }
}

impl Global for Current {}

/// A message in a window of its own. The library shows its notifications only
/// inside a window, and a message of Yoake also appears without an open window.
pub struct Toast {
    message: SharedString,
    /// Whether the message has a button that cancels the sleep.
    can_cancel_sleep: bool,
}

/// Shows a message for some seconds. While a message announces the sleep, the new
/// one waits until the user cancels the sleep or closes the announcement.
pub fn show(message: impl Into<SharedString>, cx: &mut App) {
    open(Toast::new(message, false), DURATION, cx);
}

/// Shows why a command failed.
pub fn show_error(error: &(impl Display + ?Sized), cx: &mut App) {
    log::error!("{error}");
    open(Toast::new(error.to_string(), false), ERROR_DURATION, cx);
}

/// Announces that the Mac sleeps soon. The user can cancel the sleep.
pub fn show_sleep_countdown(cx: &mut App) {
    let message = format!(
        "The work is done. This Mac sleeps in {} s",
        SLEEP_DELAY.as_secs()
    );
    open(Toast::new(message, true), SLEEP_DELAY, cx);
}

/// Removes the message that announces the sleep, and shows the message that
/// waited for it. Another message stays.
pub fn dismiss_sleep_countdown(cx: &mut App) {
    let current = cx.default_global::<Current>();
    if !current.is_countdown {
        return;
    }
    let waiting = current.waiting.take();
    dismiss(cx);
    if let Some(waiting) = waiting.filter(|waiting| !waiting.is_outdated(Timestamp::now())) {
        open(waiting.toast, waiting.duration, cx);
    }
}

/// Removes the message, and the message that waits for its end.
fn dismiss(cx: &mut App) {
    let current = cx.default_global::<Current>();
    current.generation += 1;
    current.is_countdown = false;
    current.waiting = None;
    if let Some(window) = current.window.take() {
        windows::close(window, cx);
    }
}

fn open(toast: Toast, duration: Duration, cx: &mut App) {
    let current = cx.default_global::<Current>();
    if current.is_countdown {
        current.waiting = Some(Waiting {
            toast,
            duration,
            since: Timestamp::now(),
        });
        return;
    }
    dismiss(cx);
    let current = cx.default_global::<Current>();
    current.is_countdown = toast.can_cancel_sleep;
    let generation = current.generation;
    let display_id = windows::display_with_pointer(cx);
    let display = windows::display_size(display_id, cx);
    let origin = point(
        (display.width - SIZE.width) / 2.,
        display.height - SIZE.height - MARGIN,
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, SIZE))),
        titlebar: None,
        kind: WindowKind::PopUp,
        display_id,
        is_movable: false,
        show: false,
        focus: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    };
    let window = cx.open_window(options, |_, cx| cx.new(|_| toast));
    cx.spawn(async move |cx| {
        let window = match window.await {
            Ok(window) => window,
            Err(error) => {
                log::error!("Cannot show a message: {error}");
                cx.update(|cx| {
                    let current = cx.default_global::<Current>();
                    // An invisible countdown must not hold the next message back.
                    current.is_countdown &= current.generation != generation;
                });
                return;
            }
        };
        let is_current = cx.update(|cx| {
            let current = cx.default_global::<Current>();
            if current.generation != generation {
                windows::close(window, cx);
                return false;
            }
            current.window = Some(window);
            true
        });
        if !is_current {
            return;
        }
        let native = window.update(cx, |_, window, _| NativeWindow::new(window));
        if let Ok(Some(native)) = native {
            native.float_above_windows();
        }
        cx.background_executor().timer(duration).await;
        cx.update(|cx| {
            if cx.default_global::<Current>().generation == generation {
                dismiss(cx);
            }
        });
    })
    .detach();
}

impl Toast {
    pub fn new(message: impl Into<SharedString>, can_cancel_sleep: bool) -> Self {
        Self {
            message: message.into(),
            can_cancel_sleep,
        }
    }

    #[cfg(test)]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl Render for Toast {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stay_awake =
            button("cancel-sleep", "Stay awake")
                .outline()
                .on_click(|_, window, cx| {
                    Awake::shared(cx).update(cx, Awake::cancel_sleep);
                    window.remove_window();
                });
        let theme = cx.theme();
        div()
            .id("toast")
            .role(gpui_kit::Role::Status)
            .aria_label(self.message.clone())
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .on_click(|_, window, cx| {
                window.remove_window();
                // The waiting message has nothing to hide now.
                cx.defer(dismiss_sleep_countdown);
            })
            .child(
                div()
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius)
                    .shadow_lg()
                    .text_color(theme.popover_foreground)
                    .flex()
                    .items_center()
                    .gap_3()
                    .max_w(SIZE.width - px(32.))
                    .px_4()
                    .py_2()
                    .text_size(BODY)
                    .child(
                        div()
                            .min_w_0()
                            .line_clamp(MESSAGE_LINES)
                            .text_ellipsis()
                            .child(self.message.clone()),
                    )
                    .when(self.can_cancel_sleep, |this| this.child(stay_awake)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_from_before_the_sleep_of_the_mac_is_outdated() {
        let since = Timestamp::UNIX_EPOCH;
        let waiting = Waiting {
            toast: Toast::new("A message", false),
            duration: DURATION,
            since,
        };
        assert!(!waiting.is_outdated(since + SLEEP_DELAY));
        assert!(waiting.is_outdated(since + SLEEP_DELAY + Duration::from_secs(1)));
    }
}
