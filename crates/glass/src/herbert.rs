//! Herbert's card in the side panel. (So far its place; his drawing in glass comes next.)

use rust_glass::prelude::*;

/// His card: the evening sky of his card in the simple window, for the glass that is to come.
pub fn card(ui: &mut Ui, place: Rect, dark: bool) {
    let card = place.shrink2(vec2(0.0, 8.0));
    let (top, bottom) = if dark { (0x4a3fa0, 0x2a1f66) } else { (0x6f63c9, 0x44389a) };
    ui.painter().gradient(card, 16.0, Color::hex(top), Color::hex(bottom), vec2(0.0, 1.0));
}
