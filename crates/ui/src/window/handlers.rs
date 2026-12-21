//! What happens on a click or an Enter: signing in, the accounts, and the clicks that are caught on the whole page
//! (links, values to copy, the Setup page's buttons).
//!
//! Upstream: src/renderer/renderer.js (Event handlers: from the sign-in form to the Refresh button; the two listeners
//! on the document near the end).

use serde_json::{Value as Json, json};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Event, HtmlElement, ScrollBehavior, ScrollIntoViewOptions, ScrollLogicalPosition};

use super::{
    accounts::account_name,
    calendars::redraw_calendar_list,
    elements::els,
    nav::navigate_to,
    render::{render_state, request_render, toggle_caldav_password},
    setup::{show_calendar_app_steps, show_manual_setup},
    sign_in::{auth_account_id, auth_state, auth_target, set_verification_auto_open},
    state::{self, account_by_id, accounts_of},
    util::{confirm, run, set_auth_error, set_dashboard_error, trim, with_loading},
};
use crate::{
    call,
    dom::{Short, after, document, first_in, js_get, on, target, window},
    json::{Read, is_truthy},
    t,
};

/// The nearest element upwards from where the event happened that the selector matches.
fn closest(event: &Event, selector: &str) -> Option<HtmlElement> {
    target(event).and_then(|target| target.up(selector))
}

/// The id an element carries (`data-…`), as the state knows ids.
fn id_of(element: &HtmlElement, name: &str) -> Json {
    element.data(name).map_or(Json::Null, Json::from)
}

// 0.36: accounts — adding one, going back, the order, signing one out, choosing the one a page shows.
fn add_account() {
    run(async {
        let added: Result<(), String> = async {
            call!("addAccount").await?;
            render_state().await?;
            let elements = els();
            elements.username.set_value("");
            elements.password.set_value("");
            Ok(())
        }
        .await;
        if let Err(error) = added {
            set_dashboard_error(&error);
        }
    });
}

/// "Sign In Again": the account's sign-in page opens.
fn sign_in_again(event: &Event) {
    if let Some(reauth) = closest(event, "[data-reauth-account]") {
        state::set_reauth_account(id_of(&reauth, "reauthAccount"));
        request_render();
    }
}

/// A click in Settings → Accounts.
async fn settings_account_click(move_: Option<HtmlElement>, sign_out: Option<HtmlElement>, remove: Option<HtmlElement>, reauth: Option<HtmlElement>) -> Result<(), String> {
    let app = state::app();
    if let Some(move_) = move_ {
        let row = move_.up("[data-account]");
        let mut ids: Vec<Json> = accounts_of(&app).iter().map(|account| account["accountId"].clone()).collect();
        let Some(index) = row.and_then(|row| row.data("account")).and_then(|id| ids.iter().position(|other| other.as_str() == Some(&id))) else { return Ok(()) };
        let to = if move_.data("moveAccount").as_deref() == Some("up") { index.checked_sub(1) } else { Some(index + 1) };
        let Some(to) = to.filter(|to| *to < ids.len()) else { return Ok(()) };
        let moved = ids.remove(index);
        ids.insert(to, moved);
        call!("setAccountOrder", ids).await?;
        render_state().await?;
    } else if let Some(sign_out) = sign_out {
        let id = id_of(&sign_out, "signOutAccount");
        let several = accounts_of(&app).len() > 1;
        let confirmed = confirm(&if several {
            t!("Sign {account} out? Its calendars stop syncing until you sign it in again.", account = account_name(account_by_id(&app, &id)))
        } else {
            t!("Sign out of Proton? Calendar.app will stop syncing until you sign back in.")
        });
        if !confirmed {
            return Ok(());
        }
        with_loading(&sign_out, async {
            call!("signOut", id).await?;
            els().dashboard_error.hide(true);
            render_state().await
        })
        .await?;
    } else if let Some(remove) = remove {
        let id = id_of(&remove, "removeAccount");
        if !confirm(&t!(
            "Remove {account} from the bridge? Its local copy, settings and Calendar.app password on this Mac are deleted; its calendars leave Calendar.app with the next refresh. Nothing changes in Proton.",
            account = account_name(account_by_id(&app, &id))
        )) {
            return Ok(());
        }
        with_loading(&remove, async {
            call!("removeAccount", id).await?;
            els().dashboard_error.hide(true);
            render_state().await
        })
        .await?;
    } else if let Some(reauth) = reauth {
        state::set_reauth_account(id_of(&reauth, "reauthAccount"));
        request_render();
    }
    Ok(())
}

