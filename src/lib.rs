//! Manual money transfer for Rusty Register, under the method code `moneytransfer`: an offline
//! checkout method that places the order, sends the shopper to the order confirmation and shows
//! the shop's transfer instructions (the `mailing_address` field) with the order. Nothing is sent
//! to a payment operator and nothing marks an order paid: the shop confirms the transfer itself.
//!
//! The method stays out of checkout until `MONEY_TRANSFER_ENABLED` is on and transfer
//! instructions are configured.
//!
//! ```no_run
//! # use laravel::Application;
//! Application::configure().with_providers(|providers| {
//!     providers.add(rusty_register::RustyRegisterServiceProvider);
//!     providers.add(rusty_register_money_transfer::MoneyTransferServiceProvider);
//! });
//! ```

pub mod config;
pub mod gateway;
pub mod invoice;
pub mod lang;
pub mod metadata;
pub mod panel;
pub mod settings;

use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use rusty_register::admin_ui::sections;
use rusty_register::payment::gateways;

pub use config::MoneyTransferConfig;
pub use gateway::MoneyTransferGateway;

/// The method code the cart, the order's payment and the shop's settings store. Orders placed
/// before the method moved out of the core keep it.
pub const CODE: &str = "moneytransfer";

/// The namespace the plugin's assets are served under, `/vendor/moneytransfer/...`.
pub const ASSETS: &str = "moneytransfer";

/// Registers the method with checkout and the panel, its settings section, its invoice listener,
/// its order panel and its image.
pub struct MoneyTransferServiceProvider;

impl ServiceProvider for MoneyTransferServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
        app.routing().assets(ASSETS, laravel::embed!("public"));

        gateways::register(app, Arc::new(MoneyTransferGateway));
        sections::register(app, sections::ORDER_DETAILS_PAYMENT, panel::TransferPanel);
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        // The panel's settings for the method first: the core reads the defaults below for them.
        settings::register();
        metadata::register(app.config().section::<MoneyTransferConfig>());

        Ok(())
    }
}
