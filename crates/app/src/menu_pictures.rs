//! macOS 27 and the pictures in menus. From 27 on, the system hides the picture of a menu item unless the item asks to
//! keep it: `NSMenuItem.preferredImageVisibility`, new in 27 ("AppKit determines the visibility of menu item images,
//! and will typically hide images"). The menu library (muda 0.22.3) sets the picture and does not ask, so the menu-bar
//! menu lost its symbols there. Until the library asks by itself, the app does it for the library's items: setting a
//! picture on one of them also asks to keep it visible. Every other menu item (the system's own, a web view's) stays
//! as macOS wants it. macOS 26 and older do not know the property, show the pictures anyway, and nothing is changed.
#![allow(unsafe_code)] // (replacing a method of an Objective-C class is nothing safe Rust can say)

use std::sync::{
    OnceLock,
    atomic::{AtomicUsize, Ordering},
};

use objc2::{
    ffi, msg_send,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};

type SetImage = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject);

/// `-[NSMenuItem setImage:]` as the system made it.
static ORIGINAL: OnceLock<SetImage> = OnceLock::new();
/// The class of the library's menu items is named after it (with the library's path around the name).
const LIBRARY_ITEM: &[u8] = b"MudaNSMenuItem";
/// `NSMenuItemImageVisibilityVisible`
const VISIBLE: isize = 1;
/// How many pictures were asked to stay visible; `None` where the system shows them anyway. (For the app check: zero on
/// macOS 27 means the library's items are no longer recognised.)
static KEPT: AtomicUsize = AtomicUsize::new(0);

#[cfg(feature = "trial")]
pub fn kept() -> Option<usize> {
    ORIGINAL.get().map(|_| KEPT.load(Ordering::Relaxed))
}

/// Stands in for `-[NSMenuItem setImage:]`: the same, and one of the library's items that gets a picture keeps it shown.
unsafe extern "C-unwind" fn set_image(item: *mut AnyObject, command: Sel, image: *mut AnyObject) {
    let Some(original) = ORIGINAL.get() else { return };
    // SAFETY: the method this one replaced, called with the arguments it was sent.
    unsafe { original(item, command, image) };
    // SAFETY: the receiver of a message is an object.
    let Some(item) = (unsafe { item.as_ref() }) else { return };
    if !image.is_null() && item.class().name().to_bytes().windows(LIBRARY_ITEM.len()).any(|part| part == LIBRARY_ITEM) {
        // SAFETY: `keep_visible` installed this only where menu items have the property; it takes an NSInteger.
        let _: () = unsafe { msg_send![item, setPreferredImageVisibility: VISIBLE] };
        KEPT.fetch_add(1, Ordering::Relaxed);
    }
}

/// Once, at the start, on the main thread and before any menu is built.
pub fn keep_visible() {
    let Some(class) = AnyClass::get(c"NSMenuItem") else { return };
    if !class.responds_to(sel!(setPreferredImageVisibility:)) {
        return; // (macOS 26 and older)
    }
    let Some(method) = class.instance_method(sel!(setImage:)) else {
        log::warn!("[tray] menu items have no setImage: on this system; the menu's symbols may stay hidden");
        return;
    };
    // SAFETY: setImage: takes one object and returns nothing.
    let original = unsafe { std::mem::transmute::<Imp, SetImage>(method.implementation()) };
    if ORIGINAL.set(original).is_ok() {
        // SAFETY: the stand-in has the method's signature and calls what it replaces.
        unsafe { ffi::method_setImplementation(method, std::mem::transmute::<SetImage, Imp>(set_image)) };
    }
}