/// Signing in and the accounts (in renderer.js: from the sign-in form to the Refresh button).
pub fn listen_to_sign_in_and_accounts() {
    let elements = els();

    on(&elements.login_form, "submit", |event| {
        event.prevent_default();
        run(async {
            let elements = els();
            elements.auth_error.hide(true);

            with_loading(&elements.connect_button, async {
                let signed_in: Result<(), String> = async {
                    if auth_state().truthy("pendingHumanVerification") {
                        call!("cancelHumanVerification").await?;
                        return render_state().await;
                    }
                    set_verification_auto_open(true);
                    call!("signIn", json!({ "username": trim(&elements.username.value()), "password": elements.password.value() }), auth_account_id()).await?;
                    elements.password.set_value("");
                    render_state().await?;
                    set_verification_auto_open(false);
                    Ok(())
                }
                .await;
                if let Err(error) = signed_in {
                    if render_state().await.is_err() {
                        return;
                    }
                    set_verification_auto_open(false);
                    // 0.44.1: Proton asking for verification is a step (its panel says what to do), not an error.
                    if auth_state().truthy("pendingHumanVerification") {
                        elements.auth_error.hide(true);
                        return;
                    }
                    set_auth_error(&error);
                }
            })
            .await;
        });
    });

    on(&elements.sign_in_prompt_form, "submit", |event| {
        event.prevent_default();
        run(async {
            let elements = els();
            let prompt = auth_state()["signInPrompt"].clone();
            if !is_truthy(&prompt) {
                return;
            }
            let value = elements.sign_in_prompt_input.value();
            with_loading(&elements.sign_in_prompt_continue, async {
                let answer = if prompt.s("kind") == "second-factor" { json!({ "code": value }) } else { json!({ "mailboxPassword": value }) };
                let answered: Result<(), String> = async {
                    call!("answerSignInPrompt", auth_account_id(), answer).await?;
                    elements.sign_in_prompt_input.set_value("");
                    render_state().await
                }
                .await;
                if let Err(error) = answered {
                    elements.sign_in_prompt_error.hide(false);
                    elements.sign_in_prompt_error.text(&error);
                }
            })
            .await;
        });
    });

    on(&elements.sign_in_prompt_cancel, "click", |_| {
        run(async {
            if call!("cancelSignInPrompt", auth_account_id()).await.is_ok() {
                let _ = render_state().await;
            }
        });
    });

    on(&elements.add_account_button, "click", |_| add_account());
    on(&elements.quit_button, "click", |_| {
        // 1.0.6
        run(async {
            let _ = call!("quit").await;
        });
    });
    on(&elements.add_account_settings, "click", |_| add_account());

    on(&elements.cancel_add_account, "click", |_| {
        run(async {
            els().auth_error.hide(true);
            let app = state::app();
            let target = auth_target(&app, &state::reauth_account_id());
            let back: Result<(), String> = async {
                match target.filter(|target| is_truthy(&target.id)) {
                    Some(target) => {
                        // An existing account's page: back without changing anything (a prompt still open is cancelled).
                        if target.state.truthy("signInPrompt") {
                            call!("cancelSignInPrompt", target.id).await?;
                        }
                        state::set_reauth_account(Json::Null);
                    }
                    None => {
                        call!("cancelAddAccount").await?;
                    }
                }
                render_state().await
            }
            .await;
            if let Err(error) = back {
                set_auth_error(&error);
            }
        });
    });

    on(&elements.settings_account_list, "click", |event| {
        let move_ = closest(&event, "[data-move-account]");
        let sign_out = closest(&event, "[data-sign-out-account]");
        let remove = closest(&event, "[data-remove-account]");
        let reauth = closest(&event, "[data-reauth-account]");
        run(async {
            if let Err(error) = settings_account_click(move_, sign_out, remove, reauth).await {
                set_dashboard_error(&error);
            }
        });
    });

    for switcher in [&elements.setup_account_switcher, &elements.emails_account_switcher] {
        on(switcher, "click", |event| {
            let Some(chip) = closest(&event, "[data-select-account]") else { return };
            state::select_account(id_of(&chip, "selectAccount"));
            redraw_calendar_list();
            request_render();
        });
    }

    on(&elements.nav_account_list, "click", |event| {
        if let Some(row) = closest(&event, "[data-account]") {
            navigate_to("calendars", row.data("account").as_deref());
        }
    });

    on(&elements.overview_accounts, "click", |event| sign_in_again(&event));

    // 0.49.9: "Sign In Again" on the Calendars page of a signed-out account.
    on(&elements.calendar_list, "click", |event| sign_in_again(&event));

    on(&elements.complete_human_verification, "click", |_| {
        run(async {
            let elements = els();
            elements.auth_error.hide(true);
            let completed: Result<(), String> = async {
                call!("completeHumanVerification").await?;
                elements.password.set_value("");
                render_state().await
            }
            .await;
            if let Err(error) = completed
                && render_state().await.is_ok()
            {
                set_auth_error(&error);
            }
        });
    });

    on(&elements.open_human_verification, "click", |_| {
        run(async {
            // 2.0.0: a window that cannot be opened says why (before, nothing happened).
            if let Err(error) = call!("openHumanVerification").await {
                set_auth_error(&error);
            }
        });
    });

    on(&elements.refresh_button, "click", |_| {
        run(async {
            with_loading(&els().refresh_button, async {
                let refreshed: Result<(), String> = async {
                    call!("refreshNow", Json::Null).await?; // every account
                    render_state().await
                }
                .await;
                if let Err(error) = refreshed {
                    set_dashboard_error(&error);
                }
            })
            .await;
        });
    });
}

