//! Rows of the menu-bar menu that do not close it (macOS): Refresh Now. macOS closes a menu on every click and has no
//! switch against it; the one thing AppKit does not dismiss is an item with a view of its own. So such an item gets a
//! view that draws a menu row itself (title, symbol, shortcut, the system's selection highlight) and sends the item's
//! action on the click without ending the menu. Two layers: the highlight (an NSVisualEffectView, what Apple
//! recommends for the views of menu items) and above it a transparent view that draws the rest. Both read what they
//! show from their NSMenuItem when they draw.
//!
//! Where things sit in a row is measured from the system's own rows (macOS 27: a screenshot of the open menu); the
//! system has no way to ask.
//!
//! Upstream: native/menu-spinner/src/menu_spinner.mm of 1.0.x (NCBMenuRowView, NCBRowContentView).
#![allow(unsafe_code)] // (views of AppKit, defined and driven from here)

use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::Rc,
};

use objc2::{
    AllocAnyThread, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::AnyObject,
    sel,
};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSColor, NSCompositingOperation, NSEvent, NSEventModifierFlags, NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSMenu, NSMenuItem,
    NSStringDrawing, NSTrackingArea, NSTrackingAreaOptions, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
};
use objc2_foundation::{NSArray, NSAttributedStringKey, NSDictionary, NSPoint, NSRect, NSRunLoopCommonModes, NSSize, NSString};

/// Where things sit in a row, in points. From the left edge unless it says otherwise.
#[derive(Clone, Copy)]
struct Metrics {
    row_height: f64,
    symbol_x: f64,
    text_x: f64,
    shortcut: Shortcut,
    /// The highlight stops this far before either edge, and its corners are this round.
    highlight_inset: f64,
    corner_radius: f64,
}

#[derive(Clone, Copy)]
enum Shortcut {
    /// As macOS 26 and 27 set them: the modifiers begin in one column, the key is centred in the next. Both from the
    /// right edge.
    Columns { modifiers: f64, key_centre: f64 },
    /// The whole shortcut ends this far before the right edge.
    Flush { inset: f64 },
}

impl Metrics {
    fn of_this_system() -> Self {
        // (macOS 27 is the system that knows `preferredImageVisibility`)
        if NSMenuItem::class().responds_to(sel!(setPreferredImageVisibility:)) {
            Metrics { row_height: 24.0, symbol_x: 14.0, text_x: 40.0, shortcut: Shortcut::Columns { modifiers: 43.0, key_centre: 24.0 }, highlight_inset: 5.0, corner_radius: 8.0 }
        } else {
            // As 1.0.x had them, with the text moved for symbols of 18 points.
            Metrics { row_height: 22.0, symbol_x: 12.0, text_x: 38.0, shortcut: Shortcut::Flush { inset: 14.0 }, highlight_inset: 5.0, corner_radius: 5.0 }
        }
    }
}

struct ContentIvars {
    metrics: Metrics,
    /// Between the click and the action the highlight goes out for a moment, as on a native row.
    blinking: Rc<Cell<bool>>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NeutronMenuRowContent"]
    #[ivars = ContentIvars]
    struct Content;

    impl Content {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// The row underneath takes the mouse.
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            std::ptr::null_mut()
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            self.draw();
        }
    }
);

