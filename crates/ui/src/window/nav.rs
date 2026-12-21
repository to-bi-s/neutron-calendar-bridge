//! The pages and the side panel's tabs.
//!
//! Upstream: src/renderer/renderer.js (Navigation).

use std::cell::RefCell;

use serde_json::Value as Json;

use super::{
    calendars,
    elements::els,
    render::request_render,
    state::{self, account_by_id, selected_account},
};
use crate::dom::{Short, on, query, query_all, target};

thread_local! {
    static CURRENT_PAGE: RefCell<String> = RefCell::new("overview".into());
}

const PAGES: [&str; 5] = ["overview", "calendars", "setup", "settings", "info"];

/// Shows a page; the Calendars page of one account (0.36) also makes that account the selected one.
pub fn navigate_to(page: &str, account_id: Option<&str>) {
    if !PAGES.contains(&page) {
        return;
    }
    // A pinned status popover belongs to the Calendars page.
    calendars::forget_status_popover();
    els().status_popover.hide(true);
    CURRENT_PAGE.set(page.into());
    let account_id = account_id.filter(|id| !id.is_empty());
    if let Some(id) = account_id {
        let id = Json::from(id);
        if account_by_id(&state::app(), &id).is_some() {
            state::select_account(id);
        }
    }
    mark_active_nav_item();
    for page_element in query_all(".nav-page") {
        page_element.hide(page_element.id() != format!("page-{page}"));
    }
    if account_id.is_some() {
        request_render(); // the pages that show one account follow the selection
    }
}

pub fn mark_active_nav_item() {
    let app = state::app();
    let selected = selected_account(&app);
    let current = CURRENT_PAGE.with_borrow(String::clone);
    for item in query_all(".nav-item") {
        let for_account = item.data("account").filter(|id| !id.is_empty());
        let active = item.data("page").as_deref() == Some(&current)
            && match (&for_account, selected) {
                (Some(for_account), Some(selected)) => selected["accountId"].as_str() == Some(for_account),
                _ => true,
            };
        item.class("active", active);
    }
}

pub fn init() {
    // The tabs are built per account (0.36): one listener on the list.
    if let Some(list) = query(".nav-list") {
        on(&list, "click", |event| {
            if let Some(item) = target(&event).and_then(|target| target.up(".nav-item")) {
                navigate_to(&item.data("page").unwrap_or_default(), item.data("account").as_deref());
            }
        });
    }
    // Menu-bar menu: the status line, an account line, Info / Setup / Settings open a given page.
    // (crate::api::listen, in `start`, has the app's side of it.)
}

/// The app asks for a page (for an account).
pub fn navigate_from_app(page: String, account_id: Option<String>) {
    navigate_to(&page, account_id.as_deref());
}
