//! The languages of the invitation emails (0.31): Proton's own texts and translations, and dates the way Proton's web app
//! writes them: the language's words in the region's order, with the account's 12 or 24 hours (0.49.6).
//!
//! Upstream: client/src/invitation-language.ts; date-fns 2 (`format` with `cccc PPP` and `cccc PPPp`). The data comes from
//! `node compare/languages.mjs`.

use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};

use crate::time::{DAY, DateTime};

/// A language the emails can be written in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Language {
    /// Proton's code: `de_DE`.
    pub code: String,
    /// Its own name for itself.
    pub name: String,
    #[serde(skip_serializing)]
    dates: Option<String>,
    /// How many of the texts Proton has translated; the others stay English.
    pub translated: u32,
    pub of: u32,
}

type Texts = IndexMap<String, IndexMap<String, String>>;

#[derive(Deserialize)]
struct EmailTexts {
    languages: Vec<Language>,
    translations: IndexMap<String, Texts>,
}

#[derive(Deserialize)]
struct DateWords {
    /// Region → how a long date, a date with a time, and a time are written.
    patterns: IndexMap<String, [String; 3]>,
    /// Language → date part → its words.
    words: IndexMap<String, IndexMap<String, Vec<String>>>,
}

static TEXTS: LazyLock<EmailTexts> = LazyLock::new(|| serde_json::from_str(include_str!("../data/email-texts.json")).expect("email-texts.json"));
static DATES: LazyLock<DateWords> = LazyLock::new(|| serde_json::from_str(include_str!("../data/date-words.json")).expect("date-words.json"));

pub const ENGLISH: &str = "en_US";
const ENGLISH_DATES: &str = "en-US";

/// All languages, English first.
pub fn languages() -> &'static [Language] {
    &TEXTS.languages
}

/// The language for a code: that one, or the first of the same language (`de` → `de_DE`, `es_MX` → `es_ES`).
pub fn find(code: &str) -> Option<&'static Language> {
    let normalized = code.replacen('-', "_", 1);
    let language = |code: &str| code.split('_').next().unwrap_or("").to_lowercase();
    let wanted = language(&normalized);
    TEXTS.languages.iter().find(|known| known.code == normalized).or_else(|| TEXTS.languages.iter().find(|known| !wanted.is_empty() && language(&known.code) == wanted))
}

/// Whose way of writing dates a region (`en-NL`) uses: its own, its language's, or British English for English elsewhere.
fn dates_of_region(region: &str) -> Option<&'static str> {
    let region = region.replacen('_', "-", 1);
    let mut pieces = region.split('-');
    let language = pieces.next().unwrap_or("").to_lowercase();
    let area = pieces.next().unwrap_or("").to_uppercase();
    let known = |name: &str| DATES.patterns.get_key_value(name).map(|(name, _)| name.as_str());
    if language.is_empty() {
        return None;
    }
    if !area.is_empty() && let Some(name) = known(&format!("{language}-{area}")) {
        return Some(name);
    }
    if let Some(name) = known(&language) {
        return Some(name);
    }
    if language == "en" {
        return Some(if area == "US" || area.is_empty() { "en-US" } else { "en-GB" });
    }
    let prefix = format!("{language}-");
    DATES.patterns.keys().find(|name| name.starts_with(&prefix)).map(String::as_str)
}

/// What an email is written in.
#[derive(Debug, Clone)]
pub struct Style {
    pub code: String,
    words: &'static str,
    patterns: [String; 3],
}

impl Default for Style {
    fn default() -> Self {
        Style::new(None, None, None)
    }
}

