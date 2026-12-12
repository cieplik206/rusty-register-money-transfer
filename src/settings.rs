//! The method's section of the panel's system configuration, **Configuration → Sales → Payment
//! Methods → Money Transfer** (`sales.payment_methods.moneytransfer`), which the core no longer
//! declares in its `config('core')`.
//!
//! `resources/config/core.json` holds Bagisto's definition of the section unchanged: its fields,
//! validation, dependencies and channel and locale scopes, with the core's translation keys as its
//! labels. The plugin adds it to the application's `config('core')` at boot, after the sections the
//! list already has; a list that already declares the section is left as it is.
//!
//! The labels stay the core's translation keys. Should the core's dictionary lack one of them, the
//! label becomes the plugin's own copy of that line (`resources/lang/core/{locale}.json`, every
//! locale the core ships), in the application's locale, so the form never shows a bare key.

use std::collections::HashMap;
use std::sync::LazyLock;

use rusty_register::support::core::config;
use rusty_register::support::translator;
use serde_json::Value;

/// The section's key in `config('core')`.
pub const SECTION_KEY: &str = "sales.payment_methods.moneytransfer";

/// Bagisto's definition of the section.
pub static SECTION: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../resources/config/core.json")).expect("the section's definition parses")
});

macro_rules! core_lines {
    ($($locale:literal),* $(,)?) => {
        [$(($locale, include_str!(concat!("../resources/lang/core/", $locale, ".json")))),*]
    };
}

/// The core's lines for the section's labels, by locale, as the core shipped them.
pub static CORE_LINES: LazyLock<HashMap<&'static str, HashMap<String, String>>> = LazyLock::new(|| {
    core_lines!(
        "ar", "bn", "ca", "de", "en", "es", "fa", "fr", "he", "hi_IN", "id", "it", "ja", "nl", "pl", "pt_BR", "ro",
        "ru", "sin", "sw", "tr", "uk", "zh_CN",
    )
    .into_iter()
    .map(|(locale, json)| {
        (
            locale,
            serde_json::from_str(json).expect("the section's translations parse"),
        )
    })
    .collect()
});

/// Every translation key the section's labels name.
pub fn label_keys(section: &Value) -> Vec<String> {
    let mut keys = Vec::new();
    collect_labels(section, &mut keys);
    keys.sort();
    keys.dedup();
    keys
}

