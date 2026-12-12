//! The method's section of the panel's system configuration, which the plugin adds to the core's
//! `config('core')`: indexed, shown in the form and the search, saved and read per channel and
//! locale like every other section, and the source of the order's transfer instructions.

use laravel::Application;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use rusty_register::models::core::CoreConfig;
use rusty_register::models::user::Admin;
use rusty_register::payment;
use rusty_register::payment::gateways;
use rusty_register::support::core::{self, config};
use rusty_register::support::routes;
use rusty_register::support::translator::trans;
use rusty_register_money_transfer::CODE;
use rusty_register_money_transfer::settings::{SECTION, SECTION_KEY};
use serde_json::{Value, json};

use crate::support::{Shopper, admin_session, enabled, installed, page_props, product, url};

const MAILING_ADDRESS: &str = "Saved Shop Ltd, IBAN PL61 1090 1014 0000 0712 1981 2874";

fn configuration(slug: &str, slug2: &str) -> String {
    routes::url("admin.configuration.index", vec![slug.into(), slug2.into()]).expect("the route exists")
}

fn store(slug: &str, slug2: &str) -> String {
    routes::url("admin.configuration.store", vec![slug.into(), slug2.into()]).expect("the route exists")
}

/// The sections of `config('core')` with the method's key.
fn declared() -> Vec<Value> {
    match config::get("core") {
        Some(Value::Array(items)) => items
            .iter()
            .filter(|item| item["key"] == SECTION_KEY)
            .cloned()
            .collect(),
        _ => Vec::new(),
    }
}

fn section_field(name: &str) -> &'static Value {
    SECTION["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|field| field["name"] == name)
        .unwrap()
}

/// The panel's form for the method, as an admin saves it for the default channel in English.
fn form() -> Value {
    json!({
        "channel": "default",
        "locale": "en",
        "sales": {
            "payment_methods": {
                CODE: {
                    "active": "1",
                    "title": "Wire transfer",
                    "description": "Pay by wire transfer",
                    "generate_invoice": "0",
                    "invoice_status": "pending",
                    "order_status": "pending_payment",
                    "mailing_address": MAILING_ADDRESS,
                    "sort": "3",
                },
            },
        },
    })
}

async fn save(app: &Application, admin: &Admin, form: Value) -> TestResponse {
    app.post(store("sales", "payment_methods"))
        .with_session(admin_session(admin))
        .json(form)
        .await
}

#[laravel::test(app = installed)]
async fn the_section_is_declared_once_and_indexed(_app: Application) -> laravel::Result<()> {
    let sections = declared();
    assert_eq!(sections.len(), 1, "exactly one section for the method");
    assert_eq!(sections[0]["fields"], SECTION["fields"], "Bagisto's fields, unchanged");

    for field in SECTION["fields"].as_array().unwrap() {
        let name = field["name"].as_str().unwrap();
        let indexed = config::field(&format!("{SECTION_KEY}.{name}")).unwrap_or_else(|| panic!("{name} is indexed"));
        assert_eq!(indexed["validation"], field["validation"], "{name}");
        assert_eq!(indexed["channel_based"], field["channel_based"], "{name}");
        assert_eq!(indexed["locale_based"], field["locale_based"], "{name}");
    }

    let title = config::field(&format!("{SECTION_KEY}.title")).unwrap();
    assert_eq!(title["locale_based"], true);
    assert_eq!(title["channel_based"], true);
    let mailing_address = config::field(&format!("{SECTION_KEY}.mailing_address")).unwrap();
    assert_eq!(mailing_address["channel_based"], true);
    assert_eq!(mailing_address["locale_based"], false);

    Ok(())
}

#[laravel::test(app = installed)]
async fn the_plugin_declares_the_section_the_core_no_longer_has(_app: Application) -> laravel::Result<()> {
    let path = laravel::config().app.resource_path("data/config/core.json");
    let shipped: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    assert!(
        !shipped
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["key"] == SECTION_KEY),
        "{} still declares the section",
        path.display()
    );

    let sections = declared();
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0]["key"], SECTION_KEY);
    assert_eq!(sections[0]["fields"], SECTION["fields"]);

    // Added after the core's own sections: the others keep their places.
    let items = config::get("core").unwrap().as_array().unwrap();
    assert_eq!(items.len(), shipped.as_array().unwrap().len() + 1);
    assert_eq!(items.last().unwrap()["key"], SECTION_KEY);
    for (item, own) in items.iter().zip(shipped.as_array().unwrap()) {
        assert_eq!(item, own, "the core's sections are left as they are");
    }

    Ok(())
}

