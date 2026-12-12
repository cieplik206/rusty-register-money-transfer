//! The plugin installed in a storefront of the core, on PostgreSQL. Every scenario goes through
//! the storefront's own checkout or the panel's own order screens; nothing calls a payment
//! operator.

mod support;

mod availability;
mod checkout;
mod digital;
mod invoice;
mod panel;
mod settings;
