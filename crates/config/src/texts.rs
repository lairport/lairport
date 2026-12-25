//! The texts of the app itself, and their translations from the app's `lang/*.json`.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::Config;

/// Every text the app shows on its own, which is also its key in `lang/<locale>.json`. `:app` is
/// the app's name. The titles of `[[tabs]]` and `[[menu]]` are keys too.
const TEXTS: [&str; 33] = [
    "Back",
    "Close",
    "Cancel",
    "OK",
    "Menu",
    "Try again",
    "Change server",
    "Update",
    "Not now",
    "Continue on the web page",
    "You're offline",
    ":app will continue when you're connected again.",
    ":app is not answering",
    "It may be updating. This page will continue by itself.",
    "No secure connection",
    "Check the date and time on this device, and the network you're on.",
    "This page can't open",
    "Something is wrong on the server. Try again, or come back later.",
    "Couldn't reach the server. Your changes are still here, so try again.",
    "Something went wrong on the server. Your changes are still here, so try again.",
    "Something went wrong on the server. Try again.",
    "Still sending. Keep this page open.",
    "This is still being sent. Wait a moment.",
    "That file is too large to send.",
    "This page had expired. Try again.",
    "Too many attempts. Wait a moment, then try again.",
    "You're offline. Connect to the internet, then try again.",
    "Saved. It will send when you're back online.",
    "Offline. This is the page as you last saw it.",
    "That page stopped working, so the app opened its first page.",
    "Update Android System WebView to use this app's features.",
    "Update Chrome to use this app's features.",
    "Allow Nearby devices for this app in Settings to reach your computer.",
];

/// The texts of `offline.js`, which runs in every page and so gets no others.
const FORM_TEXTS: [&str; 3] = [
    "Couldn't reach the server. Your changes are still here, so try again.",
    "Something went wrong on the server. Your changes are still here, so try again.",
    "Still sending. Keep this page open.",
];

/// The languages that read from right to left.
const RIGHT_TO_LEFT: [&str; 10] = ["ar", "ckb", "dv", "fa", "he", "ps", "sd", "ug", "ur", "yi"];

/// Picks the phone's language from an object by lowercase language tag, as `lairportText` does in
/// the native shells: the exact language, then the same without its script, then ever shorter ones.
const PICK_LANGUAGE: &str = include_str!("language.js");

/// The texts of one language, by the English text.
type Texts = BTreeMap<String, String>;

impl Config {
    /// The language tags of [`Config::translations`] as phones write them, such as `pt-BR` for
    /// `pt_BR`, by the same in lowercase.
    pub(crate) fn languages(&self) -> BTreeMap<String, String> {
        self.translations.keys().map(|name| name.replace('_', "-")).map(|tag| (tag.to_lowercase(), tag)).collect()
    }

    /// The app's own texts and its titles, by lowercase language tag, in each language that has any
    /// of them. A text that `pt-br` lacks comes from `pt`.
    fn translated_texts(&self) -> BTreeMap<String, Texts> {
        let titles = self.tabs.iter().map(|tab| &tab.title).chain(self.menu.iter().map(|link| &link.title));
        let keys: Vec<&str> = TEXTS.into_iter().chain(titles.map(String::as_str)).collect();
        let mut languages: BTreeMap<String, Texts> = BTreeMap::new();
        for (name, translations) in &self.translations {
            // As in Laravel, an empty translation is a missing one.
            let translated = |key: &&str| translations.get(*key).filter(|text| !text.is_empty());
            let texts = keys.iter().filter_map(|key| Some(((*key).to_owned(), self.app_text(translated(key)?))));
            languages.entry(name.replace('_', "-").to_lowercase()).or_default().extend(texts);
        }
        for tag in self.languages().into_keys() {
            let base = tag.split_once('-').and_then(|(base, _)| languages.get(base)).cloned().unwrap_or_default();
            let texts = languages.entry(tag).or_default();
            base.into_iter().for_each(|(key, text)| _ = texts.entry(key).or_insert(text));
        }
        languages.retain(|_, texts| !texts.is_empty());
        languages
    }

