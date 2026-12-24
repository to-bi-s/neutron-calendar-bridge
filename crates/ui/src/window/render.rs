//! The window, drawn from what the app says: every time something changed, and every 15 seconds.
//!
//! Upstream: src/renderer/renderer.js (applyLanguage, renderState, requestRender).

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use serde_json::Value as Json;

use super::{
    accounts::{account_name, render_account_switcher, render_nav_accounts, render_nav_tabs, render_settings_accounts, set_status_pills},
    calendars::{redraw_calendar_list, render_calendars},
    elements::els,
    overview::render_overview,
    settings::{forget_languages, render_app_language, render_invitations, render_new_calendar_address, render_update},
    setup::{render_caldav_login, render_calendar_app, render_clients},
    sign_in::{auth_target, render_human_verification, render_sign_in_prompt, render_view},
    state::{self, account_by_id, accounts_of, selected_account},
    theme::{apply_theme, show_theme_choice, theme_preference},
    util::{content, field, or_text, relative_time, run},
};
use crate::{
    call,
    dom::{Short, escape_html, query_all, spawn},
    i18n,
    json::{Read, is_truthy},
    t,
};

thread_local! {
    /// Whether the password for the calendar apps is shown in full on the Setup page (else as dots).
    static CALDAV_PASSWORD_VISIBLE: Cell<bool> = const { Cell::new(false) };
    /// The language the window's texts are in.
    static LOADED_LANGUAGE: RefCell<Option<String>> = const { RefCell::new(None) };
    static RENDER_PENDING: Cell<bool> = const { Cell::new(false) };
    static RENDER_RUNNING: Cell<bool> = const { Cell::new(false) };
}

/// The eye next to the password: shown, or dots again.
pub fn toggle_caldav_password() {
    CALDAV_PASSWORD_VISIBLE.set(!CALDAV_PASSWORD_VISIBLE.get());
}

/// 0.32: the window's language follows the bridge's; the static markup is translated in place.
async fn apply_language(bridge_state: &Json) -> Result<(), String> {
    let language = or_text(&bridge_state["language"], "en");
    if LOADED_LANGUAGE.with_borrow(|loaded| loaded.as_deref() == Some(&language)) {
        return Ok(());
    }
    let translations = call!("getTranslations").await?;
    let catalog: HashMap<String, String> =
        translations["catalog"].as_object().map(|catalog| catalog.iter().filter_map(|(text, translation)| Some((text.clone(), translation.as_str()?.to_string()))).collect()).unwrap_or_default();
    i18n::set_catalog(translations.s("language"), catalog, &or_text(&translations["locale"], ""), bridge_state.s("appLanguage") == "system");
    LOADED_LANGUAGE.set(translations["language"].as_str().map(String::from));
    i18n::apply_to_dom(None);
    redraw_calendar_list(); // the calendar list is built again in the new language
    forget_languages();
    // Notes written earlier in the old language and not rebuilt by `render_state`.
    els().calendar_app_error.hide(true);
    Ok(())
}