/// A card's value goes to the clipboard, and the card says so for a moment.
fn mark_copied(card: HtmlElement) {
    card.class("copied", true);
    after(1200, move || card.class("copied", false));
}

/// `navigator.clipboard.writeText(value)`: whether it was written.
async fn write_to_clipboard(value: &str) -> bool {
    let clipboard = js_get(&window(), "navigator.clipboard");
    let Ok(write_text) = js_get(&clipboard, "writeText").dyn_into::<js_sys::Function>() else { return false };
    match write_text.call1(&clipboard, &value.into()).map(|written| written.dyn_into::<js_sys::Promise>()) {
        Ok(Ok(written)) => wasm_bindgen_futures::JsFuture::from(written).await.is_ok(),
        _ => false,
    }
}

/// The clicks caught on the whole page.
pub fn listen_to_the_page() {
    // Links on the Info page open in the default browser, never inside the app window.
    on(&document(), "click", |event| {
        let Some(link) = closest(&event, ".external-link") else { return };
        event.prevent_default();
        run(async move {
            let _ = call!("openExternal", link.data("href")).await;
        });
    });

    // Copy-to-clipboard on detail cards
    on(&document(), "click", |event| {
        let elements = els();
        if closest(&event, "#toggle-password").is_some() {
            toggle_caldav_password();
            run(async {
                let _ = render_state().await;
            });
            return;
        }

        if let Some(go_to) = closest(&event, "[data-go-to]") {
            if let Some(account) = go_to.data("goToAccount").filter(|account| !account.is_empty()) {
                state::select_account(Json::from(account));
            }
            navigate_to(&go_to.data("goTo").unwrap_or_default(), None);
            request_render();
            return;
        }

        if closest(&event, "#set-up-calendar-app").is_some() {
            run(async {
                let elements = els();
                with_loading(&elements.set_up_calendar_app, async {
                    elements.calendar_app_error.hide(true);
                    let Ok(result) = call!("setUpCalendarApp", state::selected_account_id()).await else { return };
                    if result.truthy("opened") {
                        show_calendar_app_steps();
                    } else {
                        let error = if result.truthy("error") { format!(" ({})", super::util::text(&result["error"])) } else { String::new() };
                        elements.calendar_app_error.text(&t!("macOS did not take the profile{error}. Use \"Manual Setup\" below.", error = error));
                        elements.calendar_app_error.hide(false);
                        show_manual_setup(true);
                        let options = ScrollIntoViewOptions::new();
                        options.set_block(ScrollLogicalPosition::Nearest);
                        options.set_behavior(ScrollBehavior::Smooth);
                        elements.manual_setup.scroll_into_view_with_scroll_into_view_options(&options);
                    }
                })
                .await;
            });
            return;
        }
        if closest(&event, "#toggle-manual-setup").is_some() {
            show_manual_setup(elements.manual_setup_body.hidden());
            return;
        }
        if closest(&event, "#open-profiles-settings").is_some() {
            run(async {
                let _ = call!("openProfilesSettings").await;
            });
            return;
        }

        if closest(&event, "#copy-caldav-password").is_some() {
            run(async {
                if call!("copyCalDAVPassword", state::selected_account_id()).await.is_ok() {
                    els().copy_caldav_password.text(&t!("Copied (for 90 s)"));
                    after(1500, || els().copy_caldav_password.text(&t!("Copy Password")));
                }
            });
            return;
        }

        let Some(card) = closest(&event, ".detail-card") else { return };
        // The password cards: copied by the app, and removed from the clipboard again after 90 s.
        let password_card = elements.detail_password.up(".detail-card");
        let is_password_card = password_card.is_some_and(|password_card| {
            let (password_card, card): (&JsValue, &JsValue) = (&password_card, &card);
            password_card == card
        });
        if is_password_card || card.has_attribute("data-copy-password") {
            run(async move {
                if call!("copyCalDAVPassword", state::selected_account_id()).await.is_ok() {
                    mark_copied(card);
                }
            });
            return;
        }
        let value = card.data("copyValue").filter(|value| !value.is_empty()).or_else(|| first_in(&card, "strong").and_then(|strong| strong.text_content())).filter(|value| !value.is_empty());
        if let Some(value) = value {
            run(async move {
                if write_to_clipboard(&value).await {
                    mark_copied(card);
                }
            });
        }
    });
}
