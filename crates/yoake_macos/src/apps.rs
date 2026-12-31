//! The running apps and their icons.

use std::{
    fmt,
    path::{Path, PathBuf},
};

use objc2::{MainThreadMarker, rc::autoreleasepool};
use objc2_app_kit::{
    NSApplicationActivationPolicy, NSImage, NSRunningApplication, NSWorkspace,
    NSWorkspaceDidLaunchApplicationNotification, NSWorkspaceDidTerminateApplicationNotification,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo,
    CGInterpolationQuality, kCGColorSpaceSRGB,
};
use objc2_foundation::NSString;
use yoake_core::{App, Place, RunningApp};

use crate::{
    notification,
    process::{app_path, outer_app},
};

const BYTES_PER_PIXEL: usize = 4;
const BITS_PER_COMPONENT: usize = 8;
/// The folders that contain only parts of macOS.
const MACOS_FOLDERS: [&str; 3] = ["/System", "/Library/Apple", "/usr"];

/// The icon of an app.
#[derive(Clone, PartialEq, Eq)]
pub struct AppIcon {
    /// The width and the height in pixels.
    pub size: u32,
    /// The pixels row by row, with the bytes red, green, blue, and alpha. The
    /// colors are not multiplied by the alpha value.
    pub pixels: Vec<u8>,
}

impl fmt::Debug for AppIcon {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AppIcon")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

/// Lists the running apps in alphabetical order, without this app.
///
/// The list also contains the apps without an icon in the Dock, because an app
/// can show and hide its icon while it runs.
pub fn running_apps() -> Vec<RunningApp> {
    let own_process = std::process::id() as i32;
    let mut apps: Vec<RunningApp> = NSWorkspace::sharedWorkspace()
        .runningApplications()
        .iter()
        .filter(|app| app.processIdentifier() != own_process)
        .filter_map(|app| describe(&app))
        .collect();
    apps.sort_by_cached_key(|RunningApp { app, place }| {
        (app.name.to_lowercase(), app.identifier.clone(), *place)
    });
    // An app can run more than once. The most visible process is the first.
    apps.dedup_by(|next, first| next.app == first.app);
    apps
}

/// Returns `None` for an app without a bundle identifier, which no rule can find
/// again.
fn describe(app: &NSRunningApplication) -> Option<RunningApp> {
    let bundle = app.bundleURL().and_then(|url| url.path());
    let bundle = bundle.map(|path| PathBuf::from(path.to_string()));
    Some(RunningApp {
        app: App {
            identifier: app.bundleIdentifier()?.to_string(),
            name: app.localizedName()?.to_string(),
        },
        place: place(app.activationPolicy(), bundle.as_deref()),
    })
}

/// Returns where the user finds an app with a bundle at a path.
///
/// macOS does not tell which apps have an icon in the menu bar. The result for an
/// app of another developer is therefore [`Place::MenuBar`] although the app can
/// work without an icon.
fn place(policy: NSApplicationActivationPolicy, bundle: Option<&Path>) -> Place {
    let is_visible = || {
        bundle.is_some_and(|bundle| {
            let belongs_to_macos = MACOS_FOLDERS
                .iter()
                .any(|folder| bundle.starts_with(folder));
            !belongs_to_macos && outer_app(bundle).is_none()
        })
    };
    match policy {
        NSApplicationActivationPolicy::Regular => Place::Dock,
        NSApplicationActivationPolicy::Accessory if is_visible() => Place::MenuBar,
        _ => Place::Background,
    }
}

/// Calls `on_change` on the main thread after an app starts or quits, until the
/// end of this app.
///
/// Call the function on the main thread. On another thread, it has no effect.
pub fn follow_apps(on_change: impl Fn() + 'static) {
    let Some(main_thread) = MainThreadMarker::new() else {
        log::error!("Only the main thread can follow the apps");
        return;
    };
    let on_change = std::rc::Rc::new(on_change);
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: The constants are valid while the app runs.
    let names = unsafe {
        [
            NSWorkspaceDidLaunchApplicationNotification,
            NSWorkspaceDidTerminateApplicationNotification,
        ]
    };
    for name in names {
        let on_change = on_change.clone();
        notification::follow(main_thread, &center, name, move || on_change());
    }
}

/// Draws the icon of the app that contains a process.
///
/// A helper process gets the icon of the app around it. A process outside an app
/// has no icon.
///
/// The function can take several milliseconds. Every thread can call it.
pub fn app_icon(process: i32, size: u32) -> Option<AppIcon> {
    draw_icon(&app_path(process)?, size)
}

/// Draws the icon of the installed app with a bundle identifier.
///
/// The function can take several milliseconds. Every thread can call it.
pub fn installed_app_icon(identifier: &str, size: u32) -> Option<AppIcon> {
    let app = autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .URLForApplicationWithBundleIdentifier(&NSString::from_str(identifier))?
            .path()
            .map(|path| path.to_string())
    })?;
    draw_icon(Path::new(&app), size)
}

fn draw_icon(app: &Path, size: u32) -> Option<AppIcon> {
    // For a missing file, macOS returns the icon of an empty document.
    if size == 0 || !app.exists() {
        return None;
    }
    autoreleasepool(|_| {
        // Apple documents that every thread can call `iconForFile`. Only one
        // thread at a time can use the image, so it does not leave this function.
        let path = NSString::from_str(&app.to_string_lossy());
        let image = NSWorkspace::sharedWorkspace().iconForFile(&path);
        rasterize(&image, size)
    })
}

