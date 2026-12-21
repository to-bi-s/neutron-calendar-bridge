//! The sign-in page: whose sign-in it shows, Proton's verification, and the prompt for a code or the mailbox password.
//!
//! Upstream: src/renderer/renderer.js (formatExpiry, supportsManagedCaptcha; renderHumanVerification,
//! renderSignInPrompt, authTarget, renderView).

use std::cell::{Cell, RefCell};

use serde_json::{Value as Json, json};

use super::{
    accounts::account_name,
    elements::els,
    state::{self, account_by_id, accounts_of},
    util::{Form, field, joined, local, or_text, run, set_auth_error, text},
};
use crate::{
    call,
    dom::{Short, after},
    json::{Read, is_truthy},
    t,
};

pub fn format_expiry(unix_timestamp: &Json) -> String {
    if !is_truthy(unix_timestamp) {
        return t!("Expires soon");
    }
    t!("Expires {time}", time = local(&json!(unix_timestamp.as_f64().unwrap_or(f64::NAN) * 1000.0), Form::Time))
}

/// Whether the app can show the verification itself, in its secure window.
fn supports_managed_captcha(challenge: &Json) -> bool {
    challenge["methods"].as_array().is_some_and(|methods| methods.iter().any(|method| method.as_str() == Some("captcha")))
}

thread_local! {
    /// 0.49.9: set by the sign-in form, so a verification Proton asks for right after opens by itself.
    static VERIFICATION_AUTO_OPEN: Cell<bool> = const { Cell::new(false) };
    static VERIFICATION_AUTO_OPENED: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The prompt as it was last shown (its kind, whether the answer was refused, when it runs out).
    static SHOWN_PROMPT_KEY: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn set_verification_auto_open(open: bool) {
    VERIFICATION_AUTO_OPEN.set(open);
}

pub fn render_human_verification(challenge: &Json) {
    let elements = els();
    if !is_truthy(challenge) {
        elements.challenge_panel.hide(true);
        elements.challenge_meta.text("");
        elements.captcha_shell.hide(true);
        elements.challenge_actions.hide(false);
        elements.complete_human_verification.hide(false);
        elements.open_human_verification.text(&t!("Open Verification"));
        elements.captcha_status.text("");
        return;
    }

    elements.challenge_panel.hide(false);
    elements.challenge_title.text(&if challenge.truthy("title") { text(&challenge["title"]) } else { t!("Verification Requested") });
    elements.challenge_description.text(&if challenge.truthy("description") {
        text(&challenge["description"])
    } else {
        t!("Proton requested an additional verification step for this sign-in attempt.")
    });
    let methods = challenge.list("methods");
    let method_text = t!("Methods: {methods}", methods = if methods.is_empty() { t!("verification") } else { joined(methods, ", ") });
    elements.challenge_meta.text(&format!("{method_text} · {}", format_expiry(&challenge["expiresAt"])));

    if supports_managed_captcha(challenge) {
        elements.captcha_shell.hide(false);
        elements.challenge_actions.hide(false);
        elements.open_human_verification.text(&t!("Open Verification Window"));
        elements.complete_human_verification.hide(true);
        elements.captcha_status.text(&t!("Open the secure verification window. The bridge will finish signing in automatically after verification succeeds."));
        // 0.49.9: after a sign-in you just started, the window opens by itself (once per challenge); the button
        // stays for opening it again.
        let key = format!("{}:{}", or_text(&challenge["expiresAt"], ""), joined(methods, ","));
        if VERIFICATION_AUTO_OPEN.get() && VERIFICATION_AUTO_OPENED.with_borrow(|opened| opened.as_deref() != Some(&key)) {
            VERIFICATION_AUTO_OPENED.set(Some(key));
            VERIFICATION_AUTO_OPEN.set(false);
            elements.captcha_status.text(&t!("The verification window is open. The bridge finishes signing in by itself once the verification succeeds."));
            run(async {
                if let Err(error) = call!("openHumanVerification").await {
                    set_auth_error(&error);
                }
            });
        }
        return;
    }

    elements.captcha_shell.hide(true);
    elements.challenge_actions.hide(false);
    elements.open_human_verification.text(&t!("Open Verification"));
    elements.complete_human_verification.hide(false);
}

/// Proton asks for a code or the mailbox password (0.27): the form makes way for the prompt.
pub fn render_sign_in_prompt(prompt: &Json) {
    let elements = els();
    let asked = is_truthy(prompt);
    elements.sign_in_prompt.hide(!asked);
    elements.login_form.hide(asked);
    if !asked {
        SHOWN_PROMPT_KEY.set(None);
        elements.sign_in_prompt_input.set_value("");
        elements.sign_in_prompt_error.hide(true);
        return;
    }
    let code = prompt.s("kind") == "second-factor";
    elements.sign_in_prompt_kicker.text(&if code { t!("Two-Factor Authentication") } else { t!("Two-Password Mode") });
    elements.sign_in_prompt_title.text(&if code { t!("Enter Your Authenticator Code") } else { t!("Enter Your Mailbox Password") });
    let background = if prompt.truthy("background") { format!(" {}", t!("The bridge is signing in again in the background; syncing waits until then.")) } else { String::new() };
    let description = if !code {
        t!("This account unlocks its keys with a separate mailbox password (Proton's two-password mode). The bridge keeps only the derived key, not the password itself.")
    } else if prompt.truthy("securityKey") {
        t!("Proton accepted the password and asks for the 6-digit code from your authenticator app (your security key cannot be used by the bridge yet).")
    } else {
        t!("Proton accepted the password and asks for the 6-digit code from your authenticator app.")
    };
    elements.sign_in_prompt_description.text(&format!("{description}{background}"));
    elements.sign_in_prompt_label.text(&if code { t!("Code") } else { t!("Mailbox password") });
    elements.sign_in_prompt_input.set_type(if code { "text" } else { "password" });
    elements.sign_in_prompt_input.set_input_mode(if code { "numeric" } else { "text" });
    elements.sign_in_prompt_input.set_autocomplete(if code { "one-time-code" } else { "current-password" });
    elements.sign_in_prompt_error.hide(!prompt.truthy("wrong"));
    elements.sign_in_prompt_error.text(&if code { t!("The code was not accepted. Codes change every 30 seconds: enter the current one.") } else { t!("The mailbox password was not accepted.") });
    // A new prompt (or a refusal) gets an empty field and the focus; re-rendering while typing does not.
    let key = format!("{}:{}:{}", field(prompt, "kind"), field(prompt, "wrong"), field(prompt, "expiresAt"));
    if SHOWN_PROMPT_KEY.with_borrow(|shown| shown.as_deref() != Some(&key)) {
        SHOWN_PROMPT_KEY.set(Some(key));
        elements.sign_in_prompt_input.set_value("");
        after(50, move || {
            let _ = elements.sign_in_prompt_input.focus();
        });
    }
}

/// Whose sign-in the sign-in page shows.
pub struct AuthTarget<'a> {
    /// The account's id; null for the one being added (the pending service).
    pub id: Json,
    pub state: &'a Json,
    /// Whether there is a way back to the accounts.
    pub back: bool,
}

