//! The Pro Version (1.0.6, a thank-you for donors): Herbert, the courier unicorn, lives in the side panel. He is
//! created when the Pro Version is on and gone, with his timers, when it is off. The adapter turns every state of
//! the bridge into his mood and reactions; he gets states and counts, never an event's content.
//!
//! 2.0.0: he has two cards. The simple one is he himself in the page (crate::herbert). The other is drawn in glass
//! by the graphics card, outside the page, and shown in the same place (crate::glass_card); there the program that
//! draws him asks the app for the same states by itself.
//!
//! Upstream: src/renderer/renderer.js (mountHerbert, fitHerbert).

use serde_json::Value as Json;

#[cfg(feature = "herbert")]
mod with_herbert {
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };

    use serde_json::Value as Json;
    use web_sys::HtmlElement;

    use crate::{
        dom::{Short, first_in, maybe, on, spawn, window},
        glass_card,
        herbert::{Herbert, Options, bridge::Bridge},
        json::Read,
    };

    thread_local! {
        static HERBERT: RefCell<Option<(Herbert, Rc<Bridge>)>> = const { RefCell::new(None) };
        static LISTENING: Cell<bool> = const { Cell::new(false) };
        /// The Pro Version is on (he is there, in one of his two cards, or about to be).
        static PRO: Cell<bool> = const { Cell::new(false) };
        /// The app is being asked which of his two cards it is; none is put up meanwhile.
        static ASKING: Cell<bool> = const { Cell::new(false) };
    }

    /// His card's full height, the least it is shown with, and the margins above and below it (styles.css).
    const FULL: f64 = 250.0;
    const LEAST: f64 = 60.0;
    const MARGINS: i32 = 18;

    fn herbert() -> Option<(Herbert, Rc<Bridge>)> {
        HERBERT.with_borrow(Clone::clone)
    }

    pub fn fit() {
        let Some(home) = maybe("herbert-home") else { return };
        let simple = herbert();
        if simple.is_none() && !glass_card::active() {
            return;
        }
        let Some(sidebar) = home.parent_element() else { return };
        let (Some(list), Some(top), Some(footer)) = (first_in(&sidebar, ".nav-list"), first_in(&sidebar, ".nav-top"), first_in(&sidebar, ".nav-footer")) else { return };
        let _ = list.style().set_property("flex", "0 0 auto"); // its content height, not the stretched box
        let room = sidebar.client_height() - top.offset_height() - list.offset_height() - footer.offset_height();
        let _ = list.style().set_property("flex", "");
        // His card takes the room there is, up to its 250 px (and its 18 px of margin), and he becomes smaller
        // with it; with less than 60 px for the card he is gone for now. (Both of his cards.)
        let high = f64::from(room - MARGINS).min(FULL);
        home.hide(high < LEAST);
        match simple {
            Some((herbert, _)) if high >= LEAST => {
                herbert.set_fit(high / FULL);
            }
            Some(_) => {}
            // (his card in glass: the page says where it stands, and it is drawn for that place)
            None => glass_card::place((high >= LEAST).then_some(high)),
        }
    }

    /// His simple card: he himself, in the page.
    fn mount_simple(home: &HtmlElement) {
        home.hide(false);
        // 1.0.6: chattier — when nothing happens he says something kind every minute, and a line stays up to a minute
        // (a click anywhere in the window takes it away once it has been read; news from the bridge replaces it).
        // 2.0.0: with his surroundings (flowers, snow, feasts, the night sky), unless `herbert-nature` is set to `off` in
        // the window's storage: the comparison with the 1.0.x window sets it, which has none of that.
        let nature = crate::dom::stored("herbert-nature").as_deref() != Some("off");
        let herbert = Herbert::create(home, Options { encourage_every: 60.0 * 1000.0, life_every: 4.0 * 60.0 * 1000.0, bubble_hold: 60.0 * 1000.0, nature, ..Options::default() });
        let bridge = Rc::new(Bridge::new(herbert.clone()));
        HERBERT.set(Some((herbert, bridge)));
    }

    /// The app has said which of his two cards it is: that one is put up, and the other taken away if it is there.
    fn choose(glass: bool) {
        let Some(home) = maybe("herbert-home") else { return };
        // (the Pro Version was switched off while the app was asked)
        if !PRO.get() {
            return;
        }
        if glass {
            if let Some((herbert, _)) = HERBERT.take() {
                herbert.destroy();
            }
            home.hide(false);
            glass_card::start(&home, || {});
            fit();
            // (and once more when the page has settled: a side panel that is only now being shown has no height yet)
            crate::dom::after(80, fit);
        } else if herbert().is_none() {
            glass_card::stop();
            mount_simple(&home);
            // (he has heard nothing of the accounts yet: the window is drawn anew, and tells him)
            #[cfg(feature = "window")]
            crate::window::refresh();
        }
    }

    fn ask() {
        if !ASKING.replace(true) {
            spawn(async {
                let glass = glass_card::wanted().await;
                ASKING.set(false);
                choose(glass);
            });
        }
    }

    pub fn mount(state: &Json) {
        if !LISTENING.replace(true) {
            on(&window(), "resize", |_| fit());
        }
        let Some(home) = maybe("herbert-home") else { return };
        PRO.set(state.truthy("proUnlocked"));
        if !PRO.get() {
            if let Some((herbert, _)) = HERBERT.take() {
                herbert.destroy();
            }
            glass_card::stop();
            home.hide(true);
            return;
        }
        if herbert().is_some() || glass_card::active() {
            return;
        }
        // 2.0.0: in the app his card may be drawn in glass (Settings → Pro Version → Herbert in Liquid Glass):
        // the app says whether it is. A page without the app (the comparisons) has his simple card.
        if crate::api::in_app() {
            ask();
        } else {
            mount_simple(&home);
        }
    }

    /// The app says that his card may be another now: glass was switched on or off, the program that draws it
    /// has ended, or the window is shown again (the program rests while nobody sees the window).
    pub fn changed() {
        if PRO.get() {
            ask();
        }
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

/// The app says that his card may be another now (drawn in glass, or the simple one).
pub fn changed() {
    #[cfg(feature = "herbert")]
    with_herbert::changed();
}
