//! The window's texts. English is the source and the key; the other five languages are the app's catalogs
//! (locales/), which the app hands over ("getTranslations").

use std::collections::HashMap;

use serde_json::Value as Json;

/// The few texts only this window has (the simple window says them in other ways, or not at all), in German,
/// Dutch, French, Spanish and Italian. They are not in the app's catalogs, which the simple window and the
/// TypeScript one share entry for entry.
const OWN: [(&str, [&str; 5]); 3] = [
    ("No Account Yet", ["Noch kein Konto", "Nog geen account", "Pas encore de compte", "Aún no hay ninguna cuenta", "Ancora nessun account"]),
    ("Third-Party Licenses", ["Lizenzen Dritter", "Licenties van derden", "Licences tierces", "Licencias de terceros", "Licenze di terze parti"]),
    ("Copied", ["Kopiert", "Gekopieerd", "Copié", "Copiado", "Copiato"]),
];

#[derive(Default)]
pub struct Texts {
    pub language: String,
    catalog: HashMap<String, String>,
}

impl Texts {
    /// From the app's answer to "getTranslations".
    pub fn from(answer: &Json) -> Texts {
        let mut catalog: HashMap<String, String> = answer["catalog"].as_object().into_iter().flatten().filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_string()))).collect();
        let language = answer["language"].as_str().unwrap_or("en").to_string();
        if let Some(at) = ["de", "nl", "fr", "es", "it"].iter().position(|code| language.starts_with(code)) {
            catalog.extend(OWN.iter().map(|(english, translated)| (english.to_string(), translated[at].to_string())));
        }
        Texts { language, catalog }
    }

    /// A text in the window's language.
    pub fn t(&self, english: &str) -> String {
        self.catalog.get(english).filter(|text| !text.is_empty()).cloned().unwrap_or_else(|| english.to_string())
    }

    /// The same with its blanks filled in: `{name}` by what is given for "name".
    pub fn with(&self, english: &str, blanks: &[(&str, &str)]) -> String {
        blanks.iter().fold(self.t(english), |text, (name, value)| text.replace(&format!("{{{name}}}"), value))
    }

    /// One of two texts by a number ("{count} event synced", "{count} events synced"). The catalogs hold both
    /// forms in one entry, "one|other" (i18n.rs of the simple window: `translate_count`); the first form is for
    /// one, and in French for none as well.
    pub fn counted(&self, one: &str, other: &str, count: f64) -> String {
        self.counted_with(one, other, count, &[])
    }

    pub fn counted_with(&self, one: &str, other: &str, count: f64, blanks: &[(&str, &str)]) -> String {
        let translated = self.catalog.get(&format!("{one}|{other}")).filter(|text| !text.is_empty());
        let forms: Vec<&str> = translated.map_or_else(|| vec![one, other], |both| both.split('|').collect());
        let single = count == 1.0 || (self.language.starts_with("fr") && count == 0.0);
        let form = if single { forms[0] } else { forms[forms.len() - 1] };
        let filled = form.replace("{count}", &format!("{count:.0}"));
        blanks.iter().fold(filled, |text, (name, value)| text.replace(&format!("{{{name}}}"), value))
    }

    /// The texts only this window has (for the check that every text has its translations).
    #[cfg(test)]
    pub fn own() -> Vec<&'static str> {
        OWN.iter().map(|(english, _)| *english).collect()
    }

    /// A text of the page that has markup in it (a link, a strong word): the catalogs have it under its markup.
    /// Here it is plain writing: the markup is taken out.
    pub fn plain(&self, markup: &str) -> String {
        let (mut out, mut inside) = (String::new(), false);
        // (a line break in the markup is a space in the writing)
        for letter in self.t(markup).replace("<br>", " ").chars() {
            match letter {
                '<' => inside = true,
                '>' => inside = false,
                _ if !inside => out.push(letter),
                _ => {}
            }
        }
        out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A counted text takes its form from the catalog's one entry for both, and markup becomes plain writing.
    #[test]
    fn counted_texts_and_markup() {
        let english = Texts::default();
        assert_eq!(english.counted("{count} event synced", "{count} events synced", 1.0), "1 event synced");
        assert_eq!(english.counted("{count} event synced", "{count} events synced", 12.0), "12 events synced");
        let german = Texts::from(&json!({ "language": "de", "catalog": { "{count} event synced|{count} events synced": "{count} Termin synchronisiert|{count} Termine synchronisiert", "once|{count} times": "einmal|{count}-mal", "Leave <strong>Use SSL</strong> off.": "<strong>SSL verwenden</strong> bleibt aus.<br>Immer." } }));
        assert_eq!(german.counted("{count} event synced", "{count} events synced", 1.0), "1 Termin synchronisiert");
        assert_eq!(german.counted("{count} event synced", "{count} events synced", 0.0), "0 Termine synchronisiert");
        assert_eq!(german.counted("once", "{count} times", 3.0), "3-mal");
        assert_eq!(german.counted_with("{count} email moved to {destination}.", "{count} emails moved to {destination}.", 2.0, &[("destination", "Kalender")]), "2 emails moved to Kalender.");
        assert_eq!(german.plain("Leave <strong>Use SSL</strong> off."), "SSL verwenden bleibt aus. Immer.");
        assert_eq!(english.plain("On macOS the profile is under <strong>Privacy &amp; Security</strong>."), "On macOS the profile is under Privacy & Security.");
    }
}
