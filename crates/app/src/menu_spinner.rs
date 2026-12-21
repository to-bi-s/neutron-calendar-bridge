//! The sync symbol of an account turns while the menu-bar menu is open (macOS). AppKit tells everyone when a menu
//! opens and closes (NSMenuDidBeginTrackingNotification, NSMenuDidEndTrackingNotification), and a menu item's picture
//! can be changed while its menu is open. So while a menu is open, a timer steps the syncing accounts' symbols through
//! their frames, twelve a second, all in step. The timer is in the run loop's common modes: an open menu runs the loop
//! in a mode of its own, where an ordinary timer stands still.
//!
//! Upstream: native/menu-spinner/src/menu_spinner.mm of 1.0.x (its timer; changing an open menu's entries is
//! `menus::refresh` here, the rows that keep the menu open are `menu_rows`).
#![allow(unsafe_code)] // (AppKit's notifications and a timer with a block)

use std::{
    cell::RefCell,
    ptr::NonNull,
    sync::atomic::{AtomicUsize, Ordering},
};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::NSMenu;
use objc2_foundation::{NSNotification, NSNotificationCenter, NSRunLoop, NSRunLoopCommonModes, NSString, NSTimer};
use tauri::AppHandle;

use crate::{menu_rows, menus};

/// One turn a second.
const FRAMES_A_SECOND: f64 = menus::SPINNER_FRAMES as f64;

thread_local! {
    /// The timer of the open menu (main thread only).
    static TIMER: RefCell<Option<Retained<NSTimer>>> = const { RefCell::new(None) };
}
/// Counts on from menu to menu, so that the symbol goes on where it stopped.
static STEP: AtomicUsize = AtomicUsize::new(0);

/// Once, at the start, on the main thread.
pub fn watch(app: &AppHandle) {
    let center = NSNotificationCenter::defaultCenter();
    let opened = {
        let app = app.clone();
        RcBlock::new(move |notification: NonNull<NSNotification>| {
            // SAFETY: AppKit hands the block the notification it posts; its object is the menu that opens.
            let menu = unsafe { notification.as_ref() }.object().and_then(|menu| menu.downcast::<NSMenu>().ok());
            if let Some(menu) = menu {
                // (the menu-bar menu, and in it the rows that keep it open: Refresh Now)
                menu_rows::keep_open(&menu, &menus::rows_that_keep_the_menu_open(&app, &menu_rows::titles(&menu)));
            }
            start(&app);
        })
    };
    let closed = RcBlock::new(|_: NonNull<NSNotification>| stop());
    // SAFETY: no queue: the blocks run where the notification is posted, and AppKit posts these on the main thread.
    let watching = unsafe {
        (
            center.addObserverForName_object_queue_usingBlock(Some(&NSString::from_str("NSMenuDidBeginTrackingNotification")), None, None, &opened),
            center.addObserverForName_object_queue_usingBlock(Some(&NSString::from_str("NSMenuDidEndTrackingNotification")), None, None, &closed),
        )
    };
    // (for as long as the app runs)
    std::mem::forget(watching);
}

fn start(app: &AppHandle) {
    stop();
    let app = app.clone();
    let tick = RcBlock::new(move |_: NonNull<NSTimer>| menus::turn(&app, STEP.fetch_add(1, Ordering::Relaxed)));
    // SAFETY: the timer is made, added and fired on the main thread only.
    let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(1.0 / FRAMES_A_SECOND, true, &tick) };
    unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
    TIMER.with(|slot| *slot.borrow_mut() = Some(timer));
}

fn stop() {
    if let Some(timer) = TIMER.with(|slot| slot.borrow_mut().take()) {
        timer.invalidate();
    }
}

/// For the app check: a menu "opens" or "closes" without anyone clicking.
#[cfg(feature = "trial")]
pub fn pretend(app: &AppHandle, open: bool) {
    if open { start(app) } else { stop() }
}
