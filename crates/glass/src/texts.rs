//! Herbert's lines in the window's language. English is the source and the key; the other five languages are the
//! app's catalogs (locales/), which the app hands over ("getTranslations").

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
        let catalog: HashMap<String, String> = answer["catalog"].as_object().into_iter().flatten().filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_string()))).collect();
        Texts { language: answer["language"].as_str().unwrap_or("en").to_string(), catalog }
    }

    /// A text in the window's language.
    pub fn t(&self, english: &str) -> String {
        self.catalog.get(english).filter(|text| !text.is_empty()).cloned().unwrap_or_else(|| english.to_string())
    }
}
