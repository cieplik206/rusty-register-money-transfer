//! The money transfer block of the panel's order screen (`admin.order.details.payment`): what the
//! shopper was asked to transfer, and whether a paid invoice records the transfer. It offers no
//! action; the shop confirms a transfer through the panel's own invoices and transactions.

use rusty_register::admin_ui::sections::{OrderContext, Panel, Section, SectionFuture, SectionProvider, Tone};
use rusty_register::models::sales::Invoice;
use rusty_register::support::core;

use crate::{CODE, gateway, lang};

/// The block, for orders paid by money transfer.
pub struct TransferPanel;

impl SectionProvider<OrderContext> for TransferPanel {
    fn id(&self) -> &str {
        "moneytransfer.transfer"
    }

    fn order(&self) -> i32 {
        10
    }

    fn permission(&self) -> Option<&str> {
        Some("sales.orders.view")
    }

    fn resolve<'a>(&'a self, context: &'a OrderContext) -> SectionFuture<'a> {
        Box::pin(async move {
            let order = &context.order;

            if order.payment_method.as_deref() != Some(CODE) {
                return Ok(None);
            }

            let paid = Invoice::query()
                .filter(Invoice::order_id.eq(order.id))
                .filter(Invoice::state.eq("paid"))
                .exists()
                .await?;

            let mut panel = Panel::new(lang::get("panel.title"))
                .description(lang::get("panel.description"))
                .text(lang::get("panel.reference"), order.increment_id.clone())
                .money(
                    lang::get("panel.amount"),
                    order.grand_total,
                    order.order_currency_code.clone().unwrap_or_default(),
                );

            panel = if paid {
                panel.status(lang::get("panel.paid"), Tone::Success)
            } else {
                panel.status(lang::get("panel.awaiting"), Tone::Warning)
            };

            let core = core::load().await?;
            panel = panel.text(
                lang::get("panel.instructions"),
                gateway::instructions_for_channel(&core, order.channel_id)
                    .unwrap_or_else(|| lang::get("panel.no-instructions")),
            );

            Ok(Some(Section::panel(panel)))
        })
    }
}
