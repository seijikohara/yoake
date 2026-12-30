//! Notifications of AppKit.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNotificationName, NSOperationQueue,
};

/// Calls `handler` on the main thread after each notification with this name,
/// until the end of the app.
pub(crate) fn follow(
    _main_thread: MainThreadMarker,
    center: &NSNotificationCenter,
    name: &NSNotificationName,
    handler: impl Fn() + 'static,
) {
    let block = RcBlock::new(move |_: NonNull<NSNotification>| handler());
    let queue = NSOperationQueue::mainQueue();
    // SAFETY: The main queue calls the block on the main thread. The block was
    // also created there, so its data never moves to another thread.
    let observer = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(name), None, Some(&queue), &block)
    };
    // The observer works until the app quits.
    std::mem::forget(observer);
}
