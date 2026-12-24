//! Herbert's card in glass, as the page shows it (2.0.0): Settings → Pro Version → "Herbert in Liquid Glass".
//!
//! The card is drawn outside the page, by rust-glass on the graphics card (crates/glass, started by the app:
//! crates/app/src/glass.rs has the words). What is drawn is a strip of the side panel: as wide as the panel, from 96
//! px above his card (where his speech bubble rises when the card is low) to 24 px below it. The page says where
//! the card stands, and shows the pictures it gets back on a canvas that lies over that strip. The pictures are
//! clear wherever there is nothing but the panel's purple, so the page shows through there; and the canvas takes no
//! clicks, so everything under it works as before. What happens in the window (where the pointer is, a press, a
//! letter typed) is told to the app, for him to see.

use std::cell::{Cell, RefCell};

use serde_json::{Value as Json, json};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::HtmlElement;

use crate::dom::{Short, after, document, js_get, on, on_capture, spawn, window};

/// How much of the panel above his card and below it belongs to the strip (crates/glass/src/card.rs: HEAD, FOOT).
const HEAD: f64 = 96.0;
const FOOT: f64 = 24.0;
/// The pointer's place is told this often at most, in milliseconds.
const POINTER_EVERY: i32 = 30;

struct Card {
    home: HtmlElement,
    canvas: HtmlElement,
    /// Lies over his speech bubble, so that a click on it does not reach what is under it.
    catcher: HtmlElement,
    context: JsValue,
    /// The places said so far, the last ones: each with the canvas's place for it (left, bottom, width, height in
    /// px of the side panel) and where its strip begins from the panel's top. A picture says which it was drawn for.
    places: Vec<(u32, [f64; 4], f64)>,
    /// What was last said (without its number), not to say the same place twice.
    said: Option<Json>,
    /// Where the strip begins in the window, in px: the pointer's place is counted from there.
    origin: (f64, f64),
    /// The pointer's place that is still to be told, and whether its telling is under way.
    pointer: Option<(f64, f64)>,
    telling: bool,
}

thread_local! {
    static CARD: RefCell<Option<Card>> = const { RefCell::new(None) };
    /// Which run of pictures this is: an older run ends when it sees a newer one.
    static RUN: Cell<u32> = const { Cell::new(0) };
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    static NUMBER: Cell<u32> = const { Cell::new(0) };
    static LISTENING: Cell<bool> = const { Cell::new(false) };
}

/// A function of a JavaScript object, called.
fn js_call(object: &JsValue, name: &str, args: &[JsValue]) -> JsValue {
    let Ok(function) = js_get(object, name).dyn_into::<js_sys::Function>() else { return JsValue::UNDEFINED };
    function.apply(object, &args.iter().collect::<js_sys::Array>()).unwrap_or(JsValue::UNDEFINED)
}

fn tell(what: Json) {
    spawn(async move {
        let _ = crate::call!("herbertGlassSaw", what).await;
    });
}

/// His card is shown in glass.
pub fn active() -> bool {
    CARD.with_borrow(Option::is_some)
}

/// Asks the app whether his card is drawn in glass (and says, if a place is given, where it stands).
pub async fn wanted() -> bool {
    crate::api::in_app() && crate::call!("herbertGlass", Json::Null).await.is_ok_and(|answer| answer == true)
}

/// Puts the canvas into the side panel, over his card's home, and begins to fetch the pictures. `ended`: called
/// when no more pictures come (the program that draws them has ended).
pub fn start(home: &HtmlElement, ended: fn()) {
    let Some(panel) = home.parent_element() else { return };
    if !active() {
        let make = |tag: &str, class: &str| -> Option<HtmlElement> {
            let made: HtmlElement = document().create_element(tag).ok()?.dyn_into().ok()?;
            made.set_class_name(class);
            made.attr("aria-hidden", "true");
            panel.append_child(&made).ok()?;
            Some(made)
        };
        let (Some(canvas), Some(catcher)) = (make("canvas", "herbert-glass"), make("div", "herbert-glass-bubble")) else { return };
        catcher.hide(true);
        let context = js_call(&canvas, "getContext", &["2d".into()]);
        home.class("is-glass", true);
        CARD.set(Some(Card { home: home.clone(), canvas, catcher, context, places: Vec::new(), said: None, origin: (0.0, 0.0), pointer: None, telling: false }));
    }
    listen();
    resume(ended);
}

/// Fetches the pictures (again): from the beginning, the whole picture first.
pub fn resume(ended: fn()) {
    if !active() {
        return;
    }
    CARD.with_borrow_mut(|card| {
        if let Some(card) = card {
            card.said = None;
        }
    });
    if !RUNNING.replace(true) {
        let run = RUN.get() + 1;
        RUN.set(run);
        spawn(pictures(run, ended));
    }
}

