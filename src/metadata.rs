//! The method's entry in the core's `config('payment_methods')`, set from the plugin's boot.
//!
//! The core reads it to treat the registered gateway as an offline method (checkout confirms its
//! orders at once, the panel may place orders with it), to find the field and title of its
//! instructions, and as the defaults `core()->getConfigData('sales.payment_methods.moneytransfer.*')`
//! falls back to when the shop stores no value for the channel. The entry has no `class`: the
//! method is no longer one of the core's own.

use rusty_register::support::core::config;
use serde_json::{Map, Value, json};

use crate::CODE;
use crate::config::MoneyTransferConfig;

/// The field of `sales.payment_methods.moneytransfer` holding the transfer instructions, as Bagisto
/// names it.
pub const INSTRUCTIONS_FIELD: &str = "mailing_address";

/// The core's translation of the instructions' title.
pub const INSTRUCTIONS_TITLE: &str = "admin::app.configuration.index.sales.payment-methods.mailing-address";

/// The entry for the settings: what the application's `config('payment_methods.moneytransfer')`
/// already holds, without its `class`, under the plugin's own keys.
pub fn entry(existing: Option<&Value>, settings: &MoneyTransferConfig) -> Value {
    let mut entry = match existing {
        Some(Value::Object(existing)) => existing.clone(),
        _ => Map::new(),
    };

    entry.remove("class");
    // A default the application declared earlier must not outlive the plugin's own settings.
    entry.remove(INSTRUCTIONS_FIELD);

    let own = json!({
        "code": CODE,
        "title": settings.title,
        "description": settings.description,
        "active": settings.enabled,
        "generate_invoice": false,
        "sort": settings.sort,
        "offline": true,
        "instructions_field": INSTRUCTIONS_FIELD,
        "instructions_title": INSTRUCTIONS_TITLE,
    });

    if let Value::Object(own) = own {
        entry.extend(own);
    }

    if let Some(instructions) = settings.default_instructions() {
        entry.insert(INSTRUCTIONS_FIELD.to_owned(), Value::String(instructions.to_owned()));
    }

    Value::Object(entry)
}

/// Sets the entry in the current application. The instructions' title stays the core's key while
/// the core translates it, as [`crate::settings`] does for the panel's labels.
pub fn register(settings: &MoneyTransferConfig) {
    let key = format!("payment_methods.{CODE}");
    let mut entry = entry(config::get(&key), settings);

    entry["instructions_title"] = Value::String(crate::settings::label(
        INSTRUCTIONS_TITLE,
        &crate::settings::core_translates,
        &crate::settings::label_locale(),
    ));

    config::set(&key, entry);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> MoneyTransferConfig {
        MoneyTransferConfig {
            enabled: true,
            title: "Bank transfer".into(),
            description: "Pay by bank transfer".into(),
            mailing_address: Some("  Account 00 1111 2222  ".into()),
            sort: 3,
        }
    }

    #[test]
    fn merges_over_the_core_entry_without_its_class() {
        let core = json!({
            "class": "Webkul\\Payment\\Payment\\MoneyTransfer",
            "code": "moneytransfer",
            "title": "Money Transfer",
            "active": true,
            "sort": 8,
            "legacy": "kept",
        });

        let entry = entry(Some(&core), &settings());

        assert!(entry.get("class").is_none());
        assert_eq!(entry["legacy"], "kept");
        assert_eq!(entry["title"], "Bank transfer");
        assert_eq!(entry["description"], "Pay by bank transfer");
        assert_eq!(entry["active"], true);
        assert_eq!(entry["sort"], 3);
        assert_eq!(entry["offline"], true);
        assert_eq!(entry["generate_invoice"], false);
        assert_eq!(entry["instructions_field"], "mailing_address");
        assert_eq!(entry["instructions_title"], INSTRUCTIONS_TITLE);
        assert_eq!(entry["mailing_address"], "Account 00 1111 2222");
    }

    #[test]
    fn without_instructions_the_entry_has_no_default_text() {
        let mut settings = settings();
        settings.mailing_address = Some("   ".into());
        settings.enabled = false;

        let entry = entry(Some(&json!({ "mailing_address": "stale" })), &settings);

        assert!(entry.get("mailing_address").is_none());
        assert_eq!(entry["active"], false);
    }
}
