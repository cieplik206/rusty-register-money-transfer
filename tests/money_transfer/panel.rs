//! The method in the panel: an admin places a customer's order paid by money transfer, only while
//! the method is offered, and the order screen shows the instructions and the transfer block.

use laravel::testing::prelude::*;
use rusty_register::models::sales::Order;
use rusty_register::models::user::Admin;
use rusty_register_money_transfer::CODE;
use serde_json::json;

use crate::support::{
    INSTRUCTIONS, Shopper, admin_cart, admin_cart_to_payment, admin_session, enabled, installed, invoices_of,
    method_of, page_props, product, transactions_of, url_with,
};

#[laravel::test(app = enabled)]
async fn an_admin_places_an_order_paid_by_transfer(app: Application) -> laravel::Result<()> {
    let product = product(&app, "simple", "80.00").await?;
    let admin = Admin::factory().create().await?;
    let session = admin_session(&admin);
    let (customer, cart) = admin_cart().await?;

    let listed = admin_cart_to_payment(&app, &session, &customer, &cart, &product).await?;
    assert!(
        listed.iter().any(|code| code == CODE),
        "the panel offers the method: {listed:?}"
    );

    app.post(url_with("admin.sales.cart.payment_methods.store", cart.id))
        .with_session(session.clone())
        .header("accept", "application/json")
        .json(json!({ "payment": { "method": CODE } }))
        .await
        .assert_ok();

    let placed = app
        .post(url_with("admin.sales.orders.store", cart.id))
        .with_session(session.clone())
        .header("accept", "application/json")
        .json(json!({}))
        .await;
    placed.assert_ok().assert_json_path("data.redirect", true);

    let order = Order::query()
        .filter(Order::cart_id.eq(Some(cart.id as i32)))
        .first_or_fail()
        .await?;
    assert_eq!(method_of(&order).await?.as_deref(), Some(CODE));
    assert_eq!(order.customer_id, Some(customer.id));
    assert_eq!(order.status.as_deref(), Some(Order::STATUS_PENDING));
    assert!(invoices_of(&order).await?.is_empty());
    assert!(transactions_of(&order).await?.is_empty());

    // The cart became the order; placing it again places nothing.
    let again = app
        .post(url_with("admin.sales.orders.store", cart.id))
        .with_session(session)
        .header("accept", "application/json")
        .json(json!({}))
        .await;
    assert!(!again.status().is_success(), "{}", again.status());
    assert_eq!(
        Order::query()
            .filter(Order::cart_id.eq(Some(cart.id as i32)))
            .count()
            .await?,
        1
    );

    println!(
        "EVIDENCE scenario=panel order=#{} method={CODE} status={}",
        order.increment_id,
        order.status.clone().unwrap_or_default()
    );

    Ok(())
}

#[laravel::test(app = installed)]
async fn the_panel_offers_nothing_while_the_method_is_off(app: Application) -> laravel::Result<()> {
    let product = product(&app, "simple", "80.00").await?;
    let admin = Admin::factory().create().await?;
    let session = admin_session(&admin);
    let (customer, cart) = admin_cart().await?;

    let listed = admin_cart_to_payment(&app, &session, &customer, &cart, &product).await?;
    assert!(!listed.iter().any(|code| code == CODE), "{listed:?}");

    app.post(url_with("admin.sales.cart.payment_methods.store", cart.id))
        .with_session(session.clone())
        .header("accept", "application/json")
        .json(json!({ "payment": { "method": CODE } }))
        .await;

    let placed = app
        .post(url_with("admin.sales.orders.store", cart.id))
        .with_session(session)
        .header("accept", "application/json")
        .json(json!({}))
        .await;
    assert!(!placed.status().is_success(), "{}", placed.status());
    assert_eq!(
        Order::query()
            .filter(Order::cart_id.eq(Some(cart.id as i32)))
            .count()
            .await?,
        0,
        "no order with a method that is off"
    );

    Ok(())
}

#[laravel::test(app = enabled)]
async fn the_order_screen_shows_the_instructions_and_the_transfer(app: Application) -> laravel::Result<()> {
    let product = product(&app, "simple", "64.00").await?;
    let shopper = Shopper::new(&app);
    shopper.checkout_with(&product, CODE).await?;
    shopper.place_order().await;
    let order = Order::query().first_or_fail().await?;

    let admin = Admin::factory().create().await?;
    let response = app
        .get(url_with("admin.sales.orders.view", order.id))
        .with_session(admin_session(&admin))
        .await;
    response.assert_ok();
    let props = page_props(&response);

    let details = &props["order"]["payment_additional_details"];
    assert_eq!(details["title"], "Send Check to");
    assert_eq!(details["value"], INSTRUCTIONS);

    let sections = props["sections"].as_array().cloned().unwrap_or_default();
    let transfer = sections
        .iter()
        .find(|section| section["id"] == "moneytransfer.transfer")
        .unwrap_or_else(|| panic!("the transfer block: {sections:?}"));
    let text = transfer.to_string();
    assert!(text.contains("Awaiting the transfer"), "{text}");
    assert!(text.contains(order.increment_id.as_str()), "{text}");
    assert!(text.contains(INSTRUCTIONS), "{text}");

    Ok(())
}
