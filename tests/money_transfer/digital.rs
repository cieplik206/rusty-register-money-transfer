//! Products that do not ship: a virtual product is paid by transfer without a shipping step, and
//! a download stays locked until the shop confirms the transfer, even when the channel invoices
//! money transfer orders at once.

use laravel::testing::prelude::*;
use rusty_register::models::customer::Customer;
use rusty_register::models::sales::DownloadableLinkPurchased;
use rusty_register_money_transfer::CODE;

use crate::support::{Shopper, enabled, invoices_of, method_of, orders, product, set_config, transactions_of};

#[laravel::test(app = enabled)]
async fn a_virtual_product_is_paid_by_transfer(app: Application) -> laravel::Result<()> {
    let product = product(&app, "virtual", "30.00").await?;
    let shopper = Shopper::new(&app);

    let listed = shopper.checkout_with(&product, CODE).await?;
    assert!(listed.iter().any(|code| code == CODE), "{listed:?}");
    assert!(
        !listed.iter().any(|code| code == "cashondelivery"),
        "cash on delivery needs a product that ships: {listed:?}"
    );

    let next = shopper.place_order().await;
    assert!(next.ends_with("/checkout/onepage/success"), "{next}");

    let placed = orders().await?;
    assert_eq!(placed.len(), 1);
    assert_eq!(method_of(&placed[0]).await?.as_deref(), Some(CODE));
    assert!(transactions_of(&placed[0]).await?.is_empty());
    shopper
        .get(&next)
        .await
        .assert_ok()
        .assert_see(placed[0].increment_id.as_str());

    Ok(())
}

#[laravel::test(app = enabled)]
async fn a_download_waits_for_the_transfer_even_when_orders_are_invoiced(app: Application) -> laravel::Result<()> {
    set_config(&[
        ("sales.payment_methods.moneytransfer.generate_invoice", "1"),
        ("sales.payment_methods.moneytransfer.invoice_status", "paid"),
    ])
    .await?;

    let customer = Customer::factory().create().await?;
    let product = product(&app, "downloadable", "12.00").await?;
    let shopper = Shopper::signed_in(&app, &customer);

    let listed = shopper.checkout_with(&product, CODE).await?;
    assert!(listed.iter().any(|code| code == CODE), "{listed:?}");

    let next = shopper.place_order().await;
    assert!(next.ends_with("/checkout/onepage/success"), "{next}");

    let placed = orders().await?;
    assert_eq!(placed.len(), 1);
    let order = &placed[0];
    assert_eq!(method_of(order).await?.as_deref(), Some(CODE));
    assert!(
        invoices_of(order).await?.is_empty(),
        "invoicing would release the download before the transfer"
    );

    let links = DownloadableLinkPurchased::query()
        .filter(DownloadableLinkPurchased::order_id.eq(order.id))
        .get()
        .await?;
    assert!(!links.is_empty(), "the order grants the link");
    assert!(
        links.iter().all(|link| link.status.as_deref() == Some("pending")),
        "the link waits for the transfer"
    );

    println!(
        "EVIDENCE scenario=download order=#{} links={} link_status=pending invoices=0",
        order.increment_id,
        links.len()
    );

    Ok(())
}
