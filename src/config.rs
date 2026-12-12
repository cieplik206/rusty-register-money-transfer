//! The `MONEY_TRANSFER_*` settings: whether the method is offered at all, and the defaults the
//! shop's own `sales.payment_methods.moneytransfer.*` settings fall back to.
//!
//! None of them is a secret. The transfer instructions are shown to every shopper who picks the
//! method, so they hold what a shopper needs to pay (the account holder, the account number, what
//! to put in the transfer title), never a key or a password.

use laravel::config::Section;

/// The method's switch and its default title, description, instructions and position.
#[derive(Clone, Debug, Section)]
pub struct MoneyTransferConfig {
    /// Offer the method at checkout and in the panel at all. Off until set.
    #[env("MONEY_TRANSFER_ENABLED", default = false)]
    pub enabled: bool,
    /// The title checkout shows when the panel sets none for the channel and locale.
    #[env("MONEY_TRANSFER_TITLE", default = "Money Transfer")]
    pub title: String,
    /// The description checkout shows when the panel sets none.
    #[env("MONEY_TRANSFER_DESCRIPTION", default = "Money Transfer")]
    pub description: String,
    /// The transfer instructions (Bagisto's "mailing address" field) when the panel sets none for
    /// the channel: shown at checkout's confirmation, with the order and in its e-mails.
    #[env("MONEY_TRANSFER_MAILING_ADDRESS")]
    pub mailing_address: Option<String>,
    /// The method's position among the checkout's methods when the panel sets none.
    #[env("MONEY_TRANSFER_SORT", default = 8)]
    pub sort: i64,
}

impl MoneyTransferConfig {
    /// The current application's settings.
    pub fn current() -> Self {
        laravel::config().section::<Self>().clone()
    }

    /// The default instructions, when they are set to something other than blanks.
    pub fn default_instructions(&self) -> Option<&str> {
        self.mailing_address
            .as_deref()
            .map(str::trim)
            .filter(|instructions| !instructions.is_empty())
    }
}