/// Takes the canvas away (his simple card takes its place, or the Pro Version is off).
pub fn stop() {
    RUN.set(RUN.get() + 1);
    RUNNING.set(false);
    if let Some(card) = CARD.take() {
        card.canvas.remove();
        card.catcher.remove();
        card.home.class("is-glass", false);
        let _ = card.home.style().remove_property("height");
        points(false);
        spawn(async {
            let _ = crate::call!("herbertGlass", Json::Null).await;
        });
    }
}

/// His card is this high now (none: there is no room for it, it is not shown). The app is told where it stands.
/// A window that nobody sees (minimized, or wholly behind others) has no card to draw either.
pub fn place(high: Option<f64>) {
    let high = high.filter(|_| !document().hidden());
    let said = CARD.with_borrow_mut(|card| {
        let card = card.as_mut()?;
        let place = match high {
            Some(high) => {
                let _ = card.home.style().set_property("height", &format!("{high}px"));
                let panel = card.home.parent_element()?;
                let (around, tile) = (panel.get_bounding_client_rect(), card.home.get_bounding_client_rect());
                let (wide, panel_high) = (f64::from(panel.client_width()), f64::from(panel.client_height()));
                let top = tile.top() - around.top() - HEAD;
                let strip_high = HEAD + tile.height() + FOOT;
                card.origin = (around.left(), around.top() + top);
                let dark = document().document_element().and_then(|root| root.get_attribute("data-theme")).as_deref() == Some("dark");
                Some((json!({ "width": wide, "tile": [tile.left() - around.left(), HEAD, tile.width(), tile.height()], "panel": [top, panel_high], "pixels": window().device_pixel_ratio(), "dark": dark }), [0.0, panel_high - top - strip_high, wide, strip_high], top))
            }
            None => None,
        };
        let plain = place.as_ref().map_or(Json::Null, |place| place.0.clone());
        if card.said.as_ref() == Some(&plain) {
            return None;
        }
        card.said = Some(plain);
        Some(match place {
            Some((mut place, canvas, top)) => {
                let number = NUMBER.get() + 1;
                NUMBER.set(number);
                place["number"] = json!(number);
                card.places.push((number, canvas, top));
                if card.places.len() > 12 {
                    card.places.remove(0);
                }
                place
            }
            None => Json::Null,
        })
    });
    if let Some(place) = said {
        spawn(async move {
            let _ = crate::call!("herbertGlass", place).await;
        });
    }
}

/// The pointer is a hand everywhere while it is on something of his that answers a click.
fn points(on: bool) {
    if let Some(root) = document().document_element() {
        let _ = root.class_list().toggle_with_force("herbert-points", on);
    }
}

/// What happens in the window, told to the app for him to see: where the pointer is, a press and its end, a
/// letter typed, the pointer leaving. (Once, for as long as the page lives; nothing is told while no glass card
/// is shown.)
fn listen() {
    if LISTENING.replace(true) {
        return;
    }
    let at = |event: &web_sys::Event| -> Option<(f64, f64)> {
        let mouse = event.dyn_ref::<web_sys::MouseEvent>()?;
        CARD.with_borrow(|card| card.as_ref().map(|card| (f64::from(mouse.client_x()) - card.origin.0, f64::from(mouse.client_y()) - card.origin.1)))
    };
    on(&window(), "pointermove", move |event| {
        let Some(place) = at(&event) else { return };
        let begin = CARD.with_borrow_mut(|card| {
            let Some(card) = card else { return false };
            card.pointer = Some(place);
            !std::mem::replace(&mut card.telling, true)
        });
        if begin {
            after(POINTER_EVERY, || {
                let place = CARD.with_borrow_mut(|card| {
                    let card = card.as_mut()?;
                    card.telling = false;
                    card.pointer.take()
                });
                if let Some((x, y)) = place {
                    tell(json!({ "pointer": [x, y] }));
                }
            });
        }
    });
    on_capture(&window(), "pointerdown", move |event| {
        // (the edge the side panel is dragged by is not his business: a double click there puts the panel back)
        if crate::dom::target(&event).is_some_and(|target| target.up(".sidebar-resizer").is_some()) {
            return;
        }
        if let Some((x, y)) = at(&event) {
            tell(json!({ "down": [x, y] }));
        }
    });
    on_capture(&window(), "pointerup", |_| {
        if active() {
            tell(json!({ "up": true }));
        }
    });
    on_capture(&window(), "pointercancel", |_| {
        if active() {
            tell(json!({ "up": true }));
        }
    });
    on(&window(), "blur", |_| {
        if active() {
            tell(json!({ "left": true }));
        }
    });
    on(&document(), "pointerleave", |_| {
        if active() {
            tell(json!({ "left": true }));
        }
    });
    // (a window that nobody sees any more, or that is seen again: pro.rs says anew where his card stands)
    on(&document(), "visibilitychange", |_| crate::pro::fit());
    on_capture(&window(), "keydown", |event| {
        if !active() {
            return;
        }
        // (what is typed into a password field is nobody's business, not even his)
        let secret = crate::dom::target(&event).is_some_and(|target| target.get_attribute("type").as_deref() == Some("password"));
        let Some(key) = js_get(&event, "key").as_string().filter(|key| key.chars().count() == 1 && !secret) else { return };
        tell(json!({ "typed": key }));
    });
}

