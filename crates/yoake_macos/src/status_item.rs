//! The icon of the app in the menu bar of macOS.

use std::fmt;

use objc2::{
    DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSCellImagePosition, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType,
    NSFont, NSFontWeightRegular, NSImage, NSMenu, NSMenuItem, NSScreen, NSStatusBar, NSStatusItem,
    NSVariableStatusItemLength,
};
use objc2_foundation::{NSMouseInRect, NSString};

use crate::window::display_id_of;

/// An action of the user on the icon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StatusItemEvent {
    /// The user clicked the icon.
    Click(ItemPosition),
    /// The user selected a command of the menu. The value is the index of the
    /// command.
    Command(usize),
}

/// The position of the icon on a display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemPosition {
    /// The identifier of the display.
    pub display: u32,
    /// The distance from the left edge of the display to the middle of the icon.
    pub x: f64,
    /// The distance from the upper edge of the display to the lower edge of the
    /// menu bar.
    pub y: f64,
}

struct Handler {
    on_event: Box<dyn Fn(StatusItemEvent)>,
    on_click: Box<dyn Fn()>,
}

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and the class does
    // not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "YoakeStatusItemTarget"]
    #[ivars = Handler]
    struct Target;

    impl Target {
        // SAFETY: AppKit calls an action with the sender as the only argument.
        #[unsafe(method(clickItem:))]
        fn click_item(&self, _: &AnyObject) {
            (self.ivars().on_click)();
        }

        // SAFETY: AppKit calls an action with the sender as the only argument.
        #[unsafe(method(selectCommand:))]
        fn select_command(&self, item: &NSMenuItem) {
            if let Ok(index) = usize::try_from(item.tag()) {
                (self.ivars().on_event)(StatusItemEvent::Command(index));
            }
        }
    }
);

/// An icon in the menu bar. A click reports its position, so the app can open a
/// panel below it. A click with the right button opens a menu. The icon
/// disappears when this value is dropped.
pub struct StatusItem {
    item: Retained<NSStatusItem>,
    /// The button and the menu do not own their target.
    _target: Retained<Target>,
    main_thread: MainThreadMarker,
}

impl StatusItem {
    /// Adds an icon to the menu bar. `commands` are the texts of the menu.
    ///
    /// Returns `None` if the current thread is not the main thread.
    pub fn new(
        description: &str,
        commands: &[&str],
        on_event: impl Fn(StatusItemEvent) + Clone + 'static,
    ) -> Option<Self> {
        let main_thread = MainThreadMarker::new()?;
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let titles: Vec<String> = commands.iter().map(ToString::to_string).collect();
        let on_click = {
            let item = item.clone();
            let on_event = on_event.clone();
            move || {
                if is_click_for_menu(main_thread) {
                    show_menu(&item, &titles, main_thread);
                } else if let Some(position) = position(&item, main_thread) {
                    on_event(StatusItemEvent::Click(position));
                }
            }
        };
        let target = Target::alloc(main_thread).set_ivars(Handler {
            on_event: Box::new(on_event),
            on_click: Box::new(on_click),
        });
        // SAFETY: `NSObject` has the initializer `init`.
        let target: Retained<Target> = unsafe { msg_send![super(target), init] };
        if let Some(button) = item.button(main_thread) {
            let action_target: &AnyObject = &target;
            // SAFETY: The target has a method with the selector `clickItem:`, and
            // it lives as long as the button.
            unsafe {
                button.setTarget(Some(action_target));
                button.setAction(Some(sel!(clickItem:)));
            }
            button.sendActionOn(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown);
            button.setToolTip(Some(&NSString::from_str(description)));
            // Changing digits must not move the other icons.
            // SAFETY: AppKit exports the constant.
            let weight = unsafe { NSFontWeightRegular };
            button.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                NSFont::systemFontSize(),
                weight,
            )));
            button.setImagePosition(NSCellImagePosition::ImageLeading);
        }
        Some(Self {
            item,
            _target: target,
            main_thread,
        })
    }

    /// Shows a symbol of macOS. Screen readers announce `description`.
    pub fn set_symbol(&self, symbol: &str, description: &str) {
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(symbol),
            Some(&NSString::from_str(description)),
        );
        match (self.item.button(self.main_thread), image) {
            (Some(button), Some(image)) => {
                // macOS selects the color of a template for the menu bar.
                image.setTemplate(true);
                button.setImage(Some(&image));
            }
            _ => log::warn!("The symbol {symbol} is not available"),
        }
    }

    /// Shows a text next to the pointer while it is on the icon.
    pub fn set_tooltip(&self, text: &str) {
        if let Some(button) = self.item.button(self.main_thread) {
            button.setToolTip(Some(&NSString::from_str(text)));
        }
    }

    /// Shows a text next to the icon. An empty text removes it.
    pub fn set_title(&self, title: &str) {
        if let Some(button) = self.item.button(self.main_thread) {
            button.setTitle(&NSString::from_str(title));
        }
    }

    /// Shows the icon as pressed while its panel is open.
    pub fn set_highlighted(&self, is_highlighted: bool) {
        if let Some(button) = self.item.button(self.main_thread) {
            button.highlight(is_highlighted);
        }
    }

    /// Returns the position of the icon.
    pub fn position(&self) -> Option<ItemPosition> {
        position(&self.item, self.main_thread)
    }
}

