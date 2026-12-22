//! The window's texts. English is the source and the key; the other five languages are the app's catalogs
//! (locales/), which the app hands over ("getTranslations").

use std::collections::HashMap;

use serde_json::Value as Json;

#[derive(Default)]
pub struct Texts {
    pub language: String,
    catalog: HashMap<String, String>,
}

impl Texts {
    /// From the app's answer to "getTranslations".
    pub fn from(answer: &Json) -> Texts {
        let catalog = answer["catalog"].as_object().into_iter().flatten().filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_string()))).collect();
        Texts { language: answer["language"].as_str().unwrap_or("en").to_string(), catalog }
    }

    /// A text in the window's language.
    pub fn t(&self, english: &str) -> String {
        self.catalog.get(english).filter(|text| !text.is_empty()).cloned().unwrap_or_else(|| english.to_string())
    }

    /// The same with its blanks filled in: `{name}` by what is given for "name".
    pub fn with(&self, english: &str, blanks: &[(&str, &str)]) -> String {
        blanks.iter().fold(self.t(english), |text, (name, value)| text.replace(&format!("{{{name}}}"), value))
    }

    /// One of two texts by a number ("{count} event synced", "{count} events synced").
    pub fn counted(&self, one: &str, other: &str, count: f64) -> String {
        self.with(if count == 1.0 { one } else { other }, &[("count", &format!("{count:.0}"))])
    }
}
