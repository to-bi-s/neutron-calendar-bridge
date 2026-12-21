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
        herbert::{Herbert, Options, Size, bridge::Bridge},
        json::Read,
    };

    thread_local! {
        static HERBERT: RefCell<Option<(Herbert, Rc<Bridge>)>> = const { RefCell::new(None) };
        static LISTENING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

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
        let size = if room >= 270 {
            Some(Size::Normal)
        } else if room >= 170 {
            Some(Size::Compact)
        } else {
            None
        };
        home.hide(size.is_none());
        if let Some(size) = size {
            herbert.set_size(size);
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

/// His frame takes the room the pages and the accounts leave: full (250 px), compact (150 px), or none for now.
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
