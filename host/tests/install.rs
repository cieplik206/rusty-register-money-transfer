//! The installed plugin in the host: off by default, its settings section in the panel's system
//! configuration, then a simple product bought by money transfer through the storefront's
//! checkout, on the host's migrated PostgreSQL database and the core's published resources.

#[path = "../../tests/money_transfer/support.rs"]
#[allow(dead_code)]
mod support;

use laravel::testing::prelude::*;
use rusty_register::models::sales::Order;
use rusty_register::models::user::Admin;
use rusty_register::support::core::config;
use rusty_register::support::routes;
use rusty_register_money_transfer::CODE;
use rusty_register_money_transfer::settings::SECTION_KEY;
use serde_json::Value;

use support::{INSTRUCTIONS, Shopper, admin_session, method_of, orders, page_props, product, transactions_of};

fn host(envs: &[(&str, &str)]) -> Application {
    let database = std::env::var("TEST_DATABASE_URL").ok();

    host::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs(database.iter().map(|url| ("DATABASE_URL", url.as_str())))
        .with_envs([
            ("APP_ENV", "testing"),
            ("BCRYPT_ROUNDS", "4"),
            ("BROADCAST_CONNECTION", "discard"),
            ("CACHE_STORE", "memory"),
            ("FEATURE_STORE", "memory"),
            ("MAIL_MAILER", "log"),
            ("OTEL_SDK_DISABLED", "true"),
            ("QUEUE_CONNECTION", "sync"),
            ("SEARCH_ENGINE", "database"),
            ("SESSION_DRIVER", "memory"),
            ("SMS_SENDER", "log"),
            ("WORKFLOW_STORE", "memory"),
        ])
        .with_envs(
            envs.iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
        )
        .refresh_database()
        .seed_once(rusty_register::seeders::bagisto)
        .create()
}

/// The host as installed: no `MONEY_TRANSFER_*` settings at all.
fn installed() -> Application {
    host(&[])
}

/// Enabled, with transfer instructions.
fn enabled() -> Application {
    host(&[
        ("MONEY_TRANSFER_ENABLED", "true"),
        ("MONEY_TRANSFER_MAILING_ADDRESS", INSTRUCTIONS),
    ])
}

#[laravel::test(app = installed)]
async fn the_installed_plugin_stays_out_of_checkout_until_enabled(app: Application) -> laravel::Result<()> {
    let product = product(&app, "simple", "19.99").await?;
    let shopper = Shopper::new(&app);

    let listed = shopper.prepare(&product).await?;
    assert!(!listed.iter().any(|code| code == CODE), "{listed:?}");
    shopper.choose(CODE).await.assert_status(403);

    shopper.choose("cashondelivery").await.assert_ok();
    let next = shopper.place_order().await;
    assert!(next.contains("/checkout/onepage/success"), "{next}");
    let order = Order::query().first().await?.expect("the order is placed");
    println!(
        "EVIDENCE scenario=host-disabled order=#{} status={}",
        order.increment_id,
        order.status.unwrap_or_default()
    );

    Ok(())
}

#[laravel::test(app = installed)]
async fn the_panel_configures_the_method(app: Application) -> laravel::Result<()> {
    let sections = match config::get("core") {
        Some(Value::Array(items)) => items.iter().filter(|item| item["key"] == SECTION_KEY).count(),
        _ => 0,
    };
    assert_eq!(sections, 1, "the method's settings section is declared once");

    let admin = Admin::factory().create().await?;
    let page = routes::url(
        "admin.configuration.index",
        vec!["sales".into(), "payment_methods".into()],
    )?;
    let response = app.get(page).with_session(admin_session(&admin)).await;
    response.assert_ok();
    let props = page_props(&response);
    let section = props["systemConfig"]["active"]["children"]
        .as_array()
        .expect("the group's sections")
        .iter()
        .find(|child| child["key"] == SECTION_KEY)
        .expect("the method's section in the form")
        .clone();
    assert_eq!(section["fields"].as_array().map(Vec::len), Some(9));
    println!("EVIDENCE scenario=host-settings section={SECTION_KEY} fields=9");

    Ok(())
}

#[laravel::test(app = enabled)]
async fn a_simple_product_is_bought_by_money_transfer(app: Application) -> laravel::Result<()> {
    let product = product(&app, "simple", "19.99").await?;
    let shopper = Shopper::new(&app);

    shopper.checkout_with(&product, CODE).await?;
    let next = shopper.place_order().await;
    assert!(next.ends_with("/checkout/onepage/success"), "{next}");

    let placed = orders().await?;
    assert_eq!(placed.len(), 1);
    let order = &placed[0];
    assert_eq!(method_of(order).await?.as_deref(), Some(CODE));
    assert_eq!(order.status.as_deref(), Some(Order::STATUS_PENDING));
    assert!(transactions_of(order).await?.is_empty());
    shopper
        .get(&next)
        .await
        .assert_ok()
        .assert_see(order.increment_id.as_str());

    app.get("/vendor/moneytransfer/images/money-transfer.png")
        .await
        .assert_ok();

    println!(
        "EVIDENCE scenario=host-purchase order=#{} method={CODE} status={}",
        order.increment_id,
        order.status.clone().unwrap_or_default()
    );

    Ok(())
}