pub async fn render_state() -> Result<(), String> {
    let app = Rc::new(call!("getBridgeState").await?);
    state::set_app(app.clone());
    let selected = selected_account(&app);
    state::select_account(selected.map_or(Json::Null, |selected| selected["accountId"].clone()));
    let reauth = state::reauth_account_id();
    if is_truthy(&reauth) && account_by_id(&app, &reauth).is_none_or(|account| account.truthy("signedIn")) {
        state::set_reauth_account(Json::Null); // signed in again, or gone
    }
    let target = auth_target(&app, &state::reauth_account_id());
    // The selected account's state (app-wide settings are the same in every account's); the sign-in page's own.
    let bridge_state = [selected, Some(&app["signingIn"]), target.as_ref().map(|target| target.state)].into_iter().flatten().find(|state| is_truthy(state));
    let Some(bridge_state) = bridge_state else { return Ok(()) };
    state::set_bridge_state(bridge_state.clone());
    crate::pro::mount(bridge_state);
    crate::pro::update(&app["accounts"]);
    spawn(async { crate::pro::fit() }); // once this render has laid the panel out
    let auth_state = target.as_ref().map_or(bridge_state, |target| target.state);
    let caldav_details = call!("getCalDAVConfig", selected.map_or(Json::Null, |selected| selected["accountId"].clone())).await?;
    apply_language(bridge_state).await?;
    render_app_language(bridge_state);
    let elements = els();

    render_view(auth_state, target.as_ref());
    // 0.50.2: the password typed into the form is only needed until its sign-in is through. Once the account is
    // signed in, or the sign-in page is not shown, the field is emptied — also when the app itself finished the
    // sign-in (the verification window since 0.49.9), which never passed through the submit handler's own clearing.
    if target.is_none() || auth_state.truthy("signedIn") {
        elements.password.set_value("");
    }
    render_human_verification(&auth_state["pendingHumanVerification"]);
    render_sign_in_prompt(&auth_state["signInPrompt"]);
    set_status_pills(auth_state);
    elements.last_sync.text(&relative_time(&auth_state["lastSuccessfulSyncAt"], false));

    render_nav_tabs(&app);
    render_nav_accounts(&app);
    render_overview(&app);
    render_update(&app["update"]);
    render_settings_accounts(&app);
    render_account_switcher(&elements.setup_account_switcher, &app);
    render_account_switcher(&elements.emails_account_switcher, &app);
    let several = accounts_of(&app).len() > 1;
    elements.calendars_account.hide(!several);
    elements.calendars_account.text(&selected.filter(|_| several).map_or_else(String::new, |selected| account_name(Some(selected))));
    render_calendars(bridge_state.list("calendars"), bridge_state.truthy("signedIn"), selected);
    // 0.49.10: a signed-out account's page has nothing to select.
    elements.calendars_intro.hide(selected.is_some_and(|selected| !bridge_state.truthy("signedIn") && selected.s("health") != "connecting"));
    render_new_calendar_address(bridge_state);
    render_caldav_login(bridge_state);
    render_calendar_app(bridge_state);
    render_clients(bridge_state);
    render_invitations(bridge_state);

    // Version (from the app)
    let version = &bridge_state["appVersion"];
    for node in query_all("[data-app-version]") {
        node.text(&if is_truthy(version) { format!("v{}", content(version)) } else { String::new() });
    }
    for node in query_all("[data-app-version-plain]") {
        node.text(&or_text(version, ""));
    }

    // Connection details (the selected account's principal)
    let caldav = &bridge_state["caldav"];
    let (host, port, username) = (field(caldav, "host"), field(caldav, "port"), field(caldav, "username"));
    elements.detail_host.text(&content(&caldav["host"]));
    elements.detail_port.text(&port);
    elements.detail_username.text(&content(&caldav["username"]));
    // 0.48.8: Thunderbird finds all of the account's calendars from its calendar home.
    elements.thunderbird_username.text(&content(&caldav["username"]));
    elements.thunderbird_location.text(&format!("http://{host}:{port}/calendars/{username}/"));
    // 0.49: other CalDAV apps — the principal URL (where /.well-known/caldav points), host, port, calendar home.
    elements.other_apps_url.text(&format!("http://{host}:{port}{}", field(&caldav_details, "serverPath")));
    elements.other_apps_username.text(&content(&caldav["username"]));
    elements.other_apps_host.text(&content(&caldav["host"]));
    elements.other_apps_port.text(&port);
    elements.other_apps_home.text(&elements.thunderbird_location.text_content().unwrap_or_default());

    let visible = CALDAV_PASSWORD_VISIBLE.get();
    let masked_password = if visible { field(&caldav_details, "password") } else { "\u{2022}".repeat(12) };
    elements.detail_password.html(&format!(
        r#"<span class="password-value"><span id="password-text">{}</span><button type="button" class="password-toggle" id="toggle-password" title="{}">{}</button></span>"#,
        escape_html(&masked_password),
        escape_html(&if visible { t!("Hide Password") } else { t!("Show Password") }),
        if visible { '\u{25CF}' } else { '\u{25CB}' }
    ));

    elements.detail_server_path.text(&content(&caldav_details["serverPath"]));
    elements.detail_security.text(&if caldav.s("security") == "HTTP" { t!("HTTP only on 127.0.0.1") } else { content(&caldav["security"]) });

    // Settings
    apply_theme(bridge_state.s("theme"));
    show_theme_choice(theme_preference());
    elements.open_at_login.set_checked(bridge_state.truthy("openAtLogin"));
    elements.open_at_login_note.text(&or_text(&bridge_state["openAtLoginNote"], ""));
    elements.open_at_login_note.hide(!bridge_state.truthy("openAtLoginNote"));
    elements.setting_poll_interval.set_value(&or_text(&bridge_state["pollIntervalMs"], "60000"));
    elements.setting_lookback.set_value(&or_text(&bridge_state["eventLookbackDays"], "365"));
    elements.setting_lookahead.set_value(&or_text(&bridge_state["eventLookaheadDays"], "730"));

    if target.is_none() {
        elements.auth_error.hide(true);
        elements.dashboard_error.hide(true);
    }
    // (the page is all there now: Herbert's card takes the room it has. His card in glass is put up while the app
    // is asked for the calendars above, and may have found the side panel not yet shown.)
    crate::pro::fit();
    Ok(())
}

/// Re-renders when the bridge reports a change (one render at a time, the last one wins).
pub fn request_render() {
    if RENDER_RUNNING.get() {
        RENDER_PENDING.set(true);
        return;
    }
    RENDER_RUNNING.set(true);
    run(async {
        // (what fails here, the next change or the timer tries again)
        let _ = render_state().await;
        RENDER_RUNNING.set(false);
        if RENDER_PENDING.replace(false) {
            request_render();
        }
    });
}