/// Fetches picture after picture from the app and shows each, until the program that draws them has ended or a
/// newer run has begun.
async fn pictures(run: u32, ended: fn()) {
    let mut whole = true;
    loop {
        let tauri = js_get(&window(), "__TAURI_INTERNALS__");
        let asked = js_call(&tauri, "invoke", &["glass_frame".into(), js_sys::JSON::parse(&json!({ "whole": whole }).to_string()).unwrap_or(JsValue::NULL)]);
        let answer = match asked.dyn_into::<js_sys::Promise>() {
            Ok(promise) => JsFuture::from(promise).await.ok(),
            Err(_) => None,
        };
        if RUN.get() != run {
            return;
        }
        let over = match answer.and_then(|answer| answer.dyn_into::<js_sys::ArrayBuffer>().ok()) {
            Some(buffer) => {
                whole = false;
                show(&buffer)
            }
            // (the app does not answer as it should: no more pictures)
            None => true,
        };
        if over {
            RUNNING.set(false);
            ended();
            return;
        }
    }
}

/// One answer of the app: forty-eight bytes that say what it is (crates/app/src/glass.rs: `answer`), then the
/// pixels of the part of the picture that is new. True: no more pictures come.
fn show(buffer: &js_sys::ArrayBuffer) -> bool {
    if buffer.byte_length() < 48 {
        return true;
    }
    let mut head = [0u8; 48];
    js_sys::Uint8Array::new_with_byte_offset_and_length(buffer, 0, 48).copy_to(&mut head);
    let number = |at: usize| u32::from_le_bytes([head[at * 4], head[at * 4 + 1], head[at * 4 + 2], head[at * 4 + 3]]);
    let fraction = |at: usize| f64::from(f32::from_le_bytes([head[at * 4], head[at * 4 + 1], head[at * 4 + 2], head[at * 4 + 3]]));
    let (kind, place, size, part) = (number(0), number(1), (number(2), number(3)), (number(4), number(5), number(6), number(7)));
    if kind & 4 != 0 {
        return true;
    }
    CARD.with_borrow(|card| {
        let Some(card) = card else { return };
        let canvas: &JsValue = card.canvas.as_ref();
        let known = card.places.iter().find(|known| known.0 == place);
        if part.2 > 0 && part.3 > 0 && buffer.byte_length() == 48 + part.2 * part.3 * 4 {
            // (the canvas takes the picture's size; that clears it, and a picture of another size comes whole)
            if js_get(canvas, "width").as_f64() != Some(f64::from(size.0)) || js_get(canvas, "height").as_f64() != Some(f64::from(size.1)) {
                let _ = js_sys::Reflect::set(canvas, &"width".into(), &size.0.into());
                let _ = js_sys::Reflect::set(canvas, &"height".into(), &size.1.into());
            }
            // (where the canvas lies for the place this picture was drawn for: held at the panel's foot, so that
            // it goes with the accounts under it when the window's height is dragged)
            if let Some((_, [left, bottom, wide, high], _)) = known {
                let style = card.canvas.style();
                for (name, value) in [("left", left), ("bottom", bottom), ("width", wide), ("height", high)] {
                    let _ = style.set_property(name, &format!("{value}px"));
                }
            }
            let pixels = js_sys::Uint8ClampedArray::new_with_byte_offset_and_length(buffer, 48, part.2 * part.3 * 4);
            let maker: js_sys::Function = js_get(&window(), "ImageData").unchecked_into();
            let made = js_sys::Reflect::construct(&maker, &js_sys::Array::of3(&pixels, &part.2.into(), &part.3.into()));
            if let Ok(image) = made {
                js_call(&card.context, "putImageData", &[image, part.0.into(), part.1.into()]);
            }
        }
        // His speech bubble's place, in px of the side panel.
        let bubble = (kind & 1 != 0).then(|| [fraction(8), fraction(9), fraction(10), fraction(11)]);
        match (bubble, known) {
            (Some([x, y, wide, high]), Some((_, _, top))) => {
                let style = card.catcher.style();
                for (name, value) in [("left", x), ("top", top + y), ("width", wide), ("height", high)] {
                    let _ = style.set_property(name, &format!("{value}px"));
                }
                card.catcher.hide(false);
            }
            (None, _) => card.catcher.hide(true),
            _ => {}
        }
    });
    points(kind & 2 != 0);
    false
}
