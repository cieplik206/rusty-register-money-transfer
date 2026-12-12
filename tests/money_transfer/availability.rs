//! When checkout offers money transfer: off when installed and when disabled, never without
//! transfer instructions, never on a channel that switches it off, and always checked before the
//! method is listed or accepted. The core ships no method of its own, so a storefront whose only
//! payment plugin is off offers nothing, and refuses any method it is sent.

use laravel::testing::prelude::*;
use rusty_register::payment::gateways;
use rusty_register::support::core::config;
use rusty_register_money_transfer::CODE;

use crate::support::{
    INSTRUCTIONS, OTHER, Shopper, disabled, disabled_with_other, enabled, enabled_with_other, installed, method_of,
    orders, product, set_config, without_instructions,
};

/// A method no package registers: one the core used to ship.
const UNREGISTERED: &str = "cashondelivery";

async fn listed(app: &Application) -> laravel::Result<(Shopper<'_>, Vec<String>)> {
    let product = product(app, "simple", "25.00").await?;
    let shopper = Shopper::new(app);
    let listed = shopper.prepare(&product).await?;

    Ok((shopper, listed))
}

async fn offers_nothing(app: &Application) -> laravel::Result<()> {
    let (shopper, listed) = listed(app).await?;

    assert!(listed.is_empty(), "no method without an enabled one: {listed:?}");
    shopper.choose(CODE).await.assert_status(403);
    shopper.choose(UNREGISTERED).await.assert_status(403);

    shopper.submit().await;
    assert!(orders().await?.is_empty(), "no order without a method");

    Ok(())
}

#[laravel::test(app = installed)]
async fn an_installed_plugin_offers_nothing_until_enabled(app: Application) -> laravel::Result<()> {
    offers_nothing(&app).await
}

#[laravel::test(app = disabled)]
async fn a_disabled_plugin_offers_nothing(app: Application) -> laravel::Result<()> {
    offers_nothing(&app).await
}

#[laravel::test(app = without_instructions)]
async fn an_enabled_plugin_without_transfer_instructions_offers_nothing(app: Application) -> laravel::Result<()> {
    offers_nothing(&app).await
}

#[laravel::test(app = enabled)]
async fn a_channel_that_switches_the_method_off_offers_nothing(app: Application) -> laravel::Result<()> {
    set_config(&[("sales.payment_methods.moneytransfer.active", "0")]).await?;

    offers_nothing(&app).await
}

#[laravel::test(app = enabled)]
async fn blank_instructions_from_the_panel_offer_nothing(app: Application) -> laravel::Result<()> {
    set_config(&[("sales.payment_methods.moneytransfer.mailing_address", "   ")]).await?;

    offers_nothing(&app).await
}

#[laravel::test(app = enabled)]
async fn the_enabled_method_is_listed_with_its_settings(app: Application) -> laravel::Result<()> {
    let (shopper, listed) = listed(&app).await?;
    assert!(listed.iter().any(|code| code == CODE), "{listed:?}");

    let gateway = gateways::find(CODE).expect("the plugin registered the method");
    let listing = gateway.listing().await?;
    assert_eq!(listing.title, "Bank transfer");
    assert_eq!(listing.sort, 8);
    assert!(
        listing
            .image
            .contains("/vendor/moneytransfer/images/money-transfer.png"),
        "{}",
        listing.image
    );

    shopper.choose(CODE).await.assert_ok();

    Ok(())
}

#[laravel::test(app = without_instructions)]
async fn instructions_set_in_the_panel_enable_the_method(app: Application) -> laravel::Result<()> {
    set_config(&[
        ("sales.payment_methods.moneytransfer.mailing_address", INSTRUCTIONS),
        ("sales.payment_methods.moneytransfer.title", "Przelew"),
    ])
    .await?;

    let (shopper, listed) = listed(&app).await?;
    assert!(listed.iter().any(|code| code == CODE), "{listed:?}");
    assert_eq!(gateways::find(CODE).unwrap().listing().await?.title, "Przelew");
    shopper.choose(CODE).await.assert_ok();

    Ok(())
}

#[laravel::test(app = enabled)]
async fn the_plugin_registers_an_offline_method_under_the_old_code(_app: Application) -> laravel::Result<()> {
    assert!(gateways::find(CODE).is_some());

    let entry = config::get("payment_methods.moneytransfer").expect("the plugin sets its entry");
    assert!(
        entry.get("class").is_none(),
        "the core no longer builds the method: {entry}"
    );
    assert_eq!(entry["offline"], true);
    assert_eq!(entry["active"], true);
    assert_eq!(entry["instructions_field"], "mailing_address");
    assert_eq!(
        entry["instructions_title"],
        "admin::app.configuration.index.sales.payment-methods.mailing-address"
    );
    assert_eq!(entry["mailing_address"], INSTRUCTIONS);

    Ok(())
}

#[laravel::test(app = installed)]
async fn an_installed_plugin_declares_the_method_inactive(_app: Application) -> laravel::Result<()> {
    let entry = config::get("payment_methods.moneytransfer").expect("the plugin sets its entry");
    assert_eq!(entry["active"], false);
    assert!(entry.get("mailing_address").is_none());

    Ok(())
}

#[laravel::test(app = installed)]
async fn the_plugin_serves_its_own_image(app: Application) -> laravel::Result<()> {
    app.get("/vendor/moneytransfer/images/money-transfer.png")
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");

    Ok(())
}

#[laravel::test(app = disabled_with_other)]
async fn a_disabled_plugin_leaves_other_methods_alone(app: Application) -> laravel::Result<()> {
    let (shopper, listed) = listed(&app).await?;
    assert_eq!(listed, [OTHER], "only the other method");

    shopper.choose(CODE).await.assert_status(403);
    shopper.choose(UNREGISTERED).await.assert_status(403);
    shopper.choose(OTHER).await.assert_ok();

    let next = shopper.place_order().await;
    assert!(next.ends_with("/checkout/onepage/success"), "{next}");
    let placed = orders().await?;
    assert_eq!(placed.len(), 1);
    assert_eq!(method_of(&placed[0]).await?.as_deref(), Some(OTHER));

    Ok(())
}

#[laravel::test(app = enabled_with_other)]
async fn the_method_is_listed_beside_other_methods_by_its_sort(app: Application) -> laravel::Result<()> {
    let (shopper, listed) = listed(&app).await?;
    assert_eq!(
        listed,
        [OTHER, CODE],
        "by sort: the other method's 1, then the plugin's 8"
    );

    shopper.choose(UNREGISTERED).await.assert_status(403);
    shopper.choose(CODE).await.assert_ok();

    Ok(())
}
