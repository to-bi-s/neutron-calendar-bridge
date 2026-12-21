//! One-click setup of Calendar.app: a macOS configuration profile with the bridge's CalDAV account. Its identifiers are
//! always the same for an account, so installing it again replaces the account instead of adding another.
//!
//! Upstream: src/main/caldav-profile.ts.

use sha1::{Digest, Sha1};

pub struct Profile<'a> {
    /// As Calendar.app lists the account.
    pub account_name: &'a str,
    pub identifier: &'a str,
    pub description: &'a str,
    pub host: &'a str,
    pub port: u16,
    pub username: &'a str,
    pub password: &'a str,
    pub principal_path: &'a str,
}

pub const PROFILE_FILE_NAME: &str = "Neutron Calendar Bridge.mobileconfig";
const NAME: &str = "Neutron Calendar Bridge";

/// The same name always gives the same UUID (version 5's shape).
pub fn stable_uuid(name: &str) -> String {
    let mut hash = Sha1::digest(format!("neutron-calendar-bridge:{name}"));
    hash[6] = hash[6] & 0x0f | 0x50;
    hash[8] = hash[8] & 0x3f | 0x80;
    let hex = hex::encode_upper(&hash[..16]);
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

impl Profile<'_> {
    pub fn text(&self) -> Result<String, String> {
        if self.username.is_empty() || self.password.is_empty() {
            return Err("the CalDAV user name and password are not known yet".into());
        }
        let inner = |key: &str, value: &str| format!("\t\t\t<key>{key}</key>\n\t\t\t{value}\n");
        let string = |text: &str| format!("<string>{}</string>", escaped(text));
        let payload = format!("{}.caldav", self.identifier);
        let account: String = [
            ("PayloadType", string("com.apple.caldav.account")),
            ("PayloadVersion", "<integer>1</integer>".into()),
            ("PayloadIdentifier", string(&payload)),
            ("PayloadUUID", string(&stable_uuid(&payload))),
            ("PayloadDisplayName", string(&format!("{} ({NAME})", self.account_name))),
            ("PayloadDescription", string(&format!("The \"{}\" CalDAV account for Calendar.app, served by {NAME}", self.account_name))),
            ("PayloadOrganization", string(NAME)),
            ("CalDAVAccountDescription", string(self.account_name)),
            ("CalDAVHostName", string(self.host)),
            ("CalDAVPort", format!("<integer>{}</integer>", self.port)),
            ("CalDAVUseSSL", "<false/>".into()),
            ("CalDAVUsername", string(self.username)),
            ("CalDAVPassword", string(self.password)),
            ("CalDAVPrincipalURL", string(&format!("http://{}:{}{}", self.host, self.port, self.principal_path))),
        ].iter().map(|(key, value)| inner(key, value)).collect();
        let outer = |key: &str, value: &str| format!("\t<key>{key}</key>\n\t{value}\n");
        let about: String = [
            ("PayloadDescription", string(self.description)),
            ("PayloadDisplayName", string(NAME)),
            ("PayloadIdentifier", string(self.identifier)),
            ("PayloadOrganization", string(NAME)),
            ("PayloadRemovalDisallowed", "<false/>".into()),
            ("PayloadScope", string("User")),
            ("PayloadType", string("Configuration")),
            ("PayloadUUID", string(&stable_uuid(self.identifier))),
            ("PayloadVersion", "<integer>1</integer>".into()),
        ].iter().map(|(key, value)| outer(key, value)).collect();
        Ok(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n\t<key>PayloadContent</key>\n\t<array>\n\t\t<dict>\n{account}\t\t</dict>\n\t</array>\n{about}</dict>\n</plist>\n"
        ))
    }
}