/// Returns whether the current event is a click with the right button or with
/// the Control key.
fn is_click_for_menu(main_thread: MainThreadMarker) -> bool {
    let event = NSApplication::sharedApplication(main_thread).currentEvent();
    event.is_some_and(|event| {
        event.r#type() == NSEventType::RightMouseDown
            || event
                .modifierFlags()
                .contains(NSEventModifierFlags::Control)
    })
}

/// Opens the menu, and returns after the menu closes.
fn show_menu(item: &NSStatusItem, titles: &[String], main_thread: MainThreadMarker) {
    let Some(button) = item.button(main_thread) else {
        return;
    };
    let target = button.target();
    let menu = NSMenu::new(main_thread);
    for (title, tag) in titles.iter().zip(0..) {
        // SAFETY: The target has a method with the selector `selectCommand:`.
        let entry = unsafe {
            let entry = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(main_thread),
                &NSString::from_str(title),
                Some(sel!(selectCommand:)),
                &NSString::new(),
            );
            entry.setTarget(target.as_deref());
            entry
        };
        entry.setTag(tag);
        menu.addItem(&entry);
    }
    // With a menu, AppKit opens the menu for each click and does not call the
    // action. The item therefore has the menu only for this click.
    item.setMenu(Some(&menu));
    // SAFETY: The method accepts any sender.
    unsafe { button.performClick(None) };
    item.setMenu(None);
}

fn position(item: &NSStatusItem, main_thread: MainThreadMarker) -> Option<ItemPosition> {
    let frame = item.button(main_thread)?.window()?.frame();
    let middle = frame.origin.x + frame.size.width / 2.;
    let screens = NSScreen::screens(main_thread);
    let contains_icon = |screen: &NSScreen| {
        let area = screen.frame();
        (area.origin.x..area.origin.x + area.size.width).contains(&middle)
            && frame.origin.y >= area.origin.y
            && frame.origin.y < area.origin.y + area.size.height
    };
    // Each display can have its own menu bar. The frame belongs to only one of
    // them, so the pointer shows which icon the user clicked.
    let pointer = NSEvent::mouseLocation();
    let is_in_menu_bar = |screen: &NSScreen| {
        NSMouseInRect(pointer, screen.frame(), false)
            && pointer.y >= screen.visibleFrame().origin.y + screen.visibleFrame().size.height
    };
    let clicked = screens.iter().find(|screen| is_in_menu_bar(screen));
    let (screen, x) = match clicked {
        Some(screen) if !contains_icon(&screen) => (screen, pointer.x),
        _ => (screens.iter().find(|screen| contains_icon(screen))?, middle),
    };
    let area = screen.frame();
    let visible = screen.visibleFrame();
    Some(ItemPosition {
        display: display_id_of(&screen)?,
        x: x - area.origin.x,
        y: area.origin.y + area.size.height - (visible.origin.y + visible.size.height),
    })
}

impl Drop for StatusItem {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

impl fmt::Debug for StatusItem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("StatusItem").finish_non_exhaustive()
    }
}
