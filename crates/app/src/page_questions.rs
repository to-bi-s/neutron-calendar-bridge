//! macOS: the question boxes of the app's own page. The page asks with `confirm(…)` before it signs an account out,
//! removes one, or switches the emails to live. The Mac's web view puts such a question to the app (to the view's
//! "UI delegate"), and the web view library (wry 0.58) does not answer it, so the answer was always "no": Sign Out and
//! Remove did nothing. The app adds the answer to the library's delegate: a box with OK and Cancel, for the app's
//! window only. Any other page (Proton's verification) gets "no", as before. On Linux and Windows the web views show
//! such a box themselves.
#![allow(unsafe_code)] // (adding a method to an Objective-C class is nothing safe Rust can say)

use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

use block2::Block;
use neutron_bridge::t;
use objc2::{
    MainThreadMarker, ffi, msg_send,
    runtime::{AnyClass, AnyObject, Bool, Imp, Sel},
    sel,
};
use objc2_app_kit::NSAlert;
use objc2_foundation::NSString;
use tauri::WebviewWindow;

use crate::shell::DISPLAY_NAME;

type Panel = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut NSString, *mut AnyObject, *mut Block<dyn Fn(Bool)>);

/// `NSAlertFirstButtonReturn`
const FIRST_BUTTON: isize = 1000;
/// The web view of the app's window (its address, to tell it from any other).
static OURS: AtomicUsize = AtomicUsize::new(0);
/// For the app check, where nobody is there to click: 1 answers every question with OK, 2 with Cancel.
static ANSWER: AtomicU8 = AtomicU8::new(0);

#[cfg(feature = "trial")]
pub fn answer_for_the_check(answer: Option<bool>) {
    ANSWER.store(match answer { None => 0, Some(true) => 1, Some(false) => 2 }, Ordering::Relaxed);
}

fn ask(question: &str) -> bool {
    match ANSWER.load(Ordering::Relaxed) {
        1 => return true,
        2 => return false,
        _ => {}
    }
    // (The app's own box, with its icon, in front of its window until it is answered. The dialog library's box without
    // a window behind it is the system's, which stops the whole app while it is up.)
    let Some(main) = MainThreadMarker::new() else { return false };
    let alert = NSAlert::new(main);
    alert.setMessageText(&NSString::from_str(DISPLAY_NAME));
    alert.setInformativeText(&NSString::from_str(question));
    alert.addButtonWithTitle(&NSString::from_str("OK"));
    let cancel = alert.addButtonWithTitle(&NSString::from_str(&t!("Cancel")));
    // (Escape answers Cancel in every language; the system does that by itself for the English word only.)
    // SAFETY: a button takes its key as a string.
    let _: () = unsafe { msg_send![&*cancel, setKeyEquivalent: &*NSString::from_str("\u{1b}")] };
    alert.runModal() == FIRST_BUTTON
}

/// `-[WKUIDelegate webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:]`
unsafe extern "C-unwind" fn confirm_panel(_delegate: *mut AnyObject, _command: Sel, view: *mut AnyObject, message: *mut NSString, _frame: *mut AnyObject, done: *mut Block<dyn Fn(Bool)>) {
    // SAFETY: the web view hands over the question's text and the block that takes the answer, for this call.
    let (Some(message), Some(done)) = (unsafe { message.as_ref() }, unsafe { done.as_ref() }) else { return };
    let ours = view as usize == OURS.load(Ordering::Relaxed);
    done.call((Bool::new(ours && ask(&message.to_string())),));
}

/// For the app's window, once it is made.
pub fn answer(window: &WebviewWindow) {
    let done = window.with_webview(|webview| {
        let view = webview.inner().cast::<AnyObject>();
        // SAFETY: `inner` is the window's WKWebView, and this runs on the main thread.
        let delegate: *mut AnyObject = unsafe { msg_send![view, UIDelegate] };
        // SAFETY: an object, or nothing.
        let Some(class) = (unsafe { delegate.as_ref() }).map(AnyObject::class) else {
            return log::warn!("[app] the window's web view has no delegate; its questions (Sign Out, Remove) stay unanswered");
        };
        let command = sel!(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:);
        if class.responds_to(command) && OURS.load(Ordering::Relaxed) == 0 {
            return; // (the library answers by itself now)
        }
        if !class.responds_to(command) {
            // SAFETY: the method has the signature the protocol gives (nothing back; the view, a string, the frame,
            // a block), and a class may get a method it does not have yet.
            let added = unsafe { ffi::class_addMethod(std::ptr::from_ref::<AnyClass>(class).cast_mut(), command, std::mem::transmute::<Panel, Imp>(confirm_panel), c"v@:@@@@?".as_ptr()) };
            if !added.as_bool() {
                return log::warn!("[app] the window's web view could not be given its question box (Sign Out, Remove)");
            }
        }
        OURS.store(view as usize, Ordering::Relaxed);
        // The view asks its delegate what it answers at the moment it gets it: so it gets it again.
        // SAFETY: the delegate is kept by the library; the view only points to it.
        unsafe {
            let _: () = msg_send![view, setUIDelegate: std::ptr::null_mut::<AnyObject>()];
            let _: () = msg_send![view, setUIDelegate: delegate];
        }
    });
    if let Err(error) = done {
        log::warn!("[app] the window's web view could not be reached for its question box: {error}");
    }
}
