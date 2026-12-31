//! The icons of the apps that the windows show.

use std::{collections::HashMap, sync::Arc};

use gpui_kit::{App, AppContext as _, Context, Entity, Global, RenderImage};
use image::{Frame, RgbaImage};
use yoake_macos::AppIcon;

use crate::{
    awake::Awake,
    system::{IconLoader, IconSource},
};

/// Loads each icon once, when a window shows it for the first time.
pub struct AppIcons {
    load: IconLoader,
    /// The value is `None` while a background thread loads the icon, and for an
    /// app without an icon.
    icons: HashMap<IconSource, Option<Arc<RenderImage>>>,
}

/// The global access to the icons.
struct Shared(Entity<AppIcons>);

impl Global for Shared {}

impl AppIcons {
    /// Returns the icons that all windows share.
    pub fn shared(cx: &mut App) -> Entity<Self> {
        if let Some(shared) = cx.try_global::<Shared>() {
            return shared.0.clone();
        }
        let load = Awake::shared(cx).read(cx).icon_loader();
        let icons = cx.new(|_| Self {
            load,
            icons: HashMap::new(),
        });
        cx.set_global(Shared(icons.clone()));
        icons
    }

    /// Returns the icon if it is available. The entity notifies its observers
    /// after it loaded an icon.
    pub fn icon(&mut self, source: IconSource, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        if let Some(icon) = self.icons.get(&source) {
            return icon.clone();
        }
        self.icons.insert(source.clone(), None);
        let load = self.load;
        cx.spawn(async move |this, cx| {
            let (source, icon) = cx
                .background_spawn(async move {
                    let icon = load(&source).and_then(render_image);
                    (source, icon)
                })
                .await;
            // The entity exists until the app quits.
            let _ = this.update(cx, |this, cx| {
                this.icons.insert(source, icon);
                cx.notify();
            });
        })
        .detach();
        None
    }
}

/// Converts the pixels to the order of GPUI, which is blue, green, red, and alpha.
fn render_image(icon: AppIcon) -> Option<Arc<RenderImage>> {
    let mut pixels = icon.pixels;
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let image = RgbaImage::from_raw(icon.size, icon.size, pixels)?;
    Some(Arc::new(RenderImage::new([Frame::new(image)])))
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::{fixtures::FakeMac, settings::Settings};

    #[gpui_kit::test]
    fn a_background_thread_loads_the_icon_once(cx: &mut TestAppContext) {
        let icons = cx.update(|cx| {
            cx.set_global(Settings::default());
            FakeMac::new().awake(cx);
            AppIcons::shared(cx)
        });
        let icon = |identifier: &str, cx: &mut TestAppContext| {
            let source = IconSource::App(identifier.to_owned());
            icons.update(cx, |icons, cx| icons.icon(source, cx))
        };
        assert!(icon("com.apple.Safari", cx).is_none());
        cx.run_until_parked();
        let first = icon("com.apple.Safari", cx).unwrap();
        assert_eq!(first.id, icon("com.apple.Safari", cx).unwrap().id);
        // The corner is transparent, and the center of the edge is blue.
        let pixels = first.as_bytes(0).unwrap();
        assert_eq!(pixels[3], 0);
        let edge = (3 * 40 + 20) * 4;
        assert_eq!(pixels[edge..edge + 4], [0xD6, 0x86, 0x2F, 0xFF]);

        assert!(icon("com.example.missing", cx).is_none());
        cx.run_until_parked();
        assert!(icon("com.example.missing", cx).is_none());
    }
}
