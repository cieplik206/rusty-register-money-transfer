//! The method in the panel: an admin places a customer's order paid by money transfer, only while
//! the method is offered, and the order screen shows the instructions and the transfer block, for
//! the plugin's orders only.

use laravel::testing::prelude::*;
use rusty_register::models::sales::{Order, OrderPayment};
use rusty_register::models::user::Admin;
use rusty_register_money_transfer::CODE;
use serde_json::{Value, json};

use crate::support::{
    INSTRUCTIONS, OTHER, Shopper, admin_cart, admin_cart_to_payment, admin_session, disabled_with_other, enabled,
    enabled_with_other, installed, invoices_of, method_of, orders, page_props, product, transactions_of, url_with,
};

/// The order screen's sections and order props for an admin.
async fn order_screen(app: &Application, order: &Order) -> laravel::Result<(Vec<Value>, Value)> {
    let admin = Admin::factory().create().await?;
    let response = app
        .get(url_with("admin.sales.orders.view", order.id))
        .with_session(admin_session(&admin))
        .await;
    response.assert_ok();
    let props = page_props(&response);

    Ok((
        props["sections"].as_array().cloned().unwrap_or_default(),
        props["order"].clone(),
    ))
}

fn has_transfer_block(sections: &[Value]) -> bool {
    sections.iter().any(|section| section["id"] == "moneytransfer.transfer")
}

#[laravel::test(app = enabled)]
async fn an_admin_places_an_order_paid_by_transfer(app: Application) -> laravel::Result<()> {
    let product = product(&app, "simple", "80.00").await?;
    let admin = Admin::factory().create().await?;
    let session = admin_session(&admin);
    let (customer, cart) = admin_cart().await?;

    let listed = admin_cart_to_payment(&app, &session, &customer, &cart, &product).await?;
    assert_eq!(listed, [CODE], "the panel offers the method, and only it");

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

    // The cart became the order; placing it again places nothing, and answers with that order.
    let again = app
        .post(url_with("admin.sales.orders.store", cart.id))
        .with_session(session)
        .header("accept", "application/json")
        .json(json!({}))
        .await;
    again.assert_ok();
    assert_eq!(again.json(), placed.json(), "the same order again");
    assert_eq!(
        again.json()["data"]["redirect_url"],
        url_with("admin.sales.orders.view", order.id)
    );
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
    assert!(listed.is_empty(), "no method without an enabled one: {listed:?}");

    for method in [CODE, "cashondelivery"] {
        app.post(url_with("admin.sales.cart.payment_methods.store", cart.id))
            .with_session(session.clone())
            .header("accept", "application/json")
            .json(json!({ "payment": { "method": method } }))
            .await
            .assert_status(403);
    }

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

#[laravel::test(app = disabled_with_other)]
async fn the_panel_offers_only_the_other_method_while_the_plugin_is_off(app: Application) -> laravel::Result<()> {
    let product = product(&app, "simple", "80.00").await?;
    let admin = Admin::factory().create().await?;
    let session = admin_session(&admin);
    let (customer, cart) = admin_cart().await?;

    let listed = admin_cart_to_payment(&app, &session, &customer, &cart, &product).await?;
    assert_eq!(listed, [OTHER]);

    app.post(url_with("admin.sales.cart.payment_methods.store", cart.id))
        .with_session(session.clone())
        .header("accept", "application/json")
        .json(json!({ "payment": { "method": CODE } }))
        .await
        .assert_status(403);

    app.post(url_with("admin.sales.cart.payment_methods.store", cart.id))
        .with_session(session.clone())
        .header("accept", "application/json")
        .json(json!({ "payment": { "method": OTHER } }))
        .await
        .assert_ok();
    app.post(url_with("admin.sales.orders.store", cart.id))
        .with_session(session)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_ok();

    let order = Order::query()
        .filter(Order::cart_id.eq(Some(cart.id as i32)))
        .first_or_fail()
        .await?;
    assert_eq!(method_of(&order).await?.as_deref(), Some(OTHER));

    Ok(())
}

#[laravel::test(app = enabled)]
async fn the_order_screen_shows_the_instructions_and_the_transfer(app: Application) -> laravel::Result<()> {
    let product = product(&app, "simple", "64.00").await?;
    let shopper = Shopper::new(&app);
    shopper.checkout_with(&product, CODE).await?;
    shopper.place_order().await;
    let order = Order::query().first_or_fail().await?;

    let (sections, props_order) = order_screen(&app, &order).await?;

    let details = &props_order["payment_additional_details"];
    assert_eq!(details["title"], "Send Check to");
    assert_eq!(details["value"], INSTRUCTIONS);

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

#[laravel::test(app = enabled_with_other)]
async fn other_orders_get_no_transfer_block(app: Application) -> laravel::Result<()> {
    let product = product(&app, "simple", "64.00").await?;
    let shopper = Shopper::new(&app);
    shopper.checkout_with(&product, OTHER).await?;
    shopper.place_order().await;
    let placed = orders().await?;
    assert_eq!(placed.len(), 1);
    assert_eq!(method_of(&placed[0]).await?.as_deref(), Some(OTHER));

    let (sections, props_order) = order_screen(&app, &placed[0]).await?;
    assert!(!has_transfer_block(&sections), "{sections:?}");
    assert_eq!(props_order["payment_title"], "Test offline");
    assert_ne!(props_order["payment_additional_details"]["value"], INSTRUCTIONS);

    Ok(())
}

/// An order placed before the core's own methods moved out: its payment names cash on delivery,
/// which no package registers now.
#[laravel::test(app = enabled_with_other)]
async fn a_historical_order_of_a_removed_method_keeps_its_name_and_gets_no_transfer_block(
    app: Application,
) -> laravel::Result<()> {
    let product = product(&app, "simple", "64.00").await?;
    let shopper = Shopper::new(&app);
    shopper.checkout_with(&product, OTHER).await?;
    shopper.place_order().await;
    let order = Order::query().first_or_fail().await?;

    let updated = OrderPayment::query()
        .filter(OrderPayment::order_id.eq(order.id))
        .update()
        .method("cashondelivery".to_owned())
        .method_title(Some("Cash On Delivery".to_owned()))
        .await?;
    assert_eq!(updated, 1, "the order's payment");

    let (sections, props_order) = order_screen(&app, &order).await?;
    assert!(!has_transfer_block(&sections), "{sections:?}");
    assert_eq!(
        props_order["payment_title"], "Cash On Delivery",
        "the title it was placed with"
    );
    assert_eq!(
        props_order["payment_additional_details"],
        json!([]),
        "no instructions of a removed method"
    );

    Ok(())
}