    /// A text of the app with its name, on one line, because Swift and Kotlin can't read every
    /// control character that JSON writes.
    fn app_text(&self, text: &str) -> String {
        text.replace(":app", &self.app.name).replace(char::is_control, " ")
    }

    /// The translations as a literal of nested maps in Swift or Kotlin, whose entries `entry` writes
    /// and whose maps start with `open` and end with `close`.
    pub(crate) fn translations_literal(
        &self,
        quote: impl Fn(&str) -> String,
        entry: &str,
        [open, empty, close]: [&str; 3],
    ) -> String {
        let languages: String = self
            .translated_texts()
            .iter()
            .map(|(tag, texts)| {
                let texts: String = texts
                    .iter()
                    .map(|(key, text)| format!("        {}{entry}{},\n", quote(key), quote(text)))
                    .collect();
                format!("    {}{entry}{open}\n{texts}    {close},\n", quote(tag))
            })
            .collect();
        if languages.is_empty() { empty.to_owned() } else { format!("{open}\n{languages}{close}") }
    }

    /// The translations of the texts in `offline.js`, as an object by the English text.
    pub(crate) fn form_translations(&self) -> String {
        let languages: BTreeMap<String, Texts> = self
            .translated_texts()
            .into_iter()
            .map(|(tag, mut texts)| {
                texts.retain(|key, _| FORM_TEXTS.contains(&key.as_str()));
                (tag, texts)
            })
            .filter(|(_, texts)| !texts.is_empty())
            .collect();
        if languages.is_empty() {
            return "{}".to_owned();
        }
        // The script stands in a raw string of `src/plugins.rs`, which `"#` would end.
        format!("{}({}) ?? {{}}", PICK_LANGUAGE.trim_end(), json!(languages).to_string().replace('#', "\\u0023"))
    }

    /// The offline page's texts as a script reads them, in the phone's language when the app has it:
    /// a title and a message for each `reason` the page opens with, its button, and the `lang` and
    /// `dir` of them all. `write` writes the JSON.
    pub(crate) fn offline_strings(&self, write: impl Fn(&Value) -> String) -> String {
        let write = |strings: &Value| in_a_script(&write(strings));
        let english = write(&self.offline_texts("en", &Texts::new()));
        let tags = self.languages();
        let translated: BTreeMap<String, Value> = self
            .translated_texts()
            .into_iter()
            .filter_map(|(tag, texts)| {
                let strings = self.offline_texts(&tags[&tag], &texts);
                // A language with only other texts leaves the page in English, which it then says.
                let own = strings != self.offline_texts(&tags[&tag], &Texts::new());
                own.then_some((tag, strings))
            })
            .collect();
        if translated.is_empty() {
            english
        } else {
            format!("{}({}) ?? {english}", PICK_LANGUAGE.trim_end(), write(&json!(translated)))
        }
    }

    fn offline_texts(&self, tag: &str, texts: &Texts) -> Value {
        let text = |key: &str| texts.get(key).cloned().unwrap_or_else(|| self.app_text(key));
        let language = tag.split('-').next().unwrap_or_default().to_lowercase();
        json!({
            "offline": {
                "title": text("You're offline"),
                "message": text(":app will continue when you're connected again."),
            },
            "busy": {
                "title": text(":app is not answering"),
                "message": text("It may be updating. This page will continue by itself."),
            },
            "secure": {
                "title": text("No secure connection"),
                "message": text("Check the date and time on this device, and the network you're on."),
            },
            "failed": {
                "title": text("This page can't open"),
                "message": text("Something is wrong on the server. Try again, or come back later."),
            },
            "try_again": text("Try again"),
            "lang": tag,
            "dir": if RIGHT_TO_LEFT.contains(&language.as_str()) { "rtl" } else { "ltr" },
        })
    }
}

/// JSON as it can stand in a page's `<script>`, where `</script>` in a text would end it.
fn in_a_script(json: &str) -> String {
    json.replace('<', "\\u003c")
}
