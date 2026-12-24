//! The page's elements the code works on, found once when the window starts: before the page loses what belongs to
//! another system (`apply_platform`), so the code can go on writing to those, as the JavaScript did.
//!
//! Upstream: src/renderer/renderer.js (`elements`). Two of its entries are left out: nothing here uses
//! `openProfilesSettings`, and `herbertHome` is Herbert's (crate::pro).

use std::{cell::OnceCell, rc::Rc};

use wasm_bindgen::JsCast;
use web_sys::{HtmlDialogElement, HtmlElement, HtmlInputElement, HtmlSelectElement};

macro_rules! elements {
    ($($(#[$note:meta])* $field:ident: $kind:ident = $id:literal,)*) => {
        pub struct Elements {
            $($(#[$note])* pub $field: $kind,)*
        }

        impl Elements {
            fn find() -> Self {
                Self { $($field: crate::dom::el($id).unchecked_into(),)* }
            }
        }
    };
}

elements! {
    auth_page: HtmlElement = "auth-page",
    dashboard_page: HtmlElement = "dashboard-page",
    login_form: HtmlElement = "login-form",
    username: HtmlInputElement = "username",
    password: HtmlInputElement = "password",
    refresh_button: HtmlElement = "refresh-button",
    add_account_button: HtmlElement = "add-account-button",
    quit_button: HtmlElement = "quit-button",
    add_account_settings: HtmlElement = "add-account-settings",
    settings_account_list: HtmlElement = "settings-account-list",
    nav_calendar_tabs: HtmlElement = "nav-calendar-tabs",
    nav_account_list: HtmlElement = "nav-account-list",
    overview_accounts: HtmlElement = "overview-accounts",
    setup_account_switcher: HtmlElement = "setup-account-switcher",
    emails_account_switcher: HtmlElement = "emails-account-switcher",
    calendars_account: HtmlElement = "calendars-account",
    new_calendar_address_card: HtmlElement = "new-calendar-address-card",
    setting_new_calendar_address: HtmlSelectElement = "setting-new-calendar-address",
    cancel_add_account: HtmlElement = "cancel-add-account",
    auth_back_row: HtmlElement = "auth-back-row",
    account_kicker: HtmlElement = "account-kicker",
    status_popover: HtmlElement = "status-popover",
    open_at_login: HtmlInputElement = "open-at-login",
    open_at_login_note: HtmlElement = "open-at-login-note",
    auth_error: HtmlElement = "auth-error",
    dashboard_error: HtmlElement = "dashboard-error",
    // Auth sidebar status
    status_pill: HtmlElement = "status-pill",
    status_message: HtmlElement = "status-message",
    last_sync: HtmlElement = "last-sync",
    // Auth form
    account_title: HtmlElement = "account-title",
    account_subtitle: HtmlElement = "account-subtitle",
    connect_button: HtmlElement = "connect-button",
    // Human verification
    challenge_panel: HtmlElement = "challenge-panel",
    challenge_title: HtmlElement = "challenge-title",
    challenge_description: HtmlElement = "challenge-description",
    challenge_meta: HtmlElement = "challenge-meta",
    challenge_actions: HtmlElement = "challenge-actions",
    captcha_shell: HtmlElement = "captcha-shell",
    captcha_status: HtmlElement = "captcha-status",
    open_human_verification: HtmlElement = "open-human-verification",
    sign_in_prompt: HtmlElement = "sign-in-prompt",
    sign_in_prompt_kicker: HtmlElement = "sign-in-prompt-kicker",
    sign_in_prompt_title: HtmlElement = "sign-in-prompt-title",
    sign_in_prompt_description: HtmlElement = "sign-in-prompt-description",
    sign_in_prompt_form: HtmlElement = "sign-in-prompt-form",
    sign_in_prompt_label: HtmlElement = "sign-in-prompt-label",
    sign_in_prompt_input: HtmlInputElement = "sign-in-prompt-input",
    sign_in_prompt_error: HtmlElement = "sign-in-prompt-error",
    sign_in_prompt_continue: HtmlElement = "sign-in-prompt-continue",
    sign_in_prompt_cancel: HtmlElement = "sign-in-prompt-cancel",
    complete_human_verification: HtmlElement = "complete-human-verification",
    // Setup page
    caldav_login_alert: HtmlElement = "caldav-login-alert",
    caldav_login_text: HtmlElement = "caldav-login-text",
    caldav_login_steps: HtmlElement = "caldav-login-steps",
    caldav_login_kicker: HtmlElement = "caldav-login-kicker",
    caldav_login_step_calendar_app: HtmlElement = "caldav-login-step-calendar-app",
    caldav_login_step_other: HtmlElement = "caldav-login-step-other",
    copy_caldav_password: HtmlElement = "copy-caldav-password",
    calendar_app_pill: HtmlElement = "calendar-app-pill",
    calendar_app_text: HtmlElement = "calendar-app-text",
    calendar_app_error: HtmlElement = "calendar-app-error",
    calendar_app_steps: HtmlElement = "calendar-app-steps",
    calendar_app_step_account: HtmlElement = "calendar-app-step-account",
    set_up_calendar_app: HtmlElement = "set-up-calendar-app",
    manual_setup: HtmlElement = "manual-setup",
    manual_setup_body: HtmlElement = "manual-setup-body",
    toggle_manual_setup: HtmlElement = "toggle-manual-setup",
    thunderbird_pill: HtmlElement = "thunderbird-pill",
    thunderbird_status: HtmlElement = "thunderbird-status",
    other_apps_pill: HtmlElement = "other-apps-pill",
    other_apps_status: HtmlElement = "other-apps-status",
    other_apps_url: HtmlElement = "other-apps-url",
    other_apps_username: HtmlElement = "other-apps-username",
    other_apps_host: HtmlElement = "other-apps-host",
    other_apps_port: HtmlElement = "other-apps-port",
    other_apps_home: HtmlElement = "other-apps-home",
    // Connection page
    detail_host: HtmlElement = "detail-host",
    thunderbird_username: HtmlElement = "thunderbird-username",
    thunderbird_location: HtmlElement = "thunderbird-location",
    detail_port: HtmlElement = "detail-port",
    detail_username: HtmlElement = "detail-username",
    detail_password: HtmlElement = "detail-password",
    detail_server_path: HtmlElement = "detail-server-path",
    detail_security: HtmlElement = "detail-security",
    // Calendars page
    calendar_list: HtmlElement = "calendar-list",
    calendars_intro: HtmlElement = "calendars-intro",
    // Settings page
    setting_poll_interval: HtmlSelectElement = "setting-poll-interval",
    setting_lookback: HtmlSelectElement = "setting-lookback",
    setting_lookahead: HtmlSelectElement = "setting-lookahead",
    setting_theme: HtmlElement = "setting-theme",
    // Invitations
    invitation_support_note: HtmlElement = "invitation-support-note",
    setting_language: HtmlSelectElement = "setting-language",
    setting_send_emails: HtmlInputElement = "setting-send-emails",
    setting_invitation_language: HtmlSelectElement = "setting-invitation-language",
    invitation_language_hint: HtmlElement = "invitation-language-hint",
    invitation_mode_hint: HtmlElement = "invitation-mode-hint",
    invitation_mode_warning: HtmlElement = "invitation-mode-warning",
    setting_developer_mode: HtmlInputElement = "setting-developer-mode",
    setting_notifications: HtmlInputElement = "setting-notifications",
    setting_auto_update: HtmlInputElement = "setting-auto-update",
    setting_pro: HtmlInputElement = "setting-pro",
    pro_glass: HtmlElement = "pro-glass",
    setting_herbert_glass: HtmlInputElement = "setting-herbert-glass",
    pro_unlock: HtmlElement = "pro-unlock",
    pro_password: HtmlInputElement = "pro-password",
    pro_unlock_cancel: HtmlElement = "pro-unlock-cancel",
    pro_unlock_error: HtmlElement = "pro-unlock-error",
    check_for_updates: HtmlElement = "check-for-updates",
    install_update: HtmlElement = "install-update",
    update_status: HtmlElement = "update-status",
    setting_notification_titles: HtmlInputElement = "setting-notification-titles",
    setting_detailed_logging: HtmlSelectElement = "setting-detailed-logging",
    detailed_logging_hint: HtmlElement = "detailed-logging-hint",
    delete_logs: HtmlElement = "delete-logs",
    open_changelog: HtmlElement = "open-changelog",
    close_changelog: HtmlElement = "close-changelog",
    changelog_dialog: HtmlDialogElement = "changelog-dialog",
    changelog_body: HtmlElement = "changelog-body",
    setting_calendar_emails: HtmlSelectElement = "setting-calendar-emails",
    setting_calendar_emails_folder: HtmlInputElement = "setting-calendar-emails-folder",
    calendar_emails_folder_field: HtmlElement = "calendar-emails-folder-field",
    calendar_emails_support_note: HtmlElement = "calendar-emails-support-note",
    calendar_emails_status: HtmlElement = "calendar-emails-status",
    developer_options: HtmlElement = "developer-options",
    developer_stats: HtmlElement = "developer-stats",
    developer_stats_list: HtmlElement = "developer-stats-list",
}

thread_local! {
    static ELEMENTS: OnceCell<Rc<Elements>> = const { OnceCell::new() };
}

/// Finds them all. Once, as the first thing the window does.
pub fn find() {
    ELEMENTS.with(|elements| {
        let _ = elements.set(Rc::new(Elements::find()));
    });
}

pub fn els() -> Rc<Elements> {
    ELEMENTS.with(|elements| elements.get().expect("the window has started").clone())
}