#[laravel::test(app = installed)]
async fn the_form_and_the_search_show_the_section(app: Application) -> laravel::Result<()> {
    let admin = Admin::factory().create().await?;

    let response = app
        .get(configuration("sales", "payment_methods"))
        .with_session(admin_session(&admin))
        .await;
    response.assert_ok();

    let props = page_props(&response);
    let children = props["systemConfig"]["active"]["children"]
        .as_array()
        .expect("the group's sections");
    let section = children
        .iter()
        .find(|child| child["key"] == SECTION_KEY)
        .expect("the method's section in the form");
    assert_eq!(section["name"], "Money Transfer");
    assert_eq!(section["sort"], 9);

    let fields: Vec<&str> = section["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["name_field"].as_str().unwrap())
        .collect();
    assert_eq!(fields.len(), 9);
    for name in [
        "active",
        "title",
        "description",
        "image",
        "generate_invoice",
        "invoice_status",
        "order_status",
        "mailing_address",
        "sort",
    ] {
        let name = format!("sales[payment_methods][{CODE}][{name}]");
        assert!(
            fields.iter().any(|field| field.starts_with(&name)),
            "{name} in {fields:?}"
        );
    }
    let mailing_address = section["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|field| field["name"] == "mailing_address")
        .unwrap();
    assert_eq!(
        mailing_address["title"],
        "admin::app.configuration.index.sales.payment-methods.mailing-address"
    );
    assert_eq!(mailing_address["type"], "textarea");

    let found = app
        .get(format!("{}?query=send%20check", url("admin.configuration.search")))
        .with_session(admin_session(&admin))
        .await;
    found.assert_ok();
    let found: Value = serde_json::from_str(&found.text())?;
    assert!(
        found["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|result| result["title"] == "Sales > Payment Methods > Money Transfer > Send Check to"),
        "{found}"
    );

    Ok(())
}

#[laravel::test(app = installed)]
async fn the_panel_saves_and_reads_the_settings_per_channel_and_locale(app: Application) -> laravel::Result<()> {
    let admin = Admin::factory().create().await?;

    save(&app, &admin, form())
        .await
        .assert_redirect()
        .assert_session_has("success", trans("admin::app.configuration.index.save-message", &[]));

    let submitted = form()["sales"]["payment_methods"][CODE].clone();
    for (name, value) in submitted.as_object().unwrap() {
        let code = format!("{SECTION_KEY}.{name}");
        let rows = CoreConfig::query()
            .filter(CoreConfig::code.eq(code.as_str()))
            .get()
            .await?;
        assert_eq!(rows.len(), 1, "{code}");
        let row = &rows[0];
        assert_eq!(row.value, value.as_str().unwrap(), "{code}");

        let field = section_field(name);
        let expected_channel = (field["channel_based"] == true).then_some("default");
        let expected_locale = (field["locale_based"] == true).then_some("en");
        assert_eq!(row.channel_code.as_deref(), expected_channel, "{code}'s channel");
        assert_eq!(row.locale_code.as_deref(), expected_locale, "{code}'s locale");
    }

    let current = core::refresh().await?;
    for (name, value) in submitted.as_object().unwrap() {
        let code = format!("{SECTION_KEY}.{name}");
        assert_eq!(
            current.config_data_in(&code, Some("default"), Some("en")),
            *value,
            "{code}"
        );
        assert_eq!(
            current.config_data(&code),
            *value,
            "{code} in the current channel and locale"
        );
    }

    // A locale without its own title falls back to the plugin's default, not to the English row.
    assert_eq!(
        current.config_data_in(&format!("{SECTION_KEY}.title"), Some("default"), Some("xx")),
        "Money Transfer"
    );

    // The form shows what was saved.
    let response = app
        .get(format!(
            "{}?channel=default&locale=en",
            configuration("sales", "payment_methods")
        ))
        .with_session(admin_session(&admin))
        .await;
    response.assert_ok();
    let values = page_props(&response)["systemConfig"]["values"].clone();
    assert_eq!(values[format!("{SECTION_KEY}.mailing_address")], MAILING_ADDRESS);
    assert_eq!(values[format!("{SECTION_KEY}.title")], "Wire transfer");

    // The section's own validation still applies: the sort is a positive integer.
    let mut invalid = form();
    invalid["sales"]["payment_methods"][CODE]["sort"] = json!("0");
    save(&app, &admin, invalid)
        .await
        .assert_invalid(&[&format!("{SECTION_KEY}.sort")]);
    assert_eq!(
        core::refresh().await?.config_data(&format!("{SECTION_KEY}.title")),
        "Wire transfer",
        "an invalid form saves nothing"
    );

    Ok(())
}

#[laravel::test(app = enabled)]
async fn saved_instructions_reach_checkout_and_the_order(app: Application) -> laravel::Result<()> {
    let admin = Admin::factory().create().await?;
    save(&app, &admin, form()).await.assert_redirect();
    core::refresh().await?;

    let product = product(&app, "simple", "12.00").await?;
    let shopper = Shopper::new(&app);
    let listed = shopper.checkout_with(&product, CODE).await?;
    assert!(listed.iter().any(|code| code == CODE), "{listed:?}");
    assert_eq!(
        gateways::find(CODE).unwrap().listing().await?.title,
        "Wire transfer",
        "the panel's title wins"
    );
    shopper.place_order().await;

    let details = payment::additional_details(CODE).await?;
    assert_eq!(details["title"], "Send Check to");
    assert_eq!(details["value"], MAILING_ADDRESS);

    Ok(())
}
