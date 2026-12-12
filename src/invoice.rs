//! The invoice a money transfer order gets when it is placed, when the channel's
//! `sales.payment_methods.moneytransfer.generate_invoice` asks for one: Bagisto's
//! `GenerateInvoice` listener for this method alone.
//!
//! The invoice documents what the shopper is to transfer; it does not say the transfer arrived:
//!
//! - It is `pending`, whatever `invoice_status` says, so it never records a payment the shop has
//!   not seen. The shop marks it paid in the panel once the money is in its account.
//! - The order takes the channel's `order_status`, else `pending_payment`.
//! - An order with a downloadable product gets no invoice here: invoicing releases its download
//!   links, which must wait for the transfer. The shop invoices it in the panel after the payment.
//! - An order is invoiced once: under a lock of the order's row, an order that already has an
//!   invoice, or nothing left to invoice, is left alone.

use laravel::db;
use laravel::event::{Event, listener};
use rusty_register::events::OrderSaved;
use rusty_register::models::sales::{Invoice, Order, OrderItem};
use rusty_register::sales::invoices::{self, NewInvoice, NewInvoiceItems};
use rusty_register::support::core::config::{display, is_truthy};
use rusty_register::support::core::{self, Core};
use serde_json::Value;

use crate::CODE;

/// The invoice state the plugin writes.
pub const INVOICE_STATE: &str = "pending";

/// The order state when the channel sets none.
pub const DEFAULT_ORDER_STATE: &str = "pending_payment";

/// The order states the panel offers for the method.
const ORDER_STATES: [&str; 3] = ["pending", "pending_payment", "processing"];

#[listener]
pub async fn invoice_money_transfer_order(event: Event<OrderSaved>) -> laravel::Result<()> {
    let order = &event.order;

    let Some(payment) = order.payment().first().await? else {
        return Ok(());
    };

    if payment.method != CODE {
        return Ok(());
    }

    let core = core::load().await?;
    let setting = |field: &str| channel_setting(&core, order, field);

    if !is_truthy(&setting("generate_invoice")) {
        return Ok(());
    }

    if display(&setting("invoice_status")) == "paid" {
        tracing::warn!(
            order_id = order.id,
            "moneytransfer: the invoice is written as pending; a transfer is paid only once the shop receives it"
        );
    }

    let order_state = match display(&setting("order_status")) {
        state if ORDER_STATES.contains(&state.as_str()) => state,
        _ => DEFAULT_ORDER_STATE.to_owned(),
    };

    invoice_once(order.id, &order_state).await
}

/// Invoices what is left of the order, unless it already has an invoice or holds a downloadable
/// product.
pub async fn invoice_once(order_id: u32, order_state: &str) -> laravel::Result<()> {
    db::transaction(async |_| {
        let Some(order) = Order::query()
            .filter(Order::id.eq(order_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(());
        };

        if Invoice::query().filter(Invoice::order_id.eq(order.id)).exists().await? {
            return Ok(());
        }

        let items: Vec<OrderItem> = order.items().get().await?;

        if items.iter().any(is_downloadable) {
            tracing::info!(
                order_id = order.id,
                "moneytransfer: no invoice at placement for an order with downloads; invoice it once the transfer arrives"
            );
            return Ok(());
        }

        let quantities: Vec<(u32, i32)> = items
            .iter()
            .map(|item| (item.id, item.qty_to_invoice()))
            .filter(|(_, quantity)| *quantity > 0)
            .collect();

        if quantities.is_empty() {
            return Ok(());
        }

        let invoice = invoices::create(
            NewInvoice {
                order_id: order.id,
                invoice: NewInvoiceItems { items: quantities },
            },
            Some(INVOICE_STATE),
            Some(order_state),
        )
        .await?;

        tracing::info!(
            order_id = order.id,
            invoice_id = invoice.id,
            "moneytransfer: pending invoice issued for the transfer"
        );

        Ok(())
    })
    .await
}

/// The setting for the order's channel, else the current one.
fn channel_setting(core: &Core, order: &Order, field: &str) -> Value {
    let channel = order
        .channel_id
        .and_then(|id| core.channel_by_id(id))
        .map(|channel| channel.code.clone());

    core.config_data_in(
        &format!("sales.payment_methods.{CODE}.{field}"),
        channel.as_deref(),
        None,
    )
}

fn is_downloadable(item: &OrderItem) -> bool {
    item.r#type.as_deref() == Some("downloadable")
}
