//! The symbols of the menu-bar menu on Linux (2.0.0).
//!
//! On Linux the menu-bar menu is not drawn by the app: the desktop draws it, from what the app tells it over D-Bus
//! ("dbusmenu": for each row its words, whether it is greyed, and a picture). The app's menu library builds a row
//! with a symbol as a plain row holding a box with the picture and the words, and of such a row the desktop is told
//! the words only. So the rows of the Rust app had no symbols on Linux, where 1.0.x had them (Tobi, 2026-12-25:
//! "Symbols in menu bar context menu are missing").
//!
//! Here each row is given its picture afterwards: the menu is found among the program's windows (a menu has a
//! window of its own even while it is closed), the row's entry in what the desktop is told is looked up through the
//! row, and the picture's PNG is set on it as "icon-data". A picture set again replaces the one before, also while
//! the menu is open: that is how a syncing account's symbol turns (`menus::watch_symbols`).
//!
//! The same goes for the words of a row with a symbol: the menu library changes them in a way that does nothing for
//! such a row on Linux, so "Refreshing…" stayed on the row when the sync was over (found in the running app's menu
//! on 2026-12-26). The words are set on the row's entry here too, whenever they are other words than before.
//!
//! The libraries are the ones the menu-bar icon is made with and are in the program already; they are asked for
//! their functions by name. Where one of them or the menu is not found, the rows stay without symbols.
#![allow(unsafe_code)] // (GTK's and dbusmenu's own functions, called as C)

use std::{
    ffi::{c_char, c_int, c_void},
    sync::OnceLock,
};

use libloading::{Library, Symbol};

use crate::menus::Row;

/// GLib's list: one link of it.
#[repr(C)]
struct List {
    data: *mut c_void,
    next: *mut List,
    previous: *mut List,
}

struct Libraries {
    gtk: Library,
    gobject: Library,
    glib: Library,
    /// What turns GTK's menus into what the desktop is told, and the entries themselves.
    parser: Library,
    entries: Library,
}

fn libraries() -> Option<&'static Libraries> {
    static LIBRARIES: OnceLock<Option<Libraries>> = OnceLock::new();
    LIBRARIES
        .get_or_init(|| {
            // SAFETY: system libraries that are in the program already (the window and the menu-bar icon are made
            // with them); opening them again by name only hands them out.
            let open = |name: &str| unsafe { Library::new(name) }.inspect_err(|error| log::warn!("[tray] {name} is not there ({error}): the menu's rows have no symbols")).ok();
            Some(Libraries { gtk: open("libgtk-3.so.0")?, gobject: open("libgobject-2.0.so.0")?, glib: open("libglib-2.0.so.0")?, parser: open("libdbusmenu-gtk3.so.4")?, entries: open("libdbusmenu-glib.so.4")? })
        })
        .as_ref()
}

/// The members of one of GLib's lists, and the list given back.
///
/// # Safety
/// `list` is a list GLib made, or null, and it is the caller's to free.
unsafe fn members(libraries: &Libraries, list: *mut List) -> Vec<*mut c_void> {
    let mut members = Vec::new();
    let mut link = list;
    // SAFETY: each link is read while the list is still there; it is freed once, afterwards.
    unsafe {
        while !link.is_null() {
            members.push((*link).data);
            link = (*link).next;
        }
        if let Ok(free) = libraries.glib.get::<unsafe extern "C" fn(*mut List)>(b"g_list_free\0") {
            free(list);
        }
    }
    members
}

/// The rows of the menu-bar menu as GTK has them: the menu among the program's windows whose rows are as many as
/// `separators`, with a separator wherever `separators` says one is.
fn rows(libraries: &Libraries, separators: &[bool]) -> Option<Vec<*mut c_void>> {
    // SAFETY: GTK's own functions with the arguments they are declared with, on the main thread (the caller's
    // promise); the widgets they return belong to GTK and are only passed on to GTK again, at once.
    unsafe {
        let toplevels: Symbol<unsafe extern "C" fn() -> *mut List> = libraries.gtk.get(b"gtk_window_list_toplevels\0").ok()?;
        let child_of: Symbol<unsafe extern "C" fn(*mut c_void) -> *mut c_void> = libraries.gtk.get(b"gtk_bin_get_child\0").ok()?;
        let children_of: Symbol<unsafe extern "C" fn(*mut c_void) -> *mut List> = libraries.gtk.get(b"gtk_container_get_children\0").ok()?;
        let menu_type: Symbol<unsafe extern "C" fn() -> usize> = libraries.gtk.get(b"gtk_menu_get_type\0").ok()?;
        let separator_type: Symbol<unsafe extern "C" fn() -> usize> = libraries.gtk.get(b"gtk_separator_menu_item_get_type\0").ok()?;
        let is_a: Symbol<unsafe extern "C" fn(*mut c_void, usize) -> c_int> = libraries.gobject.get(b"g_type_check_instance_is_a\0").ok()?;
        let (menu, separator) = (menu_type(), separator_type());
        for window in members(libraries, toplevels()) {
            let child = child_of(window);
            if child.is_null() || is_a(child, menu) == 0 {
                continue;
            }
            let rows = members(libraries, children_of(child));
            if rows.len() == separators.len() && rows.iter().zip(separators).all(|(row, wanted)| (is_a(*row, separator) != 0) == *wanted) {
                return Some(rows);
            }
        }
    }
    None
}

/// Tells the desktop the rows' symbols and, where they changed, their words. The menu is told from the program's
/// other menus by its rows: as many as given, with its separators where they are given. True if it was found. (On
/// the main thread.)
pub fn show(wanted: &[Row]) -> bool {
    let Some(libraries) = libraries() else { return false };
    let separators: Vec<bool> = wanted.iter().map(|row| matches!(row, Row::Separator)).collect();
    let Some(rows) = rows(libraries, &separators) else { return false };
    // SAFETY: dbusmenu's own functions with the arguments they are declared with; the entry belongs to the row and
    // is only passed on, the picture's bytes and the words are copied by the calls.
    unsafe {
        let Ok(entry_of) = libraries.parser.get::<unsafe extern "C" fn(*mut c_void) -> *mut c_void>(b"dbusmenu_gtk_parse_get_cached_item\0") else { return false };
        let Ok(set_bytes) = libraries.entries.get::<unsafe extern "C" fn(*mut c_void, *const c_char, *const u8, usize) -> c_int>(b"dbusmenu_menuitem_property_set_byte_array\0") else { return false };
        let Ok(set_words) = libraries.entries.get::<unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int>(b"dbusmenu_menuitem_property_set\0") else { return false };
        for (row, wanted) in rows.iter().zip(wanted) {
            let Row::Symbol { picture, words } = wanted else { continue };
            let entry = entry_of(*row);
            if entry.is_null() {
                continue;
            }
            if let Some(picture) = picture {
                set_bytes(entry, c"icon-data".as_ptr(), picture.as_ptr(), picture.len());
            }
            // (in what the desktop is told, an underscore marks the letter that opens the row from the keyboard:
            // one that is meant as itself, as in an address, is doubled)
            if let Some(words) = words.as_ref().and_then(|words| std::ffi::CString::new(words.replace('_', "__")).ok()) {
                set_words(entry, c"label".as_ptr(), words.as_ptr());
            }
        }
    }
    true
}