/// 0.36: whose sign-in the sign-in page shows — the first account or one being added (`id` null: the pending
/// service), or an existing account that asks for something (a code, a verification) or whose "Sign In Again" was
/// clicked; nothing: the dashboard.
pub fn auth_target<'a>(app: &'a Json, reauth_account_id: &Json) -> Option<AuthTarget<'a>> {
    let accounts = accounts_of(app);
    if accounts.is_empty() || app.truthy("addingAccount") {
        return app.truthy("signingIn").then(|| AuthTarget { id: Json::Null, state: &app["signingIn"], back: !accounts.is_empty() });
    }
    let asking = accounts.iter().find(|account| account.truthy("signInPrompt") || account.truthy("pendingHumanVerification"));
    let reauth = account_by_id(app, reauth_account_id);
    // A signed-out account keeps its card on the Overview ("Sign In Again"), so Settings stays reachable.
    let target = asking.or(reauth.filter(|reauth| !reauth.truthy("signedIn")));
    target.map(|target| AuthTarget { id: target["accountId"].clone(), state: target, back: true })
}

/// The sign-in page, or the dashboard when nobody is signing in.
pub fn render_view(bridge_state: &Json, target: Option<&AuthTarget>) {
    let elements = els();
    let show_dashboard = target.is_none();
    elements.auth_page.hide(show_dashboard);
    elements.dashboard_page.hide(!show_dashboard);

    if let Some(target) = target {
        elements.auth_back_row.hide(!target.back);
        elements.account_kicker.text(&if is_truthy(&target.id) {
            account_name(Some(target.state))
        } else if target.back {
            t!("Add Account")
        } else {
            t!("Account")
        });
        if bridge_state.truthy("signInPrompt") {
            elements.account_title.text(&t!("Finish Sign-In"));
            elements.account_subtitle.text(&t!("Proton accepted the password and asks for one more thing."));
        } else if bridge_state.truthy("pendingHumanVerification") {
            elements.account_title.text(&t!("Finish Sign-In"));
            elements.account_subtitle.text(&if supports_managed_captcha(&bridge_state["pendingHumanVerification"]) {
                t!("Proton requested additional verification. Complete it in the secure window to finish signing in.")
            } else {
                t!("Proton requested additional verification. Complete it, then return here to finish signing in.")
            });
            elements.connect_button.text(&t!("Use Other Credentials"));
        } else {
            elements.account_title.text(&t!("Sign In to Proton"));
            elements.account_subtitle.text(&t!("Sign in with your Proton address and password. Proton may ask you to solve a CAPTCHA once; the bridge then keeps a session, not your password."));
            elements.connect_button.text(&t!("Connect Bridge"));
        }
    }
}

