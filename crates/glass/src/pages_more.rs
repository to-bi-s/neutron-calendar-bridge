//! The rest of the window's pages: signing in, what Settings has beside its first two tiles (the accounts, the
//! emails, the Pro Version, the developer options), the page about the app, the page a calendar app is set up
//! on, and the questions the window asks. As in pages.rs, the texts are the simple window's.

use super::pages::{GREEN, GREY, RED, YELLOW, account_dot, dot};
use super::*;

/// Which of three texts applies on this system: the Mac's, Linux's, Windows'.
fn here<'a>(mac: &'a str, linux: &'a str, windows: &'a str) -> &'a str {
    if cfg!(target_os = "macos") {
        mac
    } else if cfg!(windows) {
        windows
    } else {
        linux
    }
}

impl Window {
    /// A button that opens a page of the app's home in the browser (the app opens only what it knows).
    fn outside(&mut self, ui: &mut Ui, label: &str, url: &str) {
        if ui.button(label).clicked() {
            self.ask("openExternal", vec![json!(url)], Asked::Nothing);
        }
    }

    /// A numbered list, as the setup pages have them.
    fn steps(&self, ui: &mut Ui, steps: &[String]) {
        for (index, step) in steps.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.vertical(22.0, |ui| ui.secondary(&format!("{}.", index + 1)));
                ui.vertical(ui.available_width(), |ui| ui.label(step));
            });
        }
    }

    /// Things one can read up on, folded away.
    fn details(&self, ui: &mut Ui, items: &[String]) {
        ui.collapsing(&self.t("More Details"), |ui| {
            for item in items {
                ui.horizontal(|ui| {
                    ui.vertical(14.0, |ui| ui.secondary("•"));
                    ui.vertical(ui.available_width(), |ui| ui.secondary(item));
                });
            }
        });
    }

    // ─── Signing in ────────────────────────────────────────────────

    /// The account a sign-in is going on for, if one is: a new one (no account yet, or "Add Account"), one that
    /// Proton asks something of (a code, a verification), or one whose "Sign In Again" was clicked. It takes the
    /// place of every page. (sign_in.rs of the simple window: `auth_target`)
    pub(super) fn signing_in(&self) -> Option<Json> {
        let accounts = self.accounts();
        // (before the app has said anything there is nothing to sign in to)
        if !self.state["accounts"].is_array() {
            return None;
        }
        if accounts.is_empty() || self.state["addingAccount"] == true {
            return Some(if self.state["signingIn"].is_object() { self.state["signingIn"].clone() } else { json!({}) });
        }
        if let Some(asked) = accounts.iter().find(|account| account["signInPrompt"].is_object() || account["pendingHumanVerification"].is_object()) {
            return Some(asked.clone());
        }
        self.reauth.as_ref().and_then(|id| accounts.iter().find(|account| account["accountId"] == id.as_str() && account["signedIn"] != true)).cloned()
    }

    pub(super) fn sign_in(&mut self, ui: &mut Ui, account: &Json) {
        let id = account["accountId"].as_str().map(str::to_string);
        let existing = id.is_some() && self.accounts().iter().any(|one| one["accountId"] == account["accountId"]);
        let (prompt, challenge) = (&account["signInPrompt"], &account["pendingHumanVerification"]);
        let captcha = challenge["methods"].as_array().is_some_and(|methods| methods.iter().any(|method| method == "captcha"));
        ui.caption(&if existing { self.name_of(account) } else if self.accounts().is_empty() { self.t("Account") } else { self.t("Add Account") }.to_uppercase());
        ui.heading(&self.t(if prompt.is_object() || challenge.is_object() { "Finish Sign-In" } else { "Sign In to Proton" }));
        ui.secondary(&self.t(if prompt.is_object() {
            "Proton accepted the password and asks for one more thing."
        } else if challenge.is_object() && captcha {
            "Proton requested additional verification. Complete it in the secure window to finish signing in."
        } else if challenge.is_object() {
            "Proton requested additional verification. Complete it, then return here to finish signing in."
        } else {
            "Sign in with your Proton address and password. Proton may ask you to solve a CAPTCHA once; the bridge then keeps a session, not your password."
        }));
        // (back to the accounts, where there are any)
        if !self.accounts().is_empty() && ui.link(&self.t("Back to your accounts")).clicked() {
            if existing {
                if prompt.is_object() {
                    self.change("cancelSignInPrompt", vec![json!(id)]);
                }
                self.reauth = None;
            } else {
                self.change("cancelAddAccount", vec![]);
            }
            ui.ctx.request_relayout();
        }
        ui.space(8.0);
        let enter = ui.ctx.input.key(rust_glass::input::Key::Enter);

        if prompt.is_object() {
            // A second factor, or the mailbox password of the two-password mode.
            let code = prompt["kind"] == "second-factor";
            let key = format!("{}:{}:{}", prompt["kind"], prompt["wrong"], prompt["expiresAt"]);
            if self.forms.code_for != key {
                self.forms.code_for = key;
                self.forms.code.clear();
            }
            tile(ui, |ui| {
                ui.caption(&self.t(if code { "Two-Factor Authentication" } else { "Two-Password Mode" }).to_uppercase());
                ui.strong(&self.t(if code { "Enter Your Authenticator Code" } else { "Enter Your Mailbox Password" }));
                let mut about = self.t(if !code {
                    "This account unlocks its keys with a separate mailbox password (Proton's two-password mode). The bridge keeps only the derived key, not the password itself."
                } else if prompt["securityKey"] == true {
                    "Proton accepted the password and asks for the 6-digit code from your authenticator app (your security key cannot be used by the bridge yet)."
                } else {
                    "Proton accepted the password and asks for the 6-digit code from your authenticator app."
                });
                if prompt["background"] == true {
                    about += &format!(" {}", self.t("The bridge is signing in again in the background; syncing waits until then."));
                }
                ui.secondary(&about);
                ui.space(4.0);
                ui.label(&self.t(if code { "Code" } else { "Mailbox password" }));
                let field = if code { TextEdit::new(&mut self.forms.code).width(220.0) } else { TextEdit::new(&mut self.forms.code).password().width(320.0) };
                let typed = ui.add(field);
                if prompt["wrong"] == true {
                    let wrong = self.t(if code { "The code was not accepted. Codes change every 30 seconds: enter the current one." } else { "The mailbox password was not accepted." });
                    ui.styled_text(&wrong, TextStyle::new(13.0), Color::hex(RED));
                }
                ui.space(4.0);
                ui.horizontal(|ui| {
                    let go = ui.prominent_button(&self.t("Continue")).clicked() || (enter && typed.focused);
                    if go && !self.forms.code.trim().is_empty() {
                        let answer = if code { json!({ "code": self.forms.code.trim() }) } else { json!({ "mailboxPassword": self.forms.code }) };
                        self.forms.code.clear();
                        self.change("answerSignInPrompt", vec![json!(id), answer]);
                    }
                    if ui.button(&self.t("Cancel")).clicked() {
                        self.change("cancelSignInPrompt", vec![json!(id)]);
                    }
                });
            });
            return;
        }

        // The address and the password.
        tile(ui, |ui| {
            ui.label(&self.t("Email or username"));
            ui.add(TextEdit::new(&mut self.forms.username).width(ui.available_width().min(380.0)));
            ui.space(2.0);
            ui.label(&self.t("Password"));
            let typed = ui.add(TextEdit::new(&mut self.forms.password).password().width(ui.available_width().min(380.0)));
            ui.space(6.0);
            let waits = challenge.is_object();
            ui.horizontal(|ui| {
                let label = self.t(if waits { "Use Other Credentials" } else { "Connect Bridge" });
                let clicked = ui.add_enabled(!self.forms.signing_in || waits, |ui| ui.prominent_button(&label).clicked());
                if waits && clicked {
                    self.change("cancelHumanVerification", vec![]);
                } else if (clicked || (enter && typed.focused)) && !self.forms.signing_in && !self.forms.username.trim().is_empty() && !self.forms.password.is_empty() {
                    self.forms.signing_in = true;
                    self.forms.sign_in_error = None;
                    // (the verification window opens by itself once for a challenge this sign-in brings)
                    self.forms.verification_opened = None;
                    self.forms.verify_by_itself = true;
                    let credentials = json!({ "username": self.forms.username.trim(), "password": self.forms.password });
                    self.ask("signIn", vec![credentials, json!(id)], Asked::SignIn);
                }
                if self.forms.signing_in && !waits {
                    ui.add(Spinner::new().size(18.0));
                }
            });
            if let Some(error) = self.forms.sign_in_error.clone().filter(|_| !waits) {
                ui.styled_text(&error, TextStyle::new(13.0), Color::hex(RED));
            }
        });

        // Proton wants to see that somebody is there: its puzzle, in a window of the app's.
        if challenge.is_object() {
            ui.space(8.0);
            tile(ui, |ui| {
                ui.caption(&self.t("Human Verification").to_uppercase());
                ui.strong(challenge["title"].as_str().filter(|title| !title.is_empty()).map_or_else(|| self.t("Verification Requested"), str::to_string).as_str());
                ui.secondary(challenge["description"].as_str().filter(|text| !text.is_empty()).map_or_else(|| self.t("Proton requested an additional verification step for this sign-in attempt."), str::to_string).as_str());
                let methods: Vec<&str> = challenge["methods"].as_array().into_iter().flatten().filter_map(Json::as_str).collect();
                let methods = if methods.is_empty() { self.t("verification") } else { methods.join(", ") };
                let expires = challenge["expiresAt"].as_f64().filter(|at| *at > 0.0).and_then(|at| chrono::DateTime::from_timestamp(at as i64, 0)).map(|at| at.with_timezone(&chrono::Local));
                let expiry = expires.map_or_else(|| self.t("Expires soon"), |at| self.texts.with("Expires {time}", &[("time", &at.format("%H:%M").to_string())]));
                ui.secondary(&format!("{} · {expiry}", self.texts.with("Methods: {methods}", &[("methods", &methods)])));
                ui.space(4.0);
                if captcha {
                    let key = format!("{}", challenge["expiresAt"]);
                    let opened = self.forms.verification_opened.as_deref() == Some(key.as_str());
                    ui.secondary(&self.t(if opened { "The verification window is open. The bridge finishes signing in by itself once the verification succeeds." } else { "Open the secure verification window. The bridge will finish signing in automatically after verification succeeds." }));
                    if ui.prominent_button(&self.t("Open Verification Window")).clicked() || std::mem::take(&mut self.forms.verify_by_itself) {
                        self.forms.verification_opened = Some(key);
                        self.ask("openHumanVerification", vec![], Asked::Nothing);
                    }
                } else {
                    ui.horizontal(|ui| {
                        if ui.prominent_button(&self.t("Open Verification")).clicked() {
                            self.ask("openHumanVerification", vec![], Asked::Nothing);
                        }
                        if ui.button(&self.t("Finish Sign-In")).clicked() {
                            self.change("completeHumanVerification", vec![]);
                        }
                    });
                }
            });
        }
    }

    // ─── Settings: the accounts, the emails, the Pro Version, the developer options ───

    /// The accounts: each with its order, a way out and back in, and a way to take it off the bridge.
    pub(super) fn settings_accounts(&mut self, ui: &mut Ui) {
        let accounts = self.accounts();
        ui.caption(&self.t("Accounts").to_uppercase());
        tile(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(ui.available_width() - 150.0, |ui| ui.strong(&self.t("Proton Accounts")));
                ui.horizontal_right(|ui| {
                    if ui.add(Button::new(&self.t("Add Account")).small()).clicked() {
                        self.forms.username.clear();
                        self.forms.password.clear();
                        self.change("addAccount", vec![]);
                    }
                });
            });
            let ids: Vec<String> = accounts.iter().map(|account| account["accountId"].as_str().unwrap_or("").to_string()).collect();
            for (index, account) in accounts.iter().enumerate() {
                let id = ids[index].clone();
                ui.separator();
                ui.scope_id(Id::new(("settings account", &id)), |ui| {
                    ui.horizontal(|ui| {
                        let place = ui.allocate(vec2(18.0, 36.0));
                        let (colour, _, turning) = account_dot(account);
                        dot(ui, place.center(), 10.0, colour, turning);
                        ui.vertical((ui.available_width() - 300.0).max(120.0), |ui| {
                            ui.strong(&self.name_of(account));
                            let tag: String = id.chars().take(4).collect();
                            ui.secondary(&format!("a:{tag} · {}", account["message"].as_str().unwrap_or("")));
                        });
                        ui.horizontal_right(|ui| {
                            // (from the right: Remove, Sign Out or Sign In, down, up)
                            if ui.add(Button::new(&self.t("Remove")).small().tinted(Color::hex(RED).alpha(0.55))).clicked() {
                                self.confirm = Some(Confirm::Remove(id.clone()));
                            }
                            if account["signedIn"] == true || account["health"] == "connecting" {
                                if ui.add(Button::new(&self.t("Sign Out")).small()).clicked() {
                                    self.confirm = Some(Confirm::SignOut(id.clone()));
                                }
                            } else if ui.add(Button::new(&self.t("Sign In")).small()).clicked() {
                                self.reauth = Some(id.clone());
                                ui.ctx.request_relayout();
                            }
                            for (step, icon, label) in [(1i64, Icon::ChevronDown, "Move Down"), (-1, Icon::ChevronUp, "Move Up")] {
                                let to = index as i64 + step;
                                let can = to >= 0 && (to as usize) < ids.len();
                                let touched = ui.add_enabled(can, |ui| ui.add(Button::icon_only(icon).small().id(Id::new(("move", step)))));
                                if touched.hovered {
                                    tooltip(ui.ctx, touched.id, touched.rect, &self.t(label));
                                }
                                if touched.clicked && can {
                                    let mut order = ids.clone();
                                    order.swap(index, to as usize);
                                    self.change("setAccountOrder", vec![json!(order)]);
                                }
                            }
                        });
                    });
                });
            }
        });
        ui.secondary(&self.t(here(
            "Each account shows up as its own account in Calendar.app; the order set here is used throughout the app. Sign Out keeps the account listed so you can sign in again. Remove deletes it and its settings from this Mac.",
            "Each account shows up as its own account in your calendar app; the order set here is used throughout the app. Sign Out keeps the account listed so you can sign in again. Remove deletes it and its settings from this computer.",
            "Each account shows up as its own account in your calendar app; the order set here is used throughout the app. Sign Out keeps the account listed so you can sign in again. Remove deletes it and its settings from this computer.",
        )));
        ui.space(10.0);
    }

    /// The invitation emails' language, and what becomes of emails that are dealt with: per account.
    pub(super) fn settings_emails(&mut self, ui: &mut Ui) {
        let Some(account) = self.shown_account() else { return };
        let id = account["accountId"].as_str().unwrap_or("").to_string();
        let signed_in = account["signedIn"] == true;
        ui.caption(&self.t("Emails").to_uppercase());
        titled(ui, &self.t("Invitations and Mailbox"), |ui| {
            self.account_chips(ui);
            if signed_in && account["invitationsSupported"] != true {
                ui.styled_text(&self.t("The linked proton-calendar-client cannot handle invitations yet. Rebuild it with the invitations patch."), TextStyle::new(13.0), Color::hex(YELLOW));
            }
            // The language of the emails.
            let languages: Vec<(String, String)> = account["invitationEmailLanguages"].as_array().into_iter().flatten().filter_map(|language| Some((language["code"].as_str()?.to_string(), language["name"].as_str()?.to_string()))).collect();
            let same = match account["protonInviteLanguage"].as_str().and_then(|code| languages.iter().find(|(known, _)| known == code)) {
                Some((_, name)) => self.texts.with("Same as Proton Calendar ({language})", &[("language", name)]),
                None => self.t("Same as Proton Calendar"),
            };
            let labels: Vec<&str> = std::iter::once(same.as_str()).chain(languages.iter().map(|(_, name)| name.as_str())).collect();
            let chosen = account["invitationEmailLanguage"].as_str().unwrap_or("proton");
            let was = languages.iter().position(|(code, _)| code == chosen).map_or(0, |at| at + 1);
            let mut now = was;
            ui.add_enabled(!languages.is_empty(), |ui| {
                SettingsRow::new(&self.t("Language of the emails")).show(ui, |ui| {
                    ComboBox::new(&mut now, &labels).width(260.0).show(ui);
                });
            });
            if now != was {
                self.set_for(&id, "invitationEmailLanguage", json!(if now == 0 { "proton" } else { languages[now - 1].0.as_str() }));
            }
            ui.secondary(&self.t(if languages.is_empty() {
                "The linked proton-calendar-client has no translations yet (rebuild it with the languages patch); emails are in English."
            } else {
                "The emails use Proton's own texts. \"Same as Proton Calendar\" follows the invitation language set in Proton Calendar."
            }));
            if signed_in && account["invitationsSupported"] == true {
                match account["invitationEmailMode"].as_str() {
                    Some("test") => drop(ui.styled_text(&self.t("Test mode is on (Developer Options): emails go only to the allowed addresses."), TextStyle::new(13.0), Color::hex(YELLOW))),
                    Some("dry-run") => drop(ui.styled_text(&self.t("Dry run is on (Developer Options): nothing is sent and nothing changes in Proton."), TextStyle::new(13.0), Color::hex(YELLOW))),
                    _ => {}
                }
            }
            ui.separator();
            // What becomes of an email that is dealt with.
            ui.label(&self.t("The bridge can tidy your Inbox like Outlook does: invitations and updates once you have answered them, cancellations once they are in your calendar, guests' answers once Proton has them."));
            let supported = !signed_in || account["calendarEmailsSupported"] == true;
            if !supported {
                ui.styled_text(&self.t("The linked proton-calendar-client cannot do this yet. Rebuild it with patch 20."), TextStyle::new(13.0), Color::hex(YELLOW));
            }
            let ways = [("leave", "Leave them in the Inbox"), ("trash", "Move them to the Bin"), ("archive", "Move them to the Archive"), ("folder", "Move them to a folder")];
            let labels: Vec<String> = ways.iter().map(|(_, label)| self.t(label)).collect();
            let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
            let after = account["calendarEmailsAfter"].as_str().unwrap_or("leave").to_string();
            let was = ways.iter().position(|(way, _)| *way == after).unwrap_or(0);
            let mut now = was;
            ui.add_enabled(supported, |ui| {
                SettingsRow::new(&self.t("Once dealt with")).show(ui, |ui| {
                    ComboBox::new(&mut now, &labels).width(260.0).show(ui);
                });
            });
            if now != was {
                self.set_for(&id, "calendarEmailsAfter", json!(ways[now].0));
            }
            if after == "folder" {
                // (the field holds the saved name until somebody types; it is saved when it is left or on Enter)
                let saved = account["calendarEmailsFolder"].as_str().unwrap_or("").to_string();
                if self.forms.folder_of != (id.clone(), saved.clone()) {
                    self.forms.folder_of = (id.clone(), saved.clone());
                    self.forms.folder = saved.clone();
                }
                let mut left = false;
                ui.add_enabled(supported, |ui| {
                    SettingsRow::new(&self.t("Folder")).show(ui, |ui| {
                        let field = ui.add(TextEdit::new(&mut self.forms.folder).hint("Calendar").width(260.0));
                        left = !field.focused || ui.ctx.input.key(rust_glass::input::Key::Enter);
                    });
                });
                let typed: String = self.forms.folder.trim().chars().take(100).collect();
                if left && typed != saved {
                    self.forms.folder_of.1 = typed.clone();
                    self.set_for(&id, "calendarEmailsFolder", json!(typed));
                }
            }
            ui.secondary(&self.t("Only Inbox emails from the last 30 days. Starred emails, counter-proposals and answers with a note stay where they are. A missing folder is created."));
            // What it has done so far.
            if signed_in && after != "leave" {
                let status = &account["calendarEmailsStatus"];
                let text = if status.is_object() {
                    let destination = status["destination"].as_str().unwrap_or("");
                    let mut parts = Vec::new();
                    if account["invitationEmailMode"] == "dry-run" {
                        parts.push(self.texts.counted_with("Dry run: {count} email would be moved to {destination}.", "Dry run: {count} emails would be moved to {destination}.", status["wouldMove"].as_f64().unwrap_or(0.0), &[("destination", destination)]));
                    } else {
                        parts.push(self.texts.counted_with("Since the app started: {count} email moved to {destination}.", "Since the app started: {count} emails moved to {destination}.", status["moved"].as_f64().unwrap_or(0.0), &[("destination", destination)]));
                    }
                    let number = |key: &str| format!("{:.0}", status[key].as_f64().unwrap_or(0.0));
                    parts.push(self.texts.with("In your Inbox: {waiting} waiting for your answer or for Proton, {left} left for you (reasons in bridge.log).", &[("waiting", &number("waiting")), ("left", &number("left"))]));
                    if let Some(problem) = status["problem"].as_str().filter(|problem| !problem.is_empty()) {
                        parts.push(self.texts.with("Problem: {problem}", &[("problem", problem)]));
                    }
                    parts.join(" ")
                } else {
                    self.t("Starts with the next sync.")
                };
                let colour = if status["problem"].as_str().is_some_and(|problem| !problem.is_empty()) { Color::hex(RED) } else { ui.surface.secondary_color() };
                ui.styled_text(&text, TextStyle::new(13.0), colour);
            }
        });
        ui.space(10.0);
    }

    /// The Pro Version: Herbert moves in with a password, which a tip gets.
    pub(super) fn settings_pro(&mut self, ui: &mut Ui) {
        let unlocked = self.app()["proUnlocked"] == true;
        ui.caption(&self.t("Pro Version").to_uppercase());
        titled(ui, &self.t("Activate Amazingness"), |ui| {
            let mut on = unlocked;
            SettingsRow::new(&self.t("Pro version")).show(ui, |ui| {
                ui.add(Toggle::new(&mut on).tint(ui.ctx.theme.accent));
            });
            if on && !unlocked {
                // (it stays off until the password is given)
                self.forms.unlocking = true;
                self.forms.pro_wrong = false;
            } else if !on && unlocked {
                self.set("proUnlocked", json!(false));
            }
            ui.secondary(&self.t("Fall in love with Herbert, the courier unicorn. He will move into the side panel, and amazify your daily life."));
            if self.forms.unlocking && !unlocked {
                ui.space(4.0);
                ui.label(&self.t("Password"));
                let typed = ui.add(TextEdit::new(&mut self.forms.pro_password).password().width(260.0));
                if self.forms.pro_wrong {
                    ui.styled_text(&self.t("That is not the password."), TextStyle::new(13.0), Color::hex(RED));
                }
                ui.horizontal(|ui| {
                    let go = ui.prominent_button(&self.t("Unlock")).clicked() || (typed.focused && ui.ctx.input.key(rust_glass::input::Key::Enter));
                    if go && !self.forms.pro_password.is_empty() {
                        let password = self.forms.pro_password.clone();
                        self.ask("unlockPro", vec![json!(password)], Asked::Unlock);
                    }
                    if ui.button(&self.t("Cancel")).clicked() {
                        self.forms.unlocking = false;
                        self.forms.pro_password.clear();
                    }
                });
            }
            ui.separator();
            ui.strong(&self.t("Support to Unlock"));
            ui.label(&self.texts.plain("Neutron Calendar Bridge is free and Open Source software — and will always be. I am investing a lot of love and time into making my apps, and love to share them with the world.<br>By supporting me with a tip, you encourage me to keep my apps up to date and running, and to fix in case an external dependency or system update breaks them."));
            if ui.add(Button::new("Support me on Ko-fi").icon(Icon::Heart).tinted(Color::hex(0x72a4f2).alpha(0.7))).clicked() {
                self.ask("openExternal", vec![json!("https://ko-fi.com/P2U529ZTW5")], Asked::Nothing);
            }
            ui.label(&self.t("My gratitude for your donation will include:"));
            for perk in [
                "<strong>for 5€ or more:</strong> Proof of your amazingness - Unlocks the Pro version of my app",
                "<strong>for 10€ or more:</strong> 1 Premium Support Ticket - Whenever you have an issue with my app, I will fix it for you",
                "<strong>for 20€ or more:</strong> 1 Feature Request for any of my apps",
            ] {
                ui.secondary(&format!("•  {}", self.texts.plain(perk)));
            }
            ui.label(&self.texts.plain("Thank You & Stay Amazing ❤️"));
        });
        ui.space(10.0);
    }

    /// For testing and tracing: whether emails really go out, how much the log says, and what was asked of Proton.
    pub(super) fn settings_developer(&mut self, ui: &mut Ui) {
        let app = self.app().clone();
        let developer = app["developerMode"] == true;
        ui.caption(&self.t("Developer").to_uppercase());
        titled(ui, &self.t("Developer Options"), |ui| {
            let mut on = developer;
            SettingsRow::new(&self.t("Enable developer options")).show(ui, |ui| {
                ui.add(Toggle::new(&mut on).tint(ui.ctx.theme.accent));
            });
            if on != developer {
                self.set("developerMode", json!(on));
            }
            ui.secondary(&self.t("For testing and troubleshooting. The bridge works fully without them; while this is off, none of them is active."));
            if !developer {
                return;
            }
            ui.separator();
            ui.caption(&self.t("Invitation emails").to_uppercase());
            let setting = app["invitationEmailModeSetting"].as_str().unwrap_or("live").to_string();
            let live = setting != "dry-run";
            let mut now = live;
            SettingsRow::new(&self.t("Send invitation emails")).show(ui, |ui| {
                ui.add(Toggle::new(&mut now).tint(ui.ctx.theme.accent));
            });
            if now && !live {
                self.confirm = Some(Confirm::Live);
            } else if !now && live {
                self.set("invitationEmailMode", json!("dry-run"));
            }
            ui.secondary(&self.t(match app["invitationEmailMode"].as_str().unwrap_or("live") {
                "test" => "Test mode (set in the configuration file): only the listed addresses get emails; a change that would email anyone else is refused.",
                "dry-run" => "Off: nothing is sent and nothing changes in Proton; the emails that would have gone out are written to the log and listed on the Overview. For trying things out without emailing anyone.",
                _ => "On: invitations, updates, cancellations and answers are emailed just like from Proton Calendar.",
            }));
            ui.separator();
            ui.caption(&self.t("Detailed logging").to_uppercase());
            let ways = [("off", "Off"), ("24h", "On for 24 hours"), ("on", "On until switched off")];
            let labels: Vec<String> = ways.iter().map(|(_, label)| self.t(label)).collect();
            let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
            let detailed = app["detailedLogging"].as_str().unwrap_or("off").to_string();
            let was = ways.iter().position(|(way, _)| *way == detailed).unwrap_or(0);
            let mut chosen = was;
            SettingsRow::new(&self.t("Detailed logging")).show(ui, |ui| {
                ComboBox::new(&mut chosen, &labels).width(240.0).show(ui);
            });
            if chosen != was {
                self.set("detailedLogging", json!(ways[chosen].0));
            }
            let until = &app["detailedLoggingUntil"];
            ui.secondary(&if detailed == "24h" && until.as_f64().is_some_and(|until| until > 0.0) {
                let at = chrono::DateTime::from_timestamp_millis(until.as_f64().unwrap_or(0.0) as i64).map(|at| at.with_timezone(&chrono::Local).format("%a %H:%M").to_string()).unwrap_or_default();
                self.texts.with("On until {until}: the log includes private details (titles, addresses, email text).", &[("until", &at)])
            } else if detailed == "on" {
                self.t("On: the log includes private details (titles, addresses, email text) until you switch it off.")
            } else {
                self.t("The log normally leaves out private details such as event titles and addresses. Switch this on only while tracing a problem.")
            });
            let now = ui.ctx.time;
            let label = self.t(if now < self.forms.deleted_until { "Deleted" } else { "Delete the Logs" });
            if ui.button(&label).clicked() {
                self.forms.deleted_until = now + 1.5;
                self.ask("deleteLogs", vec![], Asked::Nothing);
                ui.ctx.request_repaint_after(std::time::Duration::from_millis(1600));
            }
            ui.secondary(&self.t("Private details already logged stay in the log until you delete it."));
            // What was asked of Proton, in numbers (English, as in the simple window: a tool for tracing).
            let stats = &app["requestStats"];
            if stats.is_object() {
                ui.separator();
                ui.caption(&self.t("Requests to Proton").to_uppercase());
                for (name, value) in stats.as_object().into_iter().flatten() {
                    let shown = match value {
                        Json::Object(parts) => parts.iter().map(|(key, value)| format!("{key} {value}")).collect::<Vec<_>>().join(" · "),
                        other => other.to_string(),
                    };
                    row(ui, name, &shown);
                }
            }
        });
        ui.space(10.0);
    }

    // ─── About the app ─────────────────────────────────────────────

    pub(super) fn info(&mut self, ui: &mut Ui) {
        let app = self.app().clone();
        let version = app["appVersion"].as_str().unwrap_or("").to_string();
        ui.heading(&format!("Neutron Calendar Bridge  v{version}"));
        ui.secondary(&self.t("Proton Calendar in Calendar.app and Thunderbird"));
        ui.space(6.0);

        ui.caption(&self.t("Info").to_uppercase());
        titled(ui, &self.t("What This App Does"), |ui| {
            ui.label(&self.t("Signs in to Proton, keeps an encrypted copy of your calendars on this Mac and serves it to Calendar.app, Thunderbird or any other CalDAV app, with changes flowing both ways. Your calendars are decrypted here only and never pass through anyone else's server."));
            ui.secondary(&self.t("Unofficial: not affiliated with or endorsed by Proton AG. Proton and Proton Calendar are trademarks of Proton AG. Free and open source (GPL-3.0)."));
        });
        ui.space(10.0);

        ui.caption(&self.t("Version").to_uppercase());
        let update = self.state["update"].clone();
        let status = update["status"].as_str().unwrap_or("unsupported").to_string();
        titled(ui, &format!("{} {version}", self.t("Version")), |ui| {
            ui.horizontal(|ui| {
                if ui.button(&self.t("Changelog")).clicked() {
                    match &self.changelog {
                        Some(_) => self.changelog_open = true,
                        None => self.ask("getChangelog", vec![], Asked::Changelog),
                    }
                }
                let busy = matches!(status.as_str(), "unsupported" | "checking" | "downloading" | "downloaded");
                if ui.add_enabled(!busy, |ui| ui.button(&self.t("Check for Updates")).clicked()) {
                    self.state["update"]["status"] = json!("checking");
                    self.ask("checkForUpdates", vec![], Asked::Update);
                }
                if status == "downloaded" && ui.prominent_button(&self.t("Restart to Update")).clicked() {
                    self.ask("installUpdate", vec![], Asked::Nothing);
                }
            });
            let found = update["version"].as_str().unwrap_or("");
            let text = match status.as_str() {
                "checking" => self.t("Checking for updates…"),
                "up-to-date" => self.t("You have the newest version."),
                "downloading" => self.texts.with("Downloading {version}… {percent}%", &[("version", found), ("percent", &format!("{:.0}", update["percent"].as_f64().unwrap_or(0.0)))]),
                "downloaded" => self.texts.with("Version {version} is downloaded. Restart to Update installs it now; otherwise it is installed when the app quits.", &[("version", found)]),
                "error" => self.texts.with("The check failed: {error}", &[("error", update["error"].as_str().unwrap_or(""))]),
                "idle" if update["automatic"] != false => self.t("Checked automatically a minute after start and then daily; new versions come from GitHub Releases."),
                "idle" => self.t("Automatic checks are off (Settings → General); the button checks now."),
                _ => self.t("Updates are checked in the installed app only."),
            };
            let colour = if status == "error" { Color::hex(RED) } else { ui.surface.secondary_color() };
            ui.styled_text(&text, TextStyle::new(13.0), colour);
        });
        ui.space(10.0);

        ui.caption(&self.t("Help").to_uppercase());
        titled(ui, &self.t("Manual and Source Code"), |ui| {
            ui.label(&self.t("The app's home is its GitHub repository: the manual, the detailed rules, everything about building it, the changelog and the place to report a problem. The links open in your browser."));
            let home = "https://github.com/to-bi-s/neutron-calendar-bridge";
            ui.horizontal(|ui| {
                self.outside(ui, &self.t("Manual (README)"), &format!("{home}#readme"));
                self.outside(ui, &self.t("What the Bridge Does, in Detail"), &format!("{home}/blob/main/docs/BEHAVIOUR.md"));
            });
            ui.horizontal(|ui| {
                self.outside(ui, &self.t("Building and Developing"), &format!("{home}/blob/main/docs/DEVELOPMENT.md"));
                self.outside(ui, &self.t("Report a Problem"), &format!("{home}/issues"));
            });
        });
        ui.space(10.0);

        ui.caption(&self.t("Credits").to_uppercase());
        titled(ui, &self.t("Who Made This"), |ui| {
            ui.strong(&self.t("Original Author"));
            ui.label(&self.texts.plain(r##"<strong><a href="#" class="external-link" data-href="https://github.com/TactlessAutist">Tactless Autist</a></strong> wrote <a href="#" class="external-link" data-href="https://github.com/TactlessAutist/proton-calendar-sync">proton-calendar-sync</a>, an Electron app, and the <a href="#" class="external-link" data-href="https://github.com/TactlessAutist/proton-calendar-client">proton-calendar-client</a> library it builds on."##));
            self.outside(ui, "github.com/TactlessAutist", "https://github.com/TactlessAutist");
            ui.space(4.0);
            ui.strong(&self.t("This Fork"));
            ui.label(&self.texts.plain(r##"<strong><a href="#" class="external-link" data-href="https://github.com/to-bi-s">Tobi</a></strong> forked it as <em>Neutron Calendar Bridge</em> and added what makes it a daily driver: meetings like in Proton Calendar (invitations, answers, updates and cancellations emailed from your calendar app, end-to-end to Proton users, in Proton's 34 languages), repeating events and reminders in both directions, Thunderbird and other CalDAV apps, several accounts, Proton Meet and Zoom links, offline edits, one-click setup, the sign-in under the bridge's own name, automatic updates, six languages — and privacy throughout: an encrypted local copy, a quiet log, nothing reported anywhere. For 2.0.0 he ported the whole app from Electron to Rust. <a href="#" class="external-link" data-href="https://github.com/to-bi-s/neutron-calendar-bridge">github.com/to-bi-s/neutron-calendar-bridge</a>"##));
            ui.space(4.0);
            ui.strong(&self.t("Built On"));
            ui.label(&self.texts.plain(r##"Proton's open-source <a href="#" class="external-link" data-href="https://github.com/ProtonMail/WebClients">WebClients</a> code for login, keys and event encryption, vendored into the client library."##));
        });
        ui.space(10.0);

        ui.caption(&self.t("License").to_uppercase());
        titled(ui, "GPL-3.0-only", |ui| {
            ui.label(&self.texts.plain(r##"Free software: you may run, study, share and change it under the terms of the <a href="#" class="external-link" data-href="https://www.gnu.org/licenses/gpl-3.0.html">GNU General Public License v3</a>. Copyright © 2026 Tactless Autist (original work) and Tobi (modifications). Unofficial: not affiliated with or endorsed by Proton AG."##));
            ui.label(&self.texts.plain(r##"The app contains open-source code by others, each under its own license: <a href="#" class="external-link" data-href="app:third-party-licenses">Third-Party Licenses</a>."##));
            ui.horizontal(|ui| {
                self.outside(ui, "GNU General Public License v3", "https://www.gnu.org/licenses/gpl-3.0.html");
                self.outside(ui, &self.t("Third-Party Licenses"), "app:third-party-licenses");
            });
        });
    }

    // ─── Setting up a calendar app ─────────────────────────────────

    /// A value to copy with a click: what it is, the value, and for a moment that it was copied. The bridge's
    /// password is never in the window: the app puts it on the clipboard itself, and takes it off again.
    fn copy_card(&mut self, ui: &mut Ui, account: &str, name: &str, value: &str, password: bool, width: f32) {
        let now = ui.ctx.time;
        let key = format!("{account}:{name}:{value}");
        let copied = self.forms.copied.as_ref().is_some_and(|(what, until)| *what == key && now < *until);
        let (_, rect) = ui.scope(|ui| {
            ui.vertical(width, |ui| {
                ui.caption(&self.t(name).to_uppercase());
                ui.strong(&if copied { self.t("Copied") } else { value.to_string() });
            });
        });
        let touched = ui.interact(Id::new(("copy", &key)), rect, Sense::Click);
        if touched.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
            let ink = ui.surface.text_color();
            ui.painter().fill(rect.expand(4.0), 8.0, ink.alpha(0.07));
        }
        if touched.clicked {
            if password {
                self.ask("copyCalDAVPassword", vec![json!(account)], Asked::Nothing);
            } else {
                ui.ctx.copy_text(value);
            }
            self.forms.copied = Some((key, now + 1.2));
            ui.ctx.request_repaint_after(std::time::Duration::from_millis(1300));
        }
    }

    /// Whether a calendar app has been asking: a word, its colour, and a sentence. Within three hours it is
    /// connected. (setup.rs: `app_status`)
    fn app_seen(&self, seen: &Json, name: &str, never: (&str, u32)) -> (String, u32, Option<String>) {
        let at = &seen["lastRequestAt"];
        match at.as_f64().filter(|at| *at > 0.0) {
            None => (self.t(never.0), never.1, None),
            Some(last) => {
                let now = chrono::Local::now().timestamp_millis() as f64;
                let when = self.relative(at, true);
                if now - last < 3.0 * 3600.0 * 1000.0 {
                    (self.t("Connected"), GREEN, Some(self.texts.with("{app} is connected (last request {when}).", &[("app", name), ("when", &when)])))
                } else {
                    (self.t("Quiet"), GREY, Some(self.texts.with("{app} last asked {when}.", &[("app", name), ("when", &when)])))
                }
            }
        }
    }

    /// A setup tile's head: whose it is, how it is set up, and how it stands.
    fn setup_head(&self, ui: &mut Ui, whose: &str, how: &str, state: &(String, u32, Option<String>)) {
        ui.horizontal(|ui| {
            ui.vertical(ui.available_width() - 130.0, |ui| {
                ui.caption(&self.t(whose).to_uppercase());
                ui.strong(&self.t(how));
            });
            ui.vertical(120.0, |ui| ui.horizontal_right(|ui| pill(ui, &state.0.to_uppercase(), Color::hex(state.1).alpha(0.2), Color::hex(state.1))));
        });
    }

    pub(super) fn setup_page(&mut self, ui: &mut Ui) {
        ui.heading(&self.t("Setup"));
        ui.space(6.0);
        self.account_chips(ui);
        let Some(account) = self.shown_account() else { return };
        let id = account["accountId"].as_str().unwrap_or("").to_string();
        // What a calendar app needs to connect: the app's answer, or what the state has of it.
        let value = |key: &str| {
            let of = |from: &Json| from[key].as_str().map(str::to_string).or_else(|| from[key].as_f64().map(|number| format!("{number:.0}")));
            of(&self.connection).or_else(|| of(&account["caldav"])).unwrap_or_else(|| "-".to_string())
        };
        let (host, port, username, path) = (value("host"), value("port"), value("username"), value("serverPath"));
        let home = format!("http://{host}:{port}/calendars/{username}/");
        let width = ((ui.available_width() - 48.0) / 3.0).max(120.0);

        // Calendar.app, on the Mac: a profile sets it up.
        if cfg!(target_os = "macos") {
            let seen = self.app_seen(&account["calendarApp"], "Calendar.app", ("Not set up", GREY));
            tile(ui, |ui| {
                self.setup_head(ui, "Apple Calendar", "Auto Setup", &seen);
                let never = account["calendarApp"]["lastRequestAt"].as_f64().unwrap_or(0.0) <= 0.0;
                let when = self.relative(&account["calendarApp"]["lastRequestAt"], true);
                ui.label(&if never {
                    self.t("Click Set Up Calendar.app and follow the steps.")
                } else if seen.1 == GREEN {
                    self.texts.with("Calendar.app is connected (last request {when}). Nothing to do.", &[("when", &when)])
                } else {
                    self.texts.with("Calendar.app last asked {when}. If the account is gone from Calendar.app, set it up again.", &[("when", &when)])
                });
                ui.horizontal(|ui| {
                    if ui.prominent_button(&self.t(if never { "Set Up Calendar.app" } else { "Set Up Calendar.app Again" })).clicked() {
                        self.ask("setUpCalendarApp", vec![json!(id)], Asked::Profile);
                    }
                    let settings = ui.button(&self.t("Open System Settings"));
                    if settings.hovered {
                        tooltip(ui.ctx, settings.id, settings.rect, &self.t("System Settings → General → Device Management (Profiles)"));
                    }
                    if settings.clicked {
                        self.ask("openProfilesSettings", vec![], Asked::Nothing);
                    }
                });
                if let Some(error) = self.forms.profile_error.clone() {
                    let error = if error.is_empty() { String::new() } else { format!(" ({error})") };
                    ui.styled_text(&self.texts.with("macOS did not take the profile{error}. Use \"Manual Setup\" below.", &[("error", &error)]), TextStyle::new(13.0), Color::hex(RED));
                }
                if self.forms.profile_opened {
                    let name = account["calendarAppAccountName"].as_str().filter(|name| !name.is_empty()).unwrap_or("Proton");
                    self.steps(ui, &[
                        self.texts.plain("In <strong>System Settings → General → Device Management</strong>, double-click <strong>Neutron Calendar Bridge</strong> and click <strong>Install</strong>."),
                        self.texts.with("Calendar.app then shows your calendars under {account} within a minute.", &[("account", name)]),
                    ]);
                }
                ui.space(4.0);
                ui.caption(&self.t("Switch Off Reminders").to_uppercase());
                ui.secondary(&self.texts.plain("macOS turns <strong>Reminders</strong> on for every new account. Switch it off in <strong>System Settings → Internet Accounts</strong>: Proton Calendar has no tasks."));
                self.details(ui, &[
                    self.texts.plain("On macOS 13 and 14 the profile is under <strong>Privacy &amp; Security → Profiles</strong>."),
                    self.t("The profile shows as \"not verified\": it was made on this Mac by the bridge, not signed by Apple, and holds only the account settings listed under \"Manual Setup\" below."),
                    self.t("If you had added the bridge to Calendar.app by hand before, remove that account (Calendar.app → Settings → Accounts) so the calendars are not listed twice. (An account added by hand can be named there; the one from the profile cannot be renamed.)"),
                    self.t("The account is tied to the profile: to remove it later, remove the profile in System Settings. The profile file is kept in the app's folder for a few minutes only, because it holds the bridge's password."),
                    self.t("Once connected, set up again only for another Mac user account, or after the account was removed from Calendar.app."),
                    self.t("With Reminders left on, Reminders keeps asking the bridge for a task list (refused, harmless)."),
                ]);
                ui.separator();
                ui.strong(&self.t("Manual Setup"));
                ui.secondary(&self.t("If you would rather not install a profile."));
                if ui.button(&self.t(if self.forms.manual { "Hide Instructions" } else { "Show Instructions" })).clicked() {
                    self.forms.manual = !self.forms.manual;
                    ui.ctx.request_relayout();
                }
                if self.forms.manual {
                    ui.space(4.0);
                    ui.horizontal(|ui| {
                        self.copy_card(ui, &id, "Server address", &host, false, width);
                        self.copy_card(ui, &id, "Port", &port, false, width);
                        self.copy_card(ui, &id, "Username", &username, false, width);
                    });
                    ui.space(4.0);
                    ui.horizontal(|ui| {
                        let password = self.connection["password"].as_str().filter(|_| self.forms.show_password).map_or_else(|| "••••••••••••".to_string(), str::to_string);
                        self.copy_card(ui, &id, "Password", &password, true, width);
                        self.copy_card(ui, &id, "Server path", &path, false, width);
                        ui.vertical(width, |ui| {
                            ui.caption(&self.t("Security").to_uppercase());
                            ui.strong(&self.t("HTTP only on 127.0.0.1"));
                        });
                    });
                    if ui.add(Button::new(&self.t(if self.forms.show_password { "Hide Password" } else { "Show Password" })).icon(Icon::Eye).small()).clicked() {
                        self.forms.show_password = !self.forms.show_password;
                    }
                    ui.space(4.0);
                    self.steps(ui, &[
                        self.texts.plain("Open Calendar.app and add an <strong>Other CalDAV Account</strong>."),
                        self.texts.plain("Choose <strong>Advanced</strong> and enter the values above."),
                        self.texts.plain("Leave <strong>Use SSL</strong> off — the bridge listens only on <strong>127.0.0.1</strong>."),
                        self.t("New calendars can be made here or in Proton. Deleting a calendar in Calendar.app only takes it out of Calendar.app (it stays in Proton; the Calendars page ticks it again)."),
                        self.texts.plain("Invitations: Accept, Maybe and Decline in Calendar.app email your answer to the organizer, and meetings you organize email your guests, like from Proton Calendar. The language of the emails is under <strong>Settings → Emails</strong>."),
                    ]);
                }
            });
            ui.space(10.0);
        }

        // A calendar app that sends a wrong password for the bridge.
        if account["caldavLogin"].is_object() {
            let trouble = &account["caldavLogin"];
            let (app, plain) = self.login_trouble(trouble);
            tile(ui, |ui| {
                ui.caption(&self.texts.with("{app} Cannot Sign In", &[("app", &app)]).to_uppercase());
                if trouble["savedPasswordUnreadable"] == true {
                    ui.label(&plain);
                    return;
                }
                let tries = self.texts.counted("once", "{count} times", trouble["attempts"].as_f64().unwrap_or(0.0));
                ui.label(&self.texts.with("{app} sent a wrong password for the bridge {tries} since {since} (last at {last}) — probably one from before. Give it the password shown below:", &[("app", &app), ("tries", &tries), ("since", &self.clock(&trouble["since"])), ("last", &self.clock(&trouble["lastAt"]))]));
                let now = ui.ctx.time;
                let key = format!("{id}:trouble");
                let copied = self.forms.copied.as_ref().is_some_and(|(what, until)| *what == key && now < *until);
                ui.horizontal(|ui| {
                    ui.label(&format!("1. {}", self.t("Copy the password:")));
                    if ui.add(Button::new(&self.t(if copied { "Copied (for 90 s)" } else { "Copy Password" })).small()).clicked() {
                        self.ask("copyCalDAVPassword", vec![json!(id)], Asked::Nothing);
                        self.forms.copied = Some((key, now + 1.5));
                        ui.ctx.request_repaint_after(std::time::Duration::from_millis(1600));
                    }
                });
                ui.label(&format!("2. {}", if app == "Calendar.app" {
                    self.texts.plain("Enter it when Calendar.app asks for the password of the bridge account, or in Calendar.app → <strong>Settings → Accounts</strong> → the bridge account → <strong>Server Settings</strong> → <strong>Password</strong>.")
                } else {
                    self.t("Enter it when the app asks for the password of the bridge account, or replace the saved one in the app's password settings.")
                }));
            });
            ui.space(10.0);
        }

        // Thunderbird.
        let seen = self.app_seen(&account["thunderbird"], "Thunderbird", ("Not set up", GREY));
        tile(ui, |ui| {
            self.setup_head(ui, "Thunderbird", "Manual Setup", &seen);
            if let Some(line) = &seen.2 {
                ui.label(line);
            }
            ui.secondary(&self.t("Adds all calendars of this account to Thunderbird in one go. Click a value to copy it."));
            ui.space(4.0);
            ui.horizontal(|ui| {
                self.copy_card(ui, &id, "Username", &username, false, width);
                self.copy_card(ui, &id, "Location", &home, false, width);
                self.copy_card(ui, &id, "Password", &self.t("Click to copy"), true, width);
            });
            ui.space(4.0);
            self.steps(ui, &[
                self.texts.plain("In Thunderbird's calendar: <strong>New Calendar → On the Network</strong>. Enter the username and location, click <strong>Find Calendars</strong>, and give the password when asked."),
                self.t("Tick the calendars you want."),
                self.texts.plain("For each new calendar: right-click it → <strong>Properties</strong> → <strong>Email: None</strong>."),
            ]);
            ui.space(4.0);
            ui.caption(&self.t("Email: None").to_uppercase());
            ui.secondary(&self.texts.plain(here(
                "With an email identity, Thunderbird sends invitations itself, and they fail. With <strong>None</strong>, the bridge sends them, as for Calendar.app.",
                "With an email identity, Thunderbird sends invitations itself, and they fail. With <strong>None</strong>, the bridge sends them.",
                "With an email identity, Thunderbird sends invitations itself, and they fail. With <strong>None</strong>, the bridge sends them.",
            )));
            let bridges = self.t(here("The password is the bridge's (the one Calendar.app uses), not your Proton password.", "The password is the bridge's, not your Proton password.", "The password is the bridge's, not your Proton password."));
            self.details(ui, &[
                self.t("Thunderbird checks every 30 minutes; under Properties, \"Refresh Calendar: Every minute\" shows changes sooner."),
                bridges,
                self.t("Guests' answers show as small icons next to each attendee when you open a meeting."),
                self.t("Thunderbird's warning to assign an email identity can be closed: the bridge takes care of invitations."),
                self.t("Proton has no categories, attachments or links field, and no privacy setting: those are dropped on save. Links in the description and \"Show time as free\" are kept; a Tentative status is not (Proton has none)."),
                self.t("A recurring invitation is answered from the occurrence you open; the bridge passes that on as your answer for the whole series, as Proton Calendar does (Proton takes one answer per series). The Attendance entries in the context menu stay empty without an email identity."),
            ]);
        });
        ui.space(10.0);

        // Any other calendar app.
        let other = account["otherClient"]["name"].as_str().filter(|name| !name.is_empty()).map_or_else(|| self.t("Another app"), str::to_string);
        let seen = self.app_seen(&account["otherClient"], &other, ("Untested", YELLOW));
        tile(ui, |ui| {
            self.setup_head(ui, "Other Calendar Apps", "Manual Setup", &seen);
            if let Some(line) = &seen.2 {
                ui.label(line);
            }
            ui.secondary(&self.t(here(
                "The bridge is a CalDAV server on this Mac, so other calendar apps (BusyCal, Fantastical, …) should work with it too. Only Calendar.app and Thunderbird have been tried so far. Click a value to copy it.",
                "The bridge is a CalDAV server on this computer, so other calendar apps (GNOME Calendar, Evolution, KOrganizer, …) should work with it too. Only Thunderbird has been tried so far on Linux. Click a value to copy it.",
                "The bridge is a CalDAV server on this computer, so calendar apps that speak CalDAV (eM Client, …) should work with it too. Outlook does not speak CalDAV and cannot connect to the bridge. Nothing has been tried on Windows yet; Thunderbird is set up as above. Click a value to copy it.",
            )));
            ui.space(4.0);
            ui.horizontal(|ui| {
                self.copy_card(ui, &id, "Server URL", &format!("http://{host}:{port}{path}"), false, width);
                self.copy_card(ui, &id, "Username", &username, false, width);
                self.copy_card(ui, &id, "Password", &self.t("Click to copy"), true, width);
            });
            ui.space(4.0);
            ui.horizontal(|ui| {
                self.copy_card(ui, &id, "Server address", &host, false, width);
                self.copy_card(ui, &id, "Port", &port, false, width);
                self.copy_card(ui, &id, "Calendar home", &home, false, width);
            });
            ui.space(4.0);
            self.steps(ui, &[
                self.texts.plain("In the app, add a <strong>CalDAV</strong> account (often called \"Other CalDAV\", \"Generic CalDAV\" or \"On the Network\") with the server URL, username and password above."),
                self.texts.plain("Leave <strong>SSL/TLS</strong> off: the bridge listens only on <strong>127.0.0.1</strong>. If the app asks for server, port and path separately, use the second row; if it finds no calendars from the server URL, try the calendar home."),
                self.t("Let the app find the calendars and tick the ones you want. Each Proton account has its own username: add one CalDAV account per Proton account."),
                self.t("If the app can send invitations itself (an email identity or an \"invitations via\" setting), switch that off: the bridge emails invitations and answers through Proton."),
                self.t("Make a test event in the app and look for it in Proton Calendar; then one in Proton and refresh the app. If the app refreshes rarely, shorten its interval."),
            ]);
            ui.space(4.0);
            ui.caption(&self.t("Tried another app?").to_uppercase());
            ui.secondary(&self.texts.plain(r##"Please tell what worked and what did not at <a href="#" class="external-link" data-href="https://github.com/to-bi-s/neutron-calendar-bridge/issues">github.com/to-bi-s/neutron-calendar-bridge</a>. Detailed logging (Settings) shows every request in the log; mind that it then holds private details."##));
            self.outside(ui, &self.t("Report a Problem"), "https://github.com/to-bi-s/neutron-calendar-bridge/issues");
            self.details(ui, &[
                self.t(here("The password is the bridge's (the one Calendar.app uses), not your Proton password.", "The password is the bridge's, not your Proton password.", "The password is the bridge's, not your Proton password.")),
                self.t(here("Only apps on this Mac can reach the bridge; a phone or another computer cannot.", "Only apps on this computer can reach the bridge; a phone or another computer cannot.", "Only apps on this computer can reach the bridge; a phone or another computer cannot.")),
                self.t("Proton Calendar has no tasks: a task list (VTODO) is refused. Events, repeats, alerts, invitations and answers are supported."),
            ]);
        });
        ui.ctx.request_repaint_after(std::time::Duration::from_secs(15));
    }

    // ─── What the window asks, and the changelog ───────────────────

    pub(super) fn dialogs(&mut self, ctx: &mut Context) {
        if let Some(confirm) = self.confirm.clone() {
            let accounts = self.accounts();
            let name = |id: &str| accounts.iter().find(|account| account["accountId"] == id).map_or_else(String::new, |account| self.name_of(account));
            let (title, message, yes) = match &confirm {
                Confirm::SignOut(id) if accounts.len() > 1 => (self.t("Sign Out"), self.texts.with("Sign {account} out? Its calendars stop syncing until you sign it in again.", &[("account", &name(id))]), self.t("Sign Out")),
                Confirm::SignOut(_) => (self.t("Sign Out"), self.t("Sign out of Proton? Calendar.app will stop syncing until you sign back in."), self.t("Sign Out")),
                Confirm::Remove(id) => (
                    self.t("Remove"),
                    self.texts.with("Remove {account} from the bridge? Its local copy, settings and Calendar.app password on this Mac are deleted; its calendars leave Calendar.app with the next refresh. Nothing changes in Proton.", &[("account", &name(id))]),
                    self.t("Remove"),
                ),
                Confirm::Live => (self.t("Send invitation emails"), self.t("Live mode: answers from Calendar.app are emailed to the real organizers. Switch to live?"), self.t("Continue")),
            };
            let mut open = true;
            let cancel = self.t("Cancel");
            let chosen = alert(ctx, Id::new("confirm"), &mut open, &title, &message, &[cancel.as_str(), yes.as_str()]);
            if chosen == Some(1) {
                match confirm {
                    Confirm::SignOut(id) => self.change("signOut", vec![json!(id)]),
                    Confirm::Remove(id) => self.change("removeAccount", vec![json!(id)]),
                    Confirm::Live => self.set("invitationEmailMode", json!("live")),
                }
            }
            if chosen.is_some() || !open {
                self.confirm = None;
            }
        }
        if self.changelog_open {
            let mut open = true;
            let text = self.changelog.clone().unwrap_or_default();
            let (title, close) = (self.t("Changelog"), self.t("Close"));
            let high = (ctx.screen.height() - 120.0).clamp(240.0, 620.0);
            let mut closed = false;
            sheet(ctx, Id::new("changelog"), &mut open, 620.0, high, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(ui.available_width() - 90.0, |ui| ui.subheading(&title));
                    ui.horizontal_right(|ui| closed = ui.button(&close).clicked());
                });
                ScrollArea::new().show(ui, |ui| {
                    // (the changelog's own markup, as far as it goes: headings, lists, paragraphs)
                    for line in text.lines().map(str::trim_end).filter(|line| *line != "# Changelog") {
                        let plain = line.replace("**", "").replace('`', "");
                        if let Some(heading) = plain.strip_prefix("## ") {
                            ui.space(8.0);
                            ui.strong(heading);
                        } else if let Some(heading) = plain.strip_prefix("### ") {
                            ui.space(4.0);
                            ui.strong(heading);
                        } else if let Some(item) = plain.trim_start().strip_prefix("- ") {
                            ui.horizontal(|ui| {
                                ui.vertical(14.0, |ui| ui.secondary("•"));
                                ui.vertical(ui.available_width(), |ui| ui.label(item));
                            });
                        } else if !plain.trim().is_empty() {
                            ui.label(plain.trim());
                        }
                    }
                });
            });
            if !open || closed || ctx.input.key(rust_glass::input::Key::Escape) {
                self.changelog_open = false;
            }
        }
    }
}
