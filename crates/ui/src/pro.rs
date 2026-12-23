//! The Pro Version (1.0.6, a thank-you for donors): Herbert, the courier unicorn, lives in the side panel. He is
//! created when the Pro Version is on and gone, with his timers, when it is off. The adapter turns every state of
//! the bridge into his mood and reactions; he gets states and counts, never an event's content.
//!
//! Upstream: src/renderer/renderer.js (mountHerbert, fitHerbert).

use serde_json::Value as Json;

#[cfg(feature = "herbert")]
mod with_herbert {
    use std::{cell::RefCell, rc::Rc};

    use serde_json::Value as Json;

    use crate::{
        dom::{Short, first_in, maybe, on, window},
        herbert::{Herbert, Options, bridge::Bridge},
        json::Read,
    };

    thread_local! {
        static HERBERT: RefCell<Option<(Herbert, Rc<Bridge>)>> = const { RefCell::new(None) };
        static LISTENING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// His card's full height, the least it is shown with, and the margins above and below it (styles.css).
    const FULL: f64 = 250.0;
    const LEAST: f64 = 60.0;
    const MARGINS: i32 = 18;

    fn herbert() -> Option<(Herbert, Rc<Bridge>)> {
        HERBERT.with_borrow(Clone::clone)
    }

    pub fn fit() {
        let Some((herbert, _)) = herbert() else { return };
        let Some(home) = maybe("herbert-home") else { return };
        let Some(sidebar) = home.parent_element() else { return };
        let (Some(list), Some(top), Some(footer)) = (first_in(&sidebar, ".nav-list"), first_in(&sidebar, ".nav-top"), first_in(&sidebar, ".nav-footer")) else { return };
        let _ = list.style().set_property("flex", "0 0 auto"); // its content height, not the stretched box
        let room = sidebar.client_height() - top.offset_height() - list.offset_height() - footer.offset_height();
        let _ = list.style().set_property("flex", "");
        // His card takes the room there is, up to its 250 px (and its 18 px of margin), and he becomes smaller
        // with it; with less than 60 px for the card he is gone for now. (The glass window does the same.)
        let high = f64::from(room - MARGINS).min(FULL);
        home.hide(high < LEAST);
        if high >= LEAST {
            herbert.set_fit(high / FULL);
        }
    }

    pub fn mount(state: &Json) {
        if !LISTENING.replace(true) {
            on(&window(), "resize", |_| fit());
        }
        let Some(home) = maybe("herbert-home") else { return };
        if !state.truthy("proUnlocked") {
            if let Some((herbert, _)) = HERBERT.take() {
                herbert.destroy();
            }
            home.hide(true);
            return;
        }
        if herbert().is_some() {
            return;
        }
        home.hide(false);
        // 1.0.6: chattier — when nothing happens he says something kind every minute, and a line stays up to a minute
        // (a click anywhere in the window takes it away once it has been read; news from the bridge replaces it).
        // 2.0.0: with his surroundings (flowers, snow, feasts, the night sky), unless `herbert-nature` is set to `off` in
        // the window's storage: the comparison with the 1.0.x window sets it, which has none of that.
        let nature = crate::dom::stored("herbert-nature").as_deref() != Some("off");
        let herbert = Herbert::create(&home, Options { encourage_every: 60.0 * 1000.0, life_every: 4.0 * 60.0 * 1000.0, bubble_hold: 60.0 * 1000.0, nature, ..Options::default() });
        let bridge = Rc::new(Bridge::new(herbert.clone()));
        HERBERT.set(Some((herbert, bridge)));
    }

    pub fn update(accounts: &Json) {
        if let Some((_, bridge)) = herbert() {
            bridge.update(Bridge::facts_from_bridge_state(accounts));
        }
    }

    pub fn update_available() {
        if let Some((_, bridge)) = herbert() {
            bridge.update_available();
        }
    }

    pub fn pro_unlocked() {
        if let Some((_, bridge)) = herbert() {
            bridge.pro_unlocked();
        }
    }
}

/// Creates him when the Pro Version is on, takes him away when it is off. `state`: the selected account's state.
pub fn mount(_state: &Json) {
    #[cfg(feature = "herbert")]
    with_herbert::mount(_state);
}

/// Every state the app sends: his mood and reactions follow. `accounts`: the app state's list of accounts.
pub fn update(_accounts: &Json) {
    #[cfg(feature = "herbert")]
    with_herbert::update(_accounts);
}

/// His frame takes the room the pages and the accounts leave: up to its full 250 px, smaller with less room, and
/// none for now with less than 60 px.
pub fn fit() {
    #[cfg(feature = "herbert")]
    with_herbert::fit();
}

/// An update is ready: he tells it once per run.
pub fn update_available() {
    #[cfg(feature = "herbert")]
    with_herbert::update_available();
}

/// The Pro Version was just unlocked.
pub fn pro_unlocked() {
    #[cfg(feature = "herbert")]
    with_herbert::pro_unlocked();
}
