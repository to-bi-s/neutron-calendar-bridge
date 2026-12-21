//! What can go wrong, told apart where the caller does something different about it.

use crate::crypto::CryptoError;

/// Proton wants to see a person (a CAPTCHA) before it goes on with a sign-in.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HumanVerification {
    pub token: String,
    pub methods: Vec<String>,
    pub token_type: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub web_url: Option<String>,
    pub expires_at: Option<i64>,
}

#[derive(Debug, Clone)]
pub enum Error {
    /// Proton asked to slow down for longer than is worth waiting; requests may go out again at `retry_at` (unix ms).
    RateLimited { message: String, retry_at: i64 },
    /// Proton ended the session: sign in again with the password.
    SessionExpired(String),
    /// Proton no longer accepts the app version presented (5003): the app needs an update.
    AppVersion(String),
    HumanVerification(Box<HumanVerification>),
    /// The account needs a second factor and none could be given.
    TwoFactorRequired { totp: bool, security_key: bool, message: String },
    /// Two-password mode: the mailbox password is needed to unlock the keys and none could be given.
    MailboxPasswordRequired(String),
    /// No answer at all; the request may have been carried out.
    Network(String),
    /// The request never reached Proton (no connection, the name not found).
    Unreachable(String),
    /// Proton answered with a refusal.
    Api { status: u16, code: Option<i64>, message: String },
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// The names the TypeScript library's errors have (the bridge and the live tests go by them).
    pub fn name(&self) -> &'static str {
        match self {
            Error::RateLimited { .. } => "RateLimitedError",
            Error::SessionExpired(_) => "SessionExpiredError",
            Error::AppVersion(_) => "AppVersionError",
            Error::HumanVerification(_) => "HumanVerificationRequiredError",
            Error::TwoFactorRequired { .. } => "TwoFactorRequiredError",
            Error::MailboxPasswordRequired(_) => "MailboxPasswordRequiredError",
            Error::Network(_) | Error::Unreachable(_) => "NetworkError",
            Error::Api { .. } | Error::Other(_) => "Error",
        }
    }

    pub fn is_no_answer(&self) -> bool {
        matches!(self, Error::Network(_) | Error::Unreachable(_))
    }

    /// Temporary trouble at Proton's end: no reason to give up a saved session.
    pub fn is_server_trouble(&self) -> bool {
        matches!(self, Error::Api { status: 500.., .. })
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Error::RateLimited { message, .. } | Error::TwoFactorRequired { message, .. } | Error::Api { message, .. } => message,
            Error::SessionExpired(message) | Error::AppVersion(message) | Error::MailboxPasswordRequired(message) | Error::Network(message) | Error::Unreachable(message) | Error::Other(message) => message,
            Error::HumanVerification(challenge) => challenge.title.as_deref().unwrap_or("Human verification required"),
        })
    }
}
impl std::error::Error for Error {}

impl From<CryptoError> for Error {
    fn from(error: CryptoError) -> Self {
        Error::Other(error.0)
    }
}
