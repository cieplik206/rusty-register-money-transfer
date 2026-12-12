//! The optional invoice at placement: written by the plugin's own listener, for this method
//! only, once per order, and never as a payment the shop has not received.

use laravel::testing::prelude::*;
use rusty_register::models::sales::Order;
use rusty_register_money_transfer::{CODE, invoice};

use crate::support::{
    OTHER, Shopper, enabled, enabled_with_other, invoices_of, method_of, orders, product, set_config, transactions_of,
};

async fn order_paid_with(app: &Application, method: &str) -> laravel::Result<Order> {
    let product = product(app, "simple", "50.00").await?;
    let shopper = Shopper::new(app);
    shopper.checkout_with(&product, method).await?;
    shopper.place_order().await;

    let placed = orders().await?;
    assert_eq!(placed.len(), 1);
    assert_eq!(method_of(&placed[0]).await?.as_deref(), Some(method));

    Order::find_or_fail(placed[0].id).await
}

#[laravel::test(app = enabled)]
async fn the_channel_may_invoice_a_transfer_order_once(app: Application) -> laravel::Result<()> {
    set_config(&[
        ("sales.payment_methods.moneytransfer.generate_invoice", "1"),
        ("sales.payment_methods.moneytransfer.invoice_status", "paid"),
        ("sales.payment_methods.moneytransfer.order_status", "processing"),
    ])
    .await?;

    let order = order_paid_with(&app, CODE).await?;

    let invoices = invoices_of(&order).await?;
    assert_eq!(invoices.len(), 1, "one invoice");
    assert_eq!(
        invoices[0].state.as_deref(),
        Some(invoice::INVOICE_STATE),
        "the invoice awaits the transfer"
    );
    assert_eq!(
        order.status.as_deref(),
        Some(Order::STATUS_PROCESSING),
        "the channel's order status"
    );
    assert!(transactions_of(&order).await?.is_empty(), "no payment is recorded");

    // The listener running again, or late, invoices nothing more.
    invoice::invoice_once(order.id, invoice::DEFAULT_ORDER_STATE).await?;
    assert_eq!(invoices_of(&order).await?.len(), 1, "still one invoice");

    println!(
        "EVIDENCE scenario=invoice order=#{} invoice_state={} order_status={} invoices=1 transactions=0",
        order.increment_id,
        invoices[0].state.clone().unwrap_or_default(),
        order.status.clone().unwrap_or_default()
    );

    Ok(())
}

#[laravel::test(app = enabled)]
async fn an_invoiced_transfer_order_awaits_payment_by_default(app: Application) -> laravel::Result<()> {
    set_config(&[("sales.payment_methods.moneytransfer.generate_invoice", "1")]).await?;

    let order = order_paid_with(&app, CODE).await?;

    let invoices = invoices_of(&order).await?;
    assert_eq!(invoices.len(), 1);
    assert_eq!(invoices[0].state.as_deref(), Some("pending"));
    assert_eq!(order.status.as_deref(), Some(Order::STATUS_PENDING_PAYMENT));

    Ok(())
}

#[laravel::test(app = enabled_with_other)]
async fn orders_of_other_methods_are_not_invoiced_by_the_plugin(app: Application) -> laravel::Result<()> {
    set_config(&[
        ("sales.payment_methods.moneytransfer.generate_invoice", "1"),
        ("sales.payment_methods.moneytransfer.order_status", "processing"),
    ])
    .await?;

    let order = order_paid_with(&app, OTHER).await?;

    assert!(
        invoices_of(&order).await?.is_empty(),
        "the plugin invoices its own orders only"
    );
    assert_eq!(
        order.status.as_deref(),
        Some(Order::STATUS_PENDING),
        "and leaves their state"
    );

    assert!(transactions_of(&order).await?.is_empty());

    // The same channel does invoice a transfer order, so the setting is on.
    let product = product(&app, "simple", "20.00").await?;
    let shopper = Shopper::new(&app);
    shopper.checkout_with(&product, CODE).await?;
    shopper.place_order().await;
    let placed = orders().await?;
    assert_eq!(placed.len(), 2);
    let transfer = placed
        .iter()
        .find(|placed| placed.id != order.id)
        .expect("the transfer order");
    assert_eq!(method_of(transfer).await?.as_deref(), Some(CODE));
    assert_eq!(invoices_of(transfer).await?.len(), 1);
    assert!(
        invoices_of(&order).await?.is_empty(),
        "still no invoice for the other method's order"
    );

    Ok(())
}