/// The account the sign-in page is about (null: the one being added).
pub fn auth_account_id() -> Json {
    auth_target(&state::app(), &state::reauth_account_id()).map_or(Json::Null, |target| target.id)
}

/// Its state; the selected account's when the sign-in page is not shown.
pub fn auth_state() -> Json {
    let app = state::app();
    match auth_target(&app, &state::reauth_account_id()) {
        Some(target) => target.state.clone(),
        None => (*state::bridge_state()).clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(app: &Json, reauth: &Json) -> Option<(Json, Json, bool)> {
        auth_target(app, reauth).map(|target| (target.id, target.state.clone(), target.back))
    }

    #[test]
    fn the_sign_in_page_is_for_whoever_signs_in() {
        let pending = json!({"accountId": null, "health": "connecting"});
        // The first account: no way back.
        assert_eq!(target(&json!({"accounts": [], "signingIn": pending, "addingAccount": false}), &Json::Null), Some((Json::Null, pending.clone(), false)));
        assert_eq!(target(&json!({"accounts": [], "signingIn": null}), &Json::Null), None);
        // One being added while others exist: back to them.
        let ada = json!({"accountId": "a", "signedIn": true});
        assert_eq!(target(&json!({"accounts": [ada], "signingIn": pending, "addingAccount": true}), &Json::Null), Some((Json::Null, pending.clone(), true)));
        assert_eq!(target(&json!({"accounts": [ada], "signingIn": null, "addingAccount": true}), &Json::Null), None);
        // Nobody signs in: the dashboard.
        assert_eq!(target(&json!({"accounts": [ada], "signingIn": pending, "addingAccount": false}), &Json::Null), None);
        // An account that asks for something comes first.
        let bob = json!({"accountId": "b", "signedIn": false, "signInPrompt": {"kind": "second-factor"}});
        let cleo = json!({"accountId": "c", "signedIn": false});
        let app = json!({"accounts": [ada, cleo, bob], "signingIn": null, "addingAccount": false});
        assert_eq!(target(&app, &json!("c")), Some((json!("b"), bob.clone(), true)));
        // "Sign In Again" counts for a signed-out account only.
        let app = json!({"accounts": [ada, cleo], "signingIn": null, "addingAccount": false});
        assert_eq!(target(&app, &json!("c")), Some((json!("c"), cleo.clone(), true)));
        assert_eq!(target(&app, &json!("a")), None);
        assert_eq!(target(&app, &Json::Null), None);
    }

    #[test]
    fn the_app_shows_a_captcha_itself() {
        assert!(supports_managed_captcha(&json!({"methods": ["email", "captcha"]})));
        assert!(!supports_managed_captcha(&json!({"methods": ["email"]})));
        assert!(!supports_managed_captcha(&json!({})));
        assert!(!supports_managed_captcha(&Json::Null));
    }

    #[test]
    fn a_verification_runs_out() {
        assert_eq!(format_expiry(&Json::Null), "Expires soon");
        assert_eq!(format_expiry(&json!(0)), "Expires soon");
        assert_eq!(format_expiry(&json!(1_700_000_000)), "Expires Time(1700000000000)");
    }
}