impl Style {
    /// `language`: Proton's code (English when unknown). `region`: whose dates (`en-NL`). `hours`: 12 or 24, else the
    /// region's own.
    pub fn new(language: Option<&str>, region: Option<&str>, hours: Option<u8>) -> Self {
        let language = language.and_then(find);
        let code = language.map_or(ENGLISH, |language| &language.code).to_string();
        // (a language date-fns does not know has English dates, whatever the region)
        let words = language.map_or(Some(ENGLISH_DATES), |language| language.dates.as_deref());
        let region = region.filter(|_| words.is_some()).and_then(dates_of_region);
        let words = words.unwrap_or(ENGLISH_DATES);
        let mut patterns = DATES.patterns.get(region.unwrap_or(words)).or_else(|| DATES.patterns.get(ENGLISH_DATES)).cloned().unwrap_or_default();
        if let Some(hours) = hours.filter(|_| language.is_none_or(|language| language.dates.is_some())) {
            patterns[2] = if hours == 12 { "h:mm a" } else { "HH:mm" }.into();
        }
        Style { code, words, patterns }
    }

    /// One of Proton's texts; `${ name }` in it is replaced by its value.
    pub fn say(&self, context: &str, text: &str, values: &[(&str, &str)]) -> String {
        static PLACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\$\{ (\w+) \}").expect("pattern"));
        let text = TEXTS.translations.get(&self.code).and_then(|texts| texts.get(context)?.get(text)).map_or(text, String::as_str);
        PLACE.replace_all(text, |found: &Captures| values.iter().find(|(name, _)| *name == &found[1]).map_or("", |(_, value)| value).to_string()).into_owned()
    }

    /// `Monday March 16th, 2026`
    pub fn date(&self, at: DateTime) -> String {
        format!("{} {}", self.write("cccc", at), self.write(&self.patterns[0], at))
    }

    /// `Monday March 16th, 2026 at 12:30 PM`
    pub fn date_time(&self, at: DateTime) -> String {
        let pattern = self.patterns[1].replacen("{{date}}", &self.patterns[0], 1).replacen("{{time}}", &self.patterns[2], 1);
        format!("{} {}", self.write("cccc", at), self.write(&pattern, at))
    }

    fn write(&self, pattern: &str, at: DateTime) -> String {
        let date = at.date;
        let words = |token: &str, index: i64| DATES.words.get(self.words).and_then(|words| words.get(token)?.get(index as usize)).map_or("", String::as_str).to_string();
        let mut out = String::new();
        let mut rest = pattern;
        while let Some(c) = rest.chars().next() {
            if c == '\'' {
                // quoted: as it is ('' is one quote)
                if let Some(after) = rest.strip_prefix("''") {
                    out.push('\'');
                    rest = after;
                    continue;
                }
                let end = rest[1..].find('\'').map_or(rest.len(), |at| at + 1);
                out.push_str(&rest[1..end]);
                rest = rest.get(end + 1..).unwrap_or("");
                continue;
            }
            if !c.is_ascii_alphabetic() {
                out.push(c);
                rest = &rest[c.len_utf8()..];
                continue;
            }
            let length = if rest[1..].starts_with('o') { 2 } else { rest.bytes().take_while(|&byte| byte == c as u8).count() };
            let (token, after) = rest.split_at(length);
            rest = after;
            let weekday = (at.to_unix_ms().div_euclid(DAY) + 4).rem_euclid(7);
            let twelve = if at.hours % 12 == 0 { 12 } else { at.hours % 12 };
            out.push_str(&match token {
                "y" => date.year.to_string(),
                "yyyy" => format!("{:04}", date.year),
                "M" => date.month.to_string(),
                "MM" => format!("{:02}", date.month),
                "d" => date.day.to_string(),
                "dd" => format!("{:02}", date.day),
                "H" => at.hours.to_string(),
                "HH" => format!("{:02}", at.hours),
                "h" => twelve.to_string(),
                "hh" => format!("{twelve:02}"),
                "mm" => format!("{:02}", at.minutes),
                _ => words(token, match c { 'c' | 'e' => weekday, 'M' | 'L' => date.month - 1, 'd' => date.day - 1, _ => at.hours }),
            });
        }
        out
    }
}
