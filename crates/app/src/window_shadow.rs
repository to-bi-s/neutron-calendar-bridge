//! The window's frame on Linux (2.0.0): a native one, without a title bar.
//!
//! On Linux the window has no title bar of its own; the page reaches to its top edge and has the window's three
//! buttons (crates/ui/page). For that the window is made "without decorations", and that takes more away than the
//! title bar: GTK then draws no frame at all, no shadow, no outline, and the window's corners are square, where the
//! desktop's own windows have a soft shadow, a fine outline and round corners (Tobi, 2026-12-26: "round the edges
//! to match the native window style", "ubuntu windows also have an outline around the window for better
//! visibility. As I said, make it a native window").
//!
//! So, on Wayland, where a window draws its own frame: the window is told that it is decorated after all. Its
//! title bar is the empty one the window library gave it, so nothing shows at its top; but GTK draws the frame
//! round it again, and its edges take hold for resizing. The frame is given round corners and the desktop's own
//! kind of shadow, and the window's own ground is taken away, so that the page shows with the round corners it
//! cuts itself (styles.css; the window is see-through). The page draws the fine outline inside its edge.
//!
//! Under X11 the window stays as the window library makes it (no frame; the page still has its round corners and
//! its outline): there the frame would be the desktop's, with its title bar.
//!
//! GTK is asked by name for the functions this takes (it is in the program already: the window is made with it).
//! Where one is missing, or the window is not found, the window stays without its frame.
#![allow(unsafe_code)] // (GTK's own functions, called as C)

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};

use libloading::{Library, Symbol};

/// The window's name for the styles below.
const NAME: &CStr = c"neutron-window";
/// The frame: corners as round as the page's (styles.css: `.page` where the page has the window's buttons), the
/// shadow of the desktop's own windows (libadwaita's, lighter while the window is not the one in front), none of
/// either while the window fills the screen or half of it. And no ground of the window's own under the page.
const STYLES: &str = "window#neutron-window, window#neutron-window.background { background: none; } \
    window#neutron-window decoration { border-radius: 15px; box-shadow: 0 1px 3px 3px transparent, 0 2px 8px 2px rgba(0, 0, 0, 0.13), 0 3px 20px 10px rgba(0, 0, 0, 0.09), 0 6px 32px 16px rgba(0, 0, 0, 0.04), 0 0 0 1px rgba(0, 0, 0, 0.05); } \
    window#neutron-window decoration:backdrop { box-shadow: 0 1px 3px 3px rgba(0, 0, 0, 0.07), 0 2px 14px 5px rgba(0, 0, 0, 0.05), 0 4px 28px 12px rgba(0, 0, 0, 0.03), 0 6px 32px 16px transparent, 0 0 0 1px rgba(0, 0, 0, 0.02); } \
    window#neutron-window.maximized decoration, window#neutron-window.fullscreen decoration, window#neutron-window.tiled decoration { border-radius: 0; box-shadow: none; }";
/// GTK's rank for what a program says about its own look: above the theme, below what the user says.
const APPLICATION: c_uint = 600;

/// GLib's list: one link of it.
#[repr(C)]
struct List {
    data: *mut c_void,
    next: *mut List,
    previous: *mut List,
}

/// Gives the window with this title its frame. Once, when the window has been made and before it is shown, on the
/// main thread.
pub fn frame(title: &str) {
    // SAFETY: system libraries that are in the program already; GTK's own functions with the arguments they are
    // declared with, on the main thread. The windows in the list are GTK's and are only passed on to GTK again at
    // once; the list is freed once; the styles are copied by the call.
    let done = unsafe {
        (|| -> Option<bool> {
            let (gtk, gdk, gobject, glib) = (Library::new("libgtk-3.so.0").ok()?, Library::new("libgdk-3.so.0").ok()?, Library::new("libgobject-2.0.so.0").ok()?, Library::new("libglib-2.0.so.0").ok()?);
            // (only where the window draws its own frame)
            let display: Symbol<unsafe extern "C" fn() -> *mut c_void> = gdk.get(b"gdk_display_get_default\0").ok()?;
            let kind: Symbol<unsafe extern "C" fn(*mut c_void) -> *const c_char> = gobject.get(b"g_type_name_from_instance\0").ok()?;
            let display = display();
            if display.is_null() {
                return None;
            }
            let kind = kind(display);
            if kind.is_null() || !CStr::from_ptr(kind).to_string_lossy().contains("Wayland") {
                return Some(false);
            }
            let toplevels: Symbol<unsafe extern "C" fn() -> *mut List> = gtk.get(b"gtk_window_list_toplevels\0").ok()?;
            let free: Symbol<unsafe extern "C" fn(*mut List)> = glib.get(b"g_list_free\0").ok()?;
            let title_of: Symbol<unsafe extern "C" fn(*mut c_void) -> *const c_char> = gtk.get(b"gtk_window_get_title\0").ok()?;
            let name: Symbol<unsafe extern "C" fn(*mut c_void, *const c_char)> = gtk.get(b"gtk_widget_set_name\0").ok()?;
            let paintable: Symbol<unsafe extern "C" fn(*mut c_void, c_int)> = gtk.get(b"gtk_widget_set_app_paintable\0").ok()?;
            let decorated: Symbol<unsafe extern "C" fn(*mut c_void, c_int)> = gtk.get(b"gtk_window_set_decorated\0").ok()?;
            let new: Symbol<unsafe extern "C" fn() -> *mut c_void> = gtk.get(b"gtk_css_provider_new\0").ok()?;
            let load: Symbol<unsafe extern "C" fn(*mut c_void, *const c_char, isize, *mut *mut c_void) -> c_int> = gtk.get(b"gtk_css_provider_load_from_data\0").ok()?;
            let screen: Symbol<unsafe extern "C" fn() -> *mut c_void> = gdk.get(b"gdk_screen_get_default\0").ok()?;
            let add: Symbol<unsafe extern "C" fn(*mut c_void, *mut c_void, c_uint)> = gtk.get(b"gtk_style_context_add_provider_for_screen\0").ok()?;
            // The window: the one with the app's title.
            let list = toplevels();
            let (mut link, mut window) = (list, std::ptr::null_mut());
            while !link.is_null() {
                let titled = title_of((*link).data);
                if !titled.is_null() && CStr::from_ptr(titled).to_bytes() == title.as_bytes() {
                    window = (*link).data;
                }
                link = (*link).next;
            }
            free(list);
            if window.is_null() {
                return None;
            }
            // The styles, once for the program (they name the window).
            static STYLED: std::sync::Once = std::sync::Once::new();
            let mut styled = true;
            STYLED.call_once(|| {
                let (provider, screen) = (new(), screen());
                styled = !provider.is_null() && !screen.is_null() && load(provider, STYLES.as_ptr().cast(), STYLES.len() as isize, std::ptr::null_mut()) != 0;
                if styled {
                    add(screen, provider, APPLICATION);
                }
            });
            if !styled {
                return None;
            }
            name(window, NAME.as_ptr());
            // (GTK draws a frame only round a window it paints itself, and only round a decorated one)
            paintable(window, 0);
            decorated(window, 1);
            // (the libraries stay in the program: they are the ones the window is made with)
            std::mem::forget((gtk, gdk, gobject, glib));
            Some(true)
        })()
    };
    match done {
        Some(true) => log::info!("[app] the window has its frame: a shadow and round corners, drawn by GTK"),
        Some(false) => log::info!("[app] no Wayland here: the window stays without a frame of its own"),
        None => log::warn!("[app] the window stays without its frame (GTK could not be asked for it)"),
    }
}
