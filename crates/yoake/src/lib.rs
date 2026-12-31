//! The Yoake user interface.
#![allow(
    missing_docs,
    missing_debug_implementations,
    clippy::missing_errors_doc,
    reason = "the library exists only for the app and its tests"
)]

#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;

pub mod actions;
pub mod assets;
pub mod awake;
pub mod login_item;
pub mod menu_bar;
pub mod popover;
pub mod settings;
pub mod system;
pub mod theme;
pub mod ui;
pub mod windows;

use futures_channel::mpsc;
use gpui::{App, AppContext as _, AsyncApp, Entity, QuitMode};
use yoake_core::Request;
use yoake_macos::show_earlier_instance;

use crate::{
    actions::ShowSettings,
    assets::Assets,
    awake::{Awake, Notice},
    settings::Settings,
    system::ThisMac,
    theme::Theme,
    ui::{preferences, toast},
};

/// Starts the app. The function returns when the app quits, or immediately if
/// the app already runs.
pub fn run() {
    if show_earlier_instance() {
        return;
    }
    let (sender, urls) = mpsc::unbounded();
    let app = gpui_platform::application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit);
    app.on_open_urls(move |urls| {
        // The receiver exists until the app quits.
        let _ = sender.unbounded_send(urls);
    });
    app.on_reopen(menu_bar::show_panel);
    app.run(|cx: &mut App| {
        cx.set_global(Theme::for_appearance(cx.window_appearance()));
        cx.set_global(Settings::load());
        actions::init(cx);
        ui::text_input::init(cx);
        cx.on_action(|_: &ShowSettings, cx| preferences::show(cx));
        windows::follow_open_windows(cx);
        let history = settings::load_history();
        let last_run = settings::load_unfinished();
        let awake = cx.new(|cx| Awake::new(Box::<ThisMac>::default(), history, last_run, cx));
        Awake::share(awake.clone(), cx);
        follow_notices(&awake, cx);
        menu_bar::init(&awake, cx);
        cx.spawn(async move |cx| handle_urls(urls, cx).await)
            .detach();
        if !cx.global::<Settings>().knows_icon {
            settings::change(cx, |settings| settings.knows_icon = true);
            toast::show("Yoake is ready. Click the sun in the menu bar", cx);
        }
    });
}

/// Runs the commands of other programs.
async fn handle_urls(mut urls: mpsc::UnboundedReceiver<Vec<String>>, cx: &mut AsyncApp) {
    while let Ok(urls) = urls.recv().await {
        cx.update(|cx| {
            for url in urls {
                let result = Request::from_url(&url)
                    .map_err(|error| error.to_string())
                    .and_then(|request| {
                        Awake::shared(cx).update(cx, |awake, cx| awake.handle_request(request, cx))
                    });
                if let Err(message) = result {
                    toast::show_error(&message, cx);
                }
            }
        });
    }
}

/// Shows what the user must know about the state.
fn follow_notices(awake: &Entity<Awake>, cx: &mut App) {
    cx.subscribe(awake, |awake, notice, cx| match notice {
        Notice::Ended(record) => {
            let message = awake::end_message(awake.read(cx), record, cx);
            toast::show(message, cx);
        }
        Notice::HeldBack(objection) => {
            let reason = awake::describe_objection(*objection);
            toast::show(format!("This Mac can sleep again, because {reason}"), cx);
        }
        Notice::SleepsSoon => toast::show_sleep_countdown(cx),
        Notice::SleepCanceled => toast::dismiss_sleep_countdown(cx),
        Notice::Rejected(error) => toast::show_error(error, cx),
    })
    .detach();
}
