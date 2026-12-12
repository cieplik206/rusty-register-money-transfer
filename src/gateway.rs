//! The `moneytransfer` method as the core's checkout and panel see it.
//!
//! Checkout lists it only while [`settings_allow`] holds for the cart's channel: the plugin is
//! enabled, the channel has not switched the method off, and there are transfer instructions to
//! show. The order is placed by the core; the method only sends the shopper to the core's order
//! confirmation. It calls no operator and records no payment.

use std::sync::atomic::{AtomicBool, Ordering};

use rusty_register::checkout::cart::Cart;
use rusty_register::models::sales::Order;
use rusty_register::payment::gateways::{Gateway, GatewayFuture, Listing};
use rusty_register::product::data::to_number;
use rusty_register::support::core::config::{display, is_truthy};
use rusty_register::support::core::{self, Core};
use rusty_register::support::routes;
use serde_json::Value;

use crate::config::MoneyTransferConfig;
use crate::metadata::INSTRUCTIONS_FIELD;
use crate::{ASSETS, CODE, lang};

/// The bundled image, used when the panel sets none for the channel.
pub const IMAGE: &str = "images/money-transfer.png";

/// Whether the missing instructions were logged, so a misconfigured shop is told once per process
/// rather than on every checkout.
static WARNED_WITHOUT_INSTRUCTIONS: AtomicBool = AtomicBool::new(false);

/// Manual money transfer.
pub struct MoneyTransferGateway;

impl Gateway for MoneyTransferGateway {
    fn code(&self) -> &str {
        CODE
    }

    fn is_available<'a>(&'a self, cart: &'a Cart) -> GatewayFuture<'a, bool> {
        Box::pin(async move {
            if cart.get_cart().await?.is_none() {
                return Ok(false);
            }

            Ok(settings_allow(&MoneyTransferConfig::current(), &*core::load().await?))
        })
    }

    fn listing(&self) -> GatewayFuture<'_, Listing> {
        Box::pin(async move { listing(&*core::load().await?).await })
    }

    fn checkout_redirect<'a>(&'a self, order: &'a Order) -> GatewayFuture<'a, String> {
        Box::pin(async move {
            tracing::info!(
                order_id = order.id,
                increment_id = %order.increment_id,
                "moneytransfer: order placed, awaiting a manual transfer"
            );

            // The core flashes the order to the confirmation for an offline method; the shopper
            // sees it, with the transfer instructions, at the storefront's own success page.
            routes::url("shop.checkout.onepage.success", Vec::new())
        })
    }
}

/// `sales.payment_methods.moneytransfer.{field}` for the current channel and locale: the shop's
/// stored value, else the plugin's default.
pub fn setting(core: &Core, field: &str) -> Value {
    core.config_data(&format!("sales.payment_methods.{CODE}.{field}"))
}

/// The transfer instructions for the current channel, when there are any to show.
pub fn instructions(core: &Core) -> Option<String> {
    filled(&setting(core, INSTRUCTIONS_FIELD))
}

/// The transfer instructions for the channel, else the current one.
pub fn instructions_for_channel(core: &Core, channel_id: Option<u32>) -> Option<String> {
    let channel = channel_id
        .and_then(|id| core.channel_by_id(id))
        .map(|channel| channel.code.clone());

    filled(&core.config_data_in(
        &format!("sales.payment_methods.{CODE}.{INSTRUCTIONS_FIELD}"),
        channel.as_deref(),
        None,
    ))
}

fn filled(value: &Value) -> Option<String> {
    let text = display(value);
    let text = text.trim();

    (!text.is_empty()).then(|| text.to_owned())
}

/// Whether the settings offer the method on the current channel: enabled in the plugin, active on
/// the channel, and with transfer instructions to show the shopper.
pub fn settings_allow(settings: &MoneyTransferConfig, core: &Core) -> bool {
    if !settings.enabled || !is_truthy(&setting(core, "active")) {
        return false;
    }

    if instructions(core).is_none() {
        if !WARNED_WITHOUT_INSTRUCTIONS.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                "moneytransfer: enabled without transfer instructions; set MONEY_TRANSFER_MAILING_ADDRESS or the \
             method's mailing address in the panel"
            );
        }
        return false;
    }

    true
}

/// How checkout and the panel present the method on the current channel.
pub async fn listing(core: &Core) -> laravel::Result<Listing> {
    let settings = MoneyTransferConfig::current();
    let text = |field: &str, fallback: &str| {
        let value = display(&setting(core, field));
        let value = value.trim();

        if value.is_empty() {
            fallback.to_owned()
        } else {
            value.to_owned()
        }
    };

    let image = match display(&setting(core, "image")) {
        path if !path.trim().is_empty() => laravel::storage::url(path.trim()).await?,
        _ => laravel::url::vendor_asset(ASSETS, IMAGE),
    };

    Ok(Listing {
        title: text("title", &lang::get("title")),
        description: text("description", ""),
        image,
        sort: to_number(&setting(core, "sort")).map_or(settings.sort, |sort| sort as i64),
    })
}