fn collect_labels(value: &Value, keys: &mut Vec<String>) {
    match value {
        Value::Object(entries) => {
            for (name, value) in entries {
                match value {
                    Value::String(text) if is_label(name) && text.contains("::") => keys.push(text.clone()),
                    _ => collect_labels(value, keys),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect_labels(item, keys)),
        _ => {}
    }
}

fn is_label(name: &str) -> bool {
    matches!(name, "name" | "title" | "info")
}

/// The plugin's copy of the core's line for `key`, in `locale`, else in English.
pub fn core_line(key: &str, locale: &str) -> Option<&'static str> {
    [locale, "en"]
        .into_iter()
        .find_map(|locale| CORE_LINES.get(locale).and_then(|lines| lines.get(key)))
        .map(String::as_str)
}

/// The label for `key`: the key itself while the core translates it, else the plugin's line.
pub fn label(key: &str, core_translates: &impl Fn(&str) -> bool, locale: &str) -> String {
    if core_translates(key) {
        return key.to_owned();
    }

    core_line(key, locale).map_or_else(|| key.to_owned(), str::to_owned)
}

/// The section with every label the core doesn't translate replaced by the plugin's line.
pub fn labelled(section: &Value, core_translates: &impl Fn(&str) -> bool, locale: &str) -> Value {
    match section {
        Value::Object(entries) => Value::Object(
            entries
                .iter()
                .map(|(name, value)| {
                    let value = match value {
                        Value::String(text) if is_label(name) && text.contains("::") => {
                            Value::String(label(text, core_translates, locale))
                        }
                        other => labelled(other, core_translates, locale),
                    };
                    (name.clone(), value)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| labelled(item, core_translates, locale))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// `config('core')` with the section added after the others, or `None` when the list already
/// declares it (and nothing is to change).
pub fn with_section(existing: Option<&Value>, section: &Value) -> Option<Value> {
    let mut items = match existing {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };

    if items.iter().any(|item| item["key"] == SECTION_KEY) {
        return None;
    }

    items.push(section.clone());

    Some(Value::Array(items))
}

/// Whether the core's dictionary has `key`, in the application's fallback locale.
pub fn core_translates(key: &str) -> bool {
    translator::has_in(key, &translator::fallback_locale())
}

/// The application's locale, for a label the core no longer translates.
pub fn label_locale() -> String {
    translator::default_locale()
}

/// Adds the section to the current application's `config('core')`, once.
pub fn register() {
    let section = labelled(&SECTION, &core_translates, &label_locale());

    if let Some(items) = with_section(config::get("core"), &section) {
        config::set("core", items);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_section_is_bagistos_definition() {
        assert_eq!(SECTION["key"], SECTION_KEY);
        assert_eq!(SECTION["sort"], 9);

        let fields: Vec<&str> = SECTION["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|field| field["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            fields,
            [
                "active",
                "title",
                "description",
                "image",
                "generate_invoice",
                "invoice_status",
                "order_status",
                "mailing_address",
                "sort",
            ]
        );

        let field = |name: &str| {
            SECTION["fields"]
                .as_array()
                .unwrap()
                .iter()
                .find(|field| field["name"] == name)
                .unwrap()
                .clone()
        };
        assert_eq!(field("title")["validation"], "required_if:active,1");
        assert_eq!(field("title")["locale_based"], true);
        assert_eq!(field("description")["locale_based"], true);
        assert_eq!(field("mailing_address")["channel_based"], true);
        assert_eq!(field("mailing_address")["locale_based"], false);
        assert_eq!(field("mailing_address")["type"], "textarea");
        assert_eq!(field("sort")["validation"], "required_if:active,1|integer|min:1");
        assert_eq!(field("image")["validation"], "mimes:bmp,jpeg,jpg,png,webp");
        assert_eq!(field("order_status")["options"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn every_locale_has_every_label() {
        let keys = label_keys(&SECTION);
        assert_eq!(keys.len(), 17);
        assert_eq!(CORE_LINES.len(), 23);

        for (locale, lines) in CORE_LINES.iter() {
            for key in &keys {
                assert!(lines.contains_key(key), "{locale} lacks {key}");
            }
        }
    }

    #[test]
    fn adds_the_section_after_the_others_once() {
        let others = json!([{ "key": "sales.payment_methods.cashondelivery" }, { "key": "sales.checkout" }]);

        let added = with_section(Some(&others), &SECTION).expect("the section is missing");
        let items = added.as_array().unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0], others[0]);
        assert_eq!(items[1], others[1]);
        assert_eq!(items[2], *SECTION);

        assert_eq!(with_section(Some(&added), &SECTION), None, "never twice");

        let declared = json!([{ "key": SECTION_KEY, "sort": 1 }]);
        assert_eq!(with_section(Some(&declared), &SECTION), None, "the list's own is kept");

        assert_eq!(with_section(None, &SECTION), Some(json!([*SECTION])));
    }

    #[test]
    fn keeps_the_cores_keys_and_fills_in_the_ones_it_lacks() {
        let everything = |_: &str| true;
        assert_eq!(labelled(&SECTION, &everything, "pl"), *SECTION);

        let without_own = |key: &str| !key.contains("money-transfer") && !key.contains("mailing-address");
        let section = labelled(&SECTION, &without_own, "pl");
        let polish = |key: &str| {
            CORE_LINES["pl"][&format!("admin::app.configuration.index.sales.payment-methods.{key}")].clone()
        };
        assert_eq!(section["name"], polish("money-transfer"));
        assert_eq!(section["info"], polish("money-transfer-info"));
        assert_eq!(section["fields"][7]["title"], polish("mailing-address"));
        assert_eq!(
            section["fields"][0]["title"], "admin::app.configuration.index.sales.payment-methods.status",
            "a key the core translates stays a key"
        );

        let unknown_locale = labelled(&SECTION, &without_own, "xx");
        assert_eq!(unknown_locale["name"], "Money Transfer");
    }
}
