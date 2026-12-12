//! An order paid by money transfer, through the storefront's checkout: placed once, confirmed at
//! the storefront's success page, waiting for the transfer, with the instructions on the order.

use laravel::testing::prelude::*;
use rusty_register::models::checkout::{Cart, CartItem};
use rusty_register::models::sales::Order;
use rusty_register::payment::{self, gateways};
use rusty_register_money_transfer::CODE;

use crate::support::{
    INSTRUCTIONS, Shopper, enabled, invoices_of, method_of, orders, product, set_config, transactions_of,
};

#[laravel::test(app = enabled)]
async fn an_order_is_placed_once_and_confirmed_without_recording_a_payment(app: Application) -> laravel::Result<()> {
    let product = product(&app, "simple", "123.45").await?;
    let shopper = Shopper::new(&app);

    let listed = shopper.checkout_with(&product, CODE).await?;
    assert!(listed.iter().any(|code| code == CODE), "{listed:?}");

    let next = shopper.place_order().await;
    assert!(next.ends_with("/checkout/onepage/success"), "{next}");

    let placed = orders().await?;
    assert_eq!(placed.len(), 1, "one order");
    let order = &placed[0];
    assert_eq!(method_of(order).await?.as_deref(), Some(CODE));
    assert_eq!(
        order
            .payment()
            .first()
            .await?
            .and_then(|payment| payment.method_title)
            .as_deref(),
        Some("Bank transfer")
    );
    assert_eq!(
        order.status.as_deref(),
        Some(Order::STATUS_PENDING),
        "awaiting the transfer"
    );
    assert!(
        invoices_of(order).await?.is_empty(),
        "no invoice unless the channel asks for one"
    );
    assert!(transactions_of(order).await?.is_empty(), "no payment is recorded");

    // The storefront's own confirmation shows the order checkout flashed to it.
    shopper
        .get(&next)
        .await
        .assert_ok()
        .assert_see(order.increment_id.as_str());

    // Submitting the same cart again places no second order.
    shopper.submit().await;
    assert_eq!(orders().await?.len(), 1, "still one order");

    // The method answers the same order with the same confirmation, and records nothing.
    let gateway = gateways::find(CODE).unwrap();
    assert_eq!(gateway.checkout_redirect(order).await?, next);
    assert_eq!(gateway.checkout_redirect(order).await?, next);
    assert!(transactions_of(order).await?.is_empty());
    assert_eq!(
        Order::find_or_fail(order.id).await?.status.as_deref(),
        Some(Order::STATUS_PENDING)
    );

    println!(
        "EVIDENCE scenario=checkout order=#{} order_id={} method={CODE} status={} invoices=0 transactions=0",
        order.increment_id,
        order.id,
        order.status.clone().unwrap_or_default()
    );

    Ok(())
}

#[laravel::test(app = enabled)]
async fn a_product_bought_now_is_paid_by_transfer(app: Application) -> laravel::Result<()> {
    let basket_product = product(&app, "simple", "10.00").await?;
    let bought_now = product(&app, "simple", "42.00").await?;
    let shopper = Shopper::new(&app);

    shopper.add(&basket_product, false).await?.assert_ok();
    shopper.add(&bought_now, true).await?.assert_ok();
    let listed = shopper.to_payment(&bought_now).await?;
    assert!(listed.iter().any(|code| code == CODE), "{listed:?}");
    shopper.choose(CODE).await.assert_ok();

    // An offline method confirms at the standard success page, which shows the order checkout
    // flashed: the URL carries no buy now token.
    let next = shopper.place_order().await;
    assert!(next.ends_with("/checkout/onepage/success"), "{next}");
    assert!(!next.contains("buy_now="), "{next}");

    let placed = orders().await?;
    assert_eq!(placed.len(), 1);
    let order = &placed[0];
    assert_eq!(method_of(order).await?.as_deref(), Some(CODE));
    let items = order.items().get().await?;
    assert_eq!(items.len(), 1, "only the product bought now");
    assert_eq!(items[0].product_id, Some(bought_now.id));

    shopper
        .get(&next)
        .await
        .assert_ok()
        .assert_see(order.increment_id.as_str());

    shopper.submit().await;
    assert_eq!(orders().await?.len(), 1, "a repeated buy now places no second order");

    // The basket the shopper filled before buying now is left as it was.
    let basket = CartItem::query()
        .filter(CartItem::product_id.eq(basket_product.id))
        .get()
        .await?;
    assert_eq!(basket.len(), 1, "the basket keeps its product");
    let basket_cart = Cart::find_or_fail(basket[0].cart_id).await?;
    assert_eq!(basket_cart.is_active, Some(true));
    assert_ne!(basket_cart.is_buy_now, Some(true));
    assert!(
        Order::query()
            .filter(Order::cart_id.eq(Some(basket_cart.id as i32)))
            .first()
            .await?
            .is_none(),
        "the basket became no order"
    );

    Ok(())
}

#[laravel::test(app = enabled)]
async fn the_order_shows_the_transfer_instructions(app: Application) -> laravel::Result<()> {
    let product = product(&app, "simple", "15.00").await?;
    let shopper = Shopper::new(&app);
    shopper.checkout_with(&product, CODE).await?;
    shopper.place_order().await;

    let details = payment::additional_details(CODE).await?;
    assert_eq!(
        details["title"], "Send Check to",
        "the core's title of the mailing address"
    );
    assert_eq!(details["value"], INSTRUCTIONS);

    // What the panel stores for the channel wins over the plugin's default.
    set_config(&[("sales.payment_methods.moneytransfer.mailing_address", "IBAN PL11 2222")]).await?;
    assert_eq!(payment::additional_details(CODE).await?["value"], "IBAN PL11 2222");

    Ok(())
}