fn rasterize(image: &NSImage, size: u32) -> Option<AppIcon> {
    let side = f64::from(size);
    let bounds = CGRect::new(CGPoint::new(0., 0.), CGSize::new(side, side));
    let mut proposed_bounds = bounds;
    // SAFETY: The pointer refers to a local rectangle that outlives the call.
    let source = unsafe {
        image.CGImageForProposedRect_context_hints(&raw mut proposed_bounds, None, None)
    }?;
    // SAFETY: Core Graphics initializes the constant when the app starts.
    let color_space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;

    let width = size as usize;
    let bytes_per_row = width * BYTES_PER_PIXEL;
    let mut pixels = vec![0_u8; width * bytes_per_row];
    // The order of the bytes is red, green, blue, and alpha.
    let layout = CGImageByteOrderInfo::Order32Big.0 | CGImageAlphaInfo::PremultipliedLast.0;
    // SAFETY: The buffer has `width` rows with four bytes for each pixel, and it
    // outlives the context.
    let context = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width,
            width,
            BITS_PER_COMPONENT,
            bytes_per_row,
            Some(&color_space),
            layout,
        )
    }?;
    CGContext::set_interpolation_quality(Some(&context), CGInterpolationQuality::High);
    CGContext::draw_image(Some(&context), bounds, Some(&source));
    drop(context);

    for pixel in pixels.as_chunks_mut().0 {
        remove_premultiplied_alpha(pixel);
    }
    Some(AppIcon { size, pixels })
}

/// Core Graphics multiplies the colors by the alpha value. This function restores
/// the original colors.
fn remove_premultiplied_alpha(pixel: &mut [u8; BYTES_PER_PIXEL]) {
    let [colors @ .., alpha] = pixel;
    if *alpha == 0 {
        return;
    }
    for color in colors {
        let original = u16::from(*color) * 255 / u16::from(*alpha);
        *color = original.min(255) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_each_app_once() {
        let apps = running_apps();
        let places = |identifier: &str| -> Vec<Place> {
            apps.iter()
                .filter(|running| running.app.identifier == identifier)
                .map(|running| running.place)
                .collect()
        };
        assert_eq!(places("com.apple.finder"), [Place::Dock]);
        // The Dock is an app without an icon.
        assert_eq!(places("com.apple.dock"), [Place::Background]);
        assert!(apps.is_sorted_by_key(|running| running.app.name.to_lowercase()));
    }

    #[test]
    fn an_app_without_an_icon_in_the_dock_can_be_in_the_menu_bar() {
        const ACCESSORY: NSApplicationActivationPolicy = NSApplicationActivationPolicy::Accessory;
        for (policy, bundle, expected) in [
            (ACCESSORY, "/Applications/A.app", Place::MenuBar),
            (ACCESSORY, "/Users/me/Applications/A.app", Place::MenuBar),
            (
                NSApplicationActivationPolicy::Regular,
                "/System/Library/CoreServices/Finder.app",
                Place::Dock,
            ),
            // Parts of macOS.
            (
                ACCESSORY,
                "/System/Library/CoreServices/Dock.app",
                Place::Background,
            ),
            (ACCESSORY, "/usr/libexec/A.app", Place::Background),
            (ACCESSORY, "/Library/Apple/System/A.app", Place::Background),
            // A helper of another app, and a program without a user interface.
            (
                ACCESSORY,
                "/Applications/A.app/Contents/B.app",
                Place::Background,
            ),
            (
                NSApplicationActivationPolicy::Prohibited,
                "/Applications/A.app",
                Place::Background,
            ),
        ] {
            assert_eq!(place(policy, Some(Path::new(bundle))), expected, "{bundle}");
        }
        assert_eq!(place(ACCESSORY, None), Place::Background);
    }

    #[test]
    fn draws_the_icon_of_an_app() {
        const SIZE: u32 = 32;
        let finder = Path::new("/System/Library/CoreServices/Finder.app");
        let icon = draw_icon(finder, SIZE).unwrap();
        assert_eq!(icon.size, SIZE);
        let (pixels, rest) = icon.pixels.as_chunks::<BYTES_PER_PIXEL>();
        assert_eq!((pixels.len(), rest.len()), ((SIZE * SIZE) as usize, 0));
        assert!(pixels.iter().any(|pixel| pixel[3] == 255));
        // The icon is blue, so a wrong order of the bytes changes the result.
        let sum = |index: usize| {
            pixels
                .iter()
                .map(|pixel| u32::from(pixel[index]))
                .sum::<u32>()
        };
        assert!(sum(2) > sum(0));
    }

    #[test]
    fn a_process_outside_an_app_has_no_icon() {
        assert_eq!(app_icon(std::process::id() as i32, 32), None);
        assert_eq!(draw_icon(Path::new("/Applications/Missing.app"), 32), None);
    }

    #[test]
    fn the_identifier_finds_an_installed_app() {
        let finder = Path::new("/System/Library/CoreServices/Finder.app");
        let icon = installed_app_icon("com.apple.finder", 32);
        assert!(icon.is_some());
        assert_eq!(icon, draw_icon(finder, 32));
        assert_eq!(installed_app_icon("com.example.missing", 32), None);
    }

    #[test]
    fn restores_the_original_colors() {
        let mut pixel = [64, 32, 0, 128];
        remove_premultiplied_alpha(&mut pixel);
        assert_eq!(pixel, [127, 63, 0, 128]);

        let mut transparent = [0; 4];
        remove_premultiplied_alpha(&mut transparent);
        assert_eq!(transparent, [0; 4]);
    }
}
