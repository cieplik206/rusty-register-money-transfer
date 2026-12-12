//! The storefront: the core and the money transfer plugin, registered as a shop registers them.

use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use rusty_register::RustyRegisterServiceProvider;
use rusty_register_money_transfer::MoneyTransferServiceProvider;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(RustyRegisterServiceProvider);
            providers.add(MoneyTransferServiceProvider);
        })
        .with_seeders(|seeders, _| {
            seeders.discover("rusty_register");
        })
        .with_routing(|routing, _| {
            routing.channels(rusty_register::channels).health("/up");
        })
}
