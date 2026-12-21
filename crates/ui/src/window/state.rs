//! What the window knows. 0.36: it shows several accounts. The app state is what the bridge sends (every account in
//! order, and the one being signed in); the bridge state is the selected account's (the Calendars tab chosen, else
//! the first) — app-wide settings are the same in every account's state, so it serves for those too; the account to
//! sign in again is one whose sign-in page was opened from the Overview.
//!
//! Upstream: src/renderer/renderer.js (`state`, accountsOf, accountById, selectedAccount).

use std::{cell::RefCell, rc::Rc};

use serde_json::Value as Json;

use crate::json::Read;

thread_local! {
    static APP: RefCell<Rc<Json>> = RefCell::new(Rc::new(Json::Null));
    static BRIDGE_STATE: RefCell<Rc<Json>> = RefCell::new(Rc::new(Json::Null));
    static SELECTED_ACCOUNT_ID: RefCell<Json> = const { RefCell::new(Json::Null) };
    static REAUTH_ACCOUNT_ID: RefCell<Json> = const { RefCell::new(Json::Null) };
}

/// What the bridge sent last (null before its first answer).
pub fn app() -> Rc<Json> {
    APP.with_borrow(Rc::clone)
}

pub fn set_app(app: Rc<Json>) {
    APP.set(app);
}

/// The selected account's state (null before the first one is known).
pub fn bridge_state() -> Rc<Json> {
    BRIDGE_STATE.with_borrow(Rc::clone)
}

pub fn set_bridge_state(state: Json) {
    BRIDGE_STATE.set(Rc::new(state));
}

/// The selected account's id (null: none chosen, or the one account has none).
pub fn selected_account_id() -> Json {
    SELECTED_ACCOUNT_ID.with_borrow(Json::clone)
}

pub fn select_account(id: Json) {
    SELECTED_ACCOUNT_ID.set(id);
}

pub fn reauth_account_id() -> Json {
    REAUTH_ACCOUNT_ID.with_borrow(Json::clone)
}

pub fn set_reauth_account(id: Json) {
    REAUTH_ACCOUNT_ID.set(id);
}

/// The accounts in order (none while the first one signs in).
pub fn accounts_of(app: &Json) -> &[Json] {
    app.list("accounts")
}

pub fn account_by_id<'a>(app: &'a Json, id: &Json) -> Option<&'a Json> {
    accounts_of(app).iter().find(|account| account.get("accountId") == Some(id))
}

/// The account the Calendars tab, the Setup page and the Emails card show.
pub fn selected_account(app: &Json) -> Option<&Json> {
    account_by_id(app, &selected_account_id()).or_else(|| accounts_of(app).first())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_selected_account_is_the_chosen_one_or_the_first() {
        let app = json!({"accounts": [{"accountId": "a"}, {"accountId": "b"}]});
        select_account(Json::Null);
        assert_eq!(selected_account(&app), Some(&json!({"accountId": "a"})));
        select_account(json!("b"));
        assert_eq!(selected_account(&app), Some(&json!({"accountId": "b"})));
        select_account(json!("gone"));
        assert_eq!(selected_account(&app), Some(&json!({"accountId": "a"})));
        assert_eq!(selected_account(&json!({"accounts": []})), None);
        assert_eq!(selected_account(&Json::Null), None);
        assert_eq!(account_by_id(&app, &json!("b")), Some(&json!({"accountId": "b"})));
        assert_eq!(account_by_id(&app, &Json::Null), None);
        // The tests' one-account service has no id: null finds it.
        assert_eq!(account_by_id(&json!({"accounts": [{"accountId": null}]}), &Json::Null), Some(&json!({"accountId": null})));
    }
}
