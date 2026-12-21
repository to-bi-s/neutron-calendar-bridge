//! What renderer.js wrote for made-up states (recorded/cases.json, written by recorded/record.mjs from the JavaScript
//! itself), asked of the Rust window: every answer has to be the same, to the letter. The clock and the dates are the
//! stand-ins of util.rs on both sides.

use std::collections::HashSet;

use serde_json::{Value as Json, json};

use super::{accounts, calendars, markdown, overview, settings, sign_in, state, util};
use crate::json::Read;

/// The (value, text) pairs of a select, as the recorder lists them.
fn choices(choices: Vec<(String, String)>) -> Json {
    choices.into_iter().map(|(value, text)| json!([value, text])).collect()
}

fn ours(call: &str, args: &[Json]) -> Json {
    let flag = |index: usize| args[index] == true;
    match call {
        "accountDotStatus" => json!(accounts::account_dot_status(&args[0])),
        "accountDotHtml" => json!(accounts::account_dot_html(&args[0])),
        "pillOf" => {
            let pill = accounts::pill_of(&args[0]);
            json!([pill.kind, pill.label])
        }
        "navTabs" => json!(accounts::nav_tabs_html(state::accounts_of(&args[0]))),
        "navAccounts" => json!(accounts::nav_accounts_html(state::accounts_of(&args[0]))),
        "settingsAccounts" => json!(accounts::settings_accounts_html(state::accounts_of(&args[0]))),
        "accountSwitcher" => {
            state::select_account(args[1].clone());
            json!(accounts::account_switcher_html(state::accounts_of(&args[0]), state::selected_account(&args[0])))
        }
        "accountCard" => json!(overview::account_card_html(&args[0], flag(1))),
        "calendarList" => {
            let pending: HashSet<String> = args[3].as_array().expect("ids").iter().map(|id| id.as_str().expect("an id").to_string()).collect();
            json!(calendars::calendar_list_html(args[0].as_array().expect("calendars"), flag(1), Some(&args[2]).filter(|account| !account.is_null()), &pending))
        }
        "statusPopoverText" => {
            let (title, body, when) = calendars::status_popover_text(&args[0]);
            json!([title, body, when])
        }
        "describeCalDAVError" => json!(overview::describe_caldav_error(&args[0], args[1].as_array().expect("calendars"))),
        "renderMarkdown" => json!(markdown::render_markdown(args[0].as_str().expect("a text"))),
        "withoutTitle" => json!(markdown::without_title(args[0].as_str().expect("a text"))),
        "formatRelativeTime" => json!(util::relative_time(&args[0], flag(1))),
        "formatLogTime" => json!(util::log_time(&args[0])),
        "formatExpiry" => json!(sign_in::format_expiry(&args[0])),
        "authTarget" => sign_in::auth_target(&args[0], &args[1]).map_or(Json::Null, |target| json!([target.id, target.state, target.back])),
        "requestStats" => json!(settings::request_stats_html(&args[0])),
        "updateText" => json!(settings::update_text(&args[0])),
        "invitationLanguage" => {
            let languages = args[0].list("invitationEmailLanguages");
            let proton_name = settings::proton_language_name(languages, &args[0]["protonInviteLanguage"]);
            json!([choices(settings::invitation_language_choices(languages, proton_name.as_deref())), settings::invitation_language_chosen(&args[0])])
        }
        "newCalendarAddress" => json!([choices(settings::new_calendar_address_choices(args[0].list("addresses"))), settings::new_calendar_address_chosen(&args[0])]),
        "appLanguage" => choices(settings::app_language_choices(&args[0])),
        "calendarEmailsStatusText" => json!(settings::calendar_emails_status_text(&args[0], args[1].as_str().expect("a choice"), args[2].as_str().expect("a mode"), flag(3))),
        other => panic!("recorded.rs knows no \"{other}\""),
    }
}

#[test]
fn the_window_writes_what_the_javascript_wrote() {
    let cases: Vec<Json> = serde_json::from_str(include_str!("recorded/cases.json")).expect("the recorded cases");
    assert!(cases.len() > 200, "{} cases", cases.len());
    let mut differing = 0;
    for case in &cases {
        let (call, args) = (case.s("call"), case.list("args"));
        let ours = ours(call, args);
        if ours != case["result"] {
            differing += 1;
            if differing <= 5 {
                eprintln!("{call} differs\n  args: {}\n  JavaScript: {}\n  Rust:       {ours}\n", json!(args), case["result"]);
            }
        }
    }
    assert_eq!(differing, 0, "of {} cases", cases.len());
}