impl Content {
    fn new(mtm: MainThreadMarker, frame: NSRect, metrics: Metrics, blinking: Rc<Cell<bool>>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ContentIvars { metrics, blinking });
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    fn draw(&self) {
        let Some(item) = self.enclosingMenuItem() else { return };
        let ContentIvars { metrics, blinking } = self.ivars();
        let highlighted = item.isEnabled() && item.isHighlighted() && !blinking.get();
        let bounds = self.bounds();
        let middle = bounds.origin.y + bounds.size.height / 2.0;
        let font = NSFont::menuFontOfSize(0.0);
        let with = |colour: &NSColor| -> Retained<NSDictionary<NSAttributedStringKey, AnyObject>> {
            // SAFETY: the two keys of AppKit, with a font and a colour.
            NSDictionary::from_slices(&[unsafe { NSFontAttributeName }, unsafe { NSForegroundColorAttributeName }], &[font.as_ref(), colour.as_ref()])
        };
        if let Some(symbol) = item.image() {
            let size = symbol.size();
            let place = NSRect::new(NSPoint::new(metrics.symbol_x, middle - size.height / 2.0), size);
            // SAFETY: no hints.
            unsafe { symbol.drawInRect_fromRect_operation_fraction_respectFlipped_hints(place, NSRect::ZERO, NSCompositingOperation::SourceOver, if item.isEnabled() { 1.0 } else { 0.4 }, true, None) };
        }
        let colour = if highlighted {
            NSColor::selectedMenuItemTextColor()
        } else if item.isEnabled() {
            NSColor::labelColor()
        } else {
            NSColor::disabledControlTextColor()
        };
        let words = with(&colour);
        let title = item.title();
        // SAFETY: the attributes are a font and a colour under their keys.
        let size = unsafe { title.sizeWithAttributes(Some(&words)) };
        unsafe { title.drawAtPoint_withAttributes(NSPoint::new(metrics.text_x, middle - size.height / 2.0), Some(&words)) };

        let key = item.keyEquivalent().to_string().to_uppercase();
        if key.is_empty() {
            return;
        }
        let flags = item.keyEquivalentModifierMask();
        let modifiers: String = [(NSEventModifierFlags::Control, '⌃'), (NSEventModifierFlags::Option, '⌥'), (NSEventModifierFlags::Shift, '⇧'), (NSEventModifierFlags::Command, '⌘')]
            .into_iter()
            .filter(|(flag, _)| flags.contains(*flag))
            .map(|(_, sign)| sign)
            .collect();
        let dim = if highlighted {
            NSColor::selectedMenuItemTextColor()
        } else if item.isEnabled() {
            NSColor::secondaryLabelColor()
        } else {
            NSColor::disabledControlTextColor()
        };
        let dim = with(&dim);
        let right = bounds.origin.x + bounds.size.width;
        let draw = |text: &str, x: &dyn Fn(f64) -> f64| {
            let text = NSString::from_str(text);
            // SAFETY: as above.
            let size = unsafe { text.sizeWithAttributes(Some(&dim)) };
            unsafe { text.drawAtPoint_withAttributes(NSPoint::new(x(size.width), middle - size.height / 2.0), Some(&dim)) };
        };
        match metrics.shortcut {
            Shortcut::Columns { modifiers: column, key_centre } => {
                draw(&modifiers, &|_| right - column);
                draw(&key, &|width| right - key_centre - width / 2.0);
            }
            Shortcut::Flush { inset } => draw(&format!("{modifiers}{key}"), &|width| right - inset - width),
        }
    }
}

struct RowIvars {
    blinking: Rc<Cell<bool>>,
    highlight: OnceCell<Retained<NSVisualEffectView>>,
    content: OnceCell<Retained<Content>>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NeutronMenuRow"]
    #[ivars = RowIvars]
    struct Row;

    impl Row {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// Everything that can change what the row shows ends here: the highlight follows the item, the rest is drawn
        /// again.
        #[unsafe(method(setNeedsDisplay:))]
        fn set_needs_display(&self, flag: bool) {
            let _: () = unsafe { msg_send![super(self), setNeedsDisplay: flag] };
            if flag {
                self.follow();
            }
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            if let Some(highlight) = self.ivars().highlight.get() {
                highlight.setHidden(!self.is_highlighted());
            }
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.setNeedsDisplay(true);
        }

        /// Not the menu's business: the row handles its own click.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, _event: &NSEvent) {}

        /// The click: the highlight blinks as on a native row, then the item's action, and the menu is not told to
        /// end, so it stays where it is.
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let point = self.convertPoint_fromView(event.locationInWindow(), None);
            let bounds = self.bounds();
            if point.x >= bounds.origin.x && point.x <= bounds.origin.x + bounds.size.width && point.y >= bounds.origin.y && point.y <= bounds.origin.y + bounds.size.height {
                self.click();
            }
        }

        /// The menu hands key events to the highlighted item's view. Return, Enter and Space press the row as they
        /// would a native item; everything else (arrows, Escape, typing to select) goes on to the menu.
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let key = event.charactersIgnoringModifiers().and_then(|characters| characters.to_string().chars().next());
            if matches!(key, Some('\r' | '\u{3}' | ' ')) {
                self.click();
            } else {
                let _: () = unsafe { msg_send![super(self), keyDown: event] };
            }
        }

        #[unsafe(method(neutronFinishClick))]
        fn finish_click(&self) {
            self.ivars().blinking.set(false);
            self.setNeedsDisplay(true);
            let Some(item) = self.enclosingMenuItem() else { return };
            // SAFETY: the item's own action, sent to its own target, as a click on a native row sends it.
            if let (Some(target), Some(action)) = (item.target(), item.action()) {
                unsafe { NSApplication::sharedApplication(self.mtm()).sendAction_to_from(action, Some(&target), Some(&item)) };
            }
        }

        // For VoiceOver the row is a menu item with its title, that can be pressed.
        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            true
        }

        #[unsafe(method_id(accessibilityRole))]
        fn accessibility_role(&self) -> Retained<NSString> {
            NSString::from_str("AXMenuItem")
        }

        #[unsafe(method_id(accessibilityLabel))]
        fn accessibility_label(&self) -> Retained<NSString> {
            self.enclosingMenuItem().map_or_else(NSString::new, |item| item.title())
        }

        #[unsafe(method(isAccessibilityEnabled))]
        fn is_accessibility_enabled(&self) -> bool {
            self.enclosingMenuItem().is_some_and(|item| item.isEnabled())
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_perform_press(&self) -> bool {
            self.click();
            true
        }
    }
);

impl Row {
    fn new(mtm: MainThreadMarker, metrics: Metrics) -> Retained<Self> {
        let blinking = Rc::new(Cell::new(false));
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(220.0, metrics.row_height));
        let this = Self::alloc(mtm).set_ivars(RowIvars { blinking: blinking.clone(), highlight: OnceCell::new(), content: OnceCell::new() });
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        let fills = NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable;

        let inside = NSRect::new(NSPoint::new(metrics.highlight_inset, 0.0), NSSize::new(frame.size.width - 2.0 * metrics.highlight_inset, frame.size.height));
        let highlight = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), inside);
        highlight.setMaterial(NSVisualEffectMaterial::Selection);
        highlight.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        highlight.setState(NSVisualEffectState::Active);
        highlight.setEmphasized(true);
        highlight.setWantsLayer(true);
        // SAFETY: a layer-backed view has a layer, and a layer has these two properties.
        unsafe {
            let layer: Option<Retained<AnyObject>> = msg_send![&highlight, layer];
            if let Some(layer) = layer {
                let _: () = msg_send![&layer, setCornerRadius: metrics.corner_radius];
                let _: () = msg_send![&layer, setMasksToBounds: true];
            }
        }
        highlight.setHidden(true);
        highlight.setAutoresizingMask(fills);
        this.addSubview(&highlight);

        let content = Content::new(mtm, frame, metrics, blinking);
        content.setAutoresizingMask(fills);
        this.addSubview(&content);

        // SAFETY: the row owns the area and outlives it; no user info.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect,
                Some(&this),
                None,
            )
        };
        this.addTrackingArea(&area);
        let _ = (this.ivars().highlight.set(highlight), this.ivars().content.set(content));
        this
    }

    fn is_highlighted(&self) -> bool {
        self.enclosingMenuItem().is_some_and(|item| item.isEnabled() && item.isHighlighted()) && !self.ivars().blinking.get()
    }

    fn follow(&self) {
        let ivars = self.ivars();
        if let (Some(highlight), Some(content)) = (ivars.highlight.get(), ivars.content.get()) {
            highlight.setHidden(!self.is_highlighted());
            content.setNeedsDisplay(true);
        }
    }

    fn click(&self) {
        let blinking = &self.ivars().blinking;
        if blinking.get() || !self.enclosingMenuItem().is_some_and(|item| item.isEnabled()) {
            return;
        }
        blinking.set(true);
        self.setNeedsDisplay(true);
        // SAFETY: the method is this class's own and takes nothing; the common modes, because an open menu runs the
        // loop in a mode of its own.
        unsafe {
            let modes = NSArray::from_slice(&[NSRunLoopCommonModes]);
            let _: () = msg_send![self, performSelector: sel!(neutronFinishClick), withObject: std::ptr::null::<AnyObject>(), afterDelay: 0.06_f64, inModes: &*modes];
        }
    }
}

thread_local! {
    /// The rows that are in a menu (main thread only), to draw them again when their entry changes.
    static ROWS: RefCell<Vec<Weak<Row>>> = const { RefCell::new(Vec::new()) };
}

/// The entries of a menu that is opening, as it shows them: the title of each item, `None` for a separator.
pub fn titles(menu: &NSMenu) -> Vec<Option<String>> {
    menu.itemArray().iter().map(|item| (!item.isSeparatorItem()).then(|| item.title().to_string())).collect()
}

/// These items of the menu get a row that keeps the menu open (once; a menu built anew has new items).
pub fn keep_open(menu: &NSMenu, which: &[usize]) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let items = menu.itemArray();
    for item in which.iter().filter_map(|&index| items.iter().nth(index)) {
        if item.isSeparatorItem() || item.view().is_some() {
            continue;
        }
        let row = Row::new(mtm, Metrics::of_this_system());
        item.setView(Some(&row));
        ROWS.with(|rows| {
            let mut rows = rows.borrow_mut();
            rows.retain(|row| row.load().is_some());
            rows.push(Weak::from_retained(&row));
        });
    }
}

/// After an entry changed its words or its greying.
pub fn redraw() {
    ROWS.with(|rows| {
        for row in rows.borrow().iter().filter_map(Weak::load) {
            row.setNeedsDisplay(true);
        }
    });
}

/// For the app check: a row as it is drawn, as a PNG, without a menu on the screen. (The highlight needs a window
/// behind it and is not in the picture.)
#[cfg(feature = "trial")]
pub fn picture(title: &str, enabled: bool, width: f64) -> Option<Vec<u8>> {
    let mtm = MainThreadMarker::new()?;
    let metrics = Metrics::of_this_system();
    let item = NSMenuItem::new(mtm);
    item.setTitle(&NSString::from_str(title));
    item.setKeyEquivalent(&NSString::from_str("r"));
    item.setEnabled(enabled);
    let row = Row::new(mtm, metrics);
    item.setView(Some(&row));
    row.setFrameSize(NSSize::new(width, metrics.row_height));
    let bounds = row.bounds();
    // SAFETY: AppKit's own way to draw a view into a picture; file type 4 is PNG.
    unsafe {
        let picture: Option<Retained<AnyObject>> = msg_send![&row, bitmapImageRepForCachingDisplayInRect: bounds];
        let picture = picture?;
        let _: () = msg_send![&row, cacheDisplayInRect: bounds, toBitmapImageRep: &*picture];
        let none = NSDictionary::<NSString, AnyObject>::new();
        let data: Option<Retained<objc2_foundation::NSData>> = msg_send![&picture, representationUsingType: 4_usize, properties: &*none];
        data.map(|data| data.to_vec())
    }
}
