# rusty-register-money-transfer

Manual money transfer (bank transfer) payments for [Rusty Register](https://github.com/cieplik206/rusty-register),
as a standalone plugin. It provides the checkout method `moneytransfer`, which used to be built into
the core.

The method is **offline**. The shopper places the order, lands on the storefront's own order
confirmation, and sees the shop's transfer instructions there, with the order and in its e-mails.
The plugin never calls a payment operator and never marks an order paid. The shop checks its bank
account and confirms the payment in the panel.

- Same method code as before (`moneytransfer`), so existing orders, carts, reports and stored
  settings keep working.
- Off by default. Checkout lists the method only when you switch it on **and** transfer
  instructions are configured. Both are checked before the method is shown, and again when the
  shopper picks it.
- The panel keeps Bagisto's settings for the method: title, description, logo, sort order, mailing
  address (the transfer instructions), and the optional invoice at placement.
- Admins can place a customer's order paid by money transfer from the panel.
- The panel's order screen gets a "Money transfer" block with the transfer title (the order
  number), the amount due, the instructions, and whether a paid invoice records the transfer.
- No database migration is needed. The method stores nothing of its own.

## Requirements

- Rust 1.100 or newer (edition 2024).
- A storefront built on `rusty-register` (Git, branch `main`) and `laravel-rust` 0.3, on PostgreSQL.
- A core that supports offline gateways (see [Core support](#core-support)).

## Installation

Add the plugin next to the core in your shop's `Cargo.toml`:

```toml
[dependencies]
rusty-register = { git = "https://github.com/cieplik206/rusty-register.git", branch = "main" }
rusty-register-money-transfer = { git = "https://github.com/cieplik206/rusty-register-money-transfer.git", branch = "main" }
```

Register its service provider after the core's, in `src/app.rs`:

```rust
use laravel::Application;

Application::configure().with_providers(|providers| {
    providers.add(rusty_register::RustyRegisterServiceProvider);
    providers.add(rusty_register_money_transfer::MoneyTransferServiceProvider);
});
```

The plugin ships no migration. Running your usual migration step is enough, and it adds nothing for
this plugin:

```bash
cargo run -- migrate --force
```

Its image is embedded in the binary and served at
`/vendor/moneytransfer/images/money-transfer.png`, and its settings section and labels are embedded
too, so there is nothing to publish.

## Configuration

Copy [`examples/money-transfer.env.example`](examples/money-transfer.env.example) into your `.env`
and adjust it:

```dotenv
MONEY_TRANSFER_ENABLED=true
MONEY_TRANSFER_TITLE="Bank transfer"
MONEY_TRANSFER_DESCRIPTION="Pay by bank transfer. We ship once the money arrives."
MONEY_TRANSFER_MAILING_ADDRESS="Example Shop Ltd, IBAN XX00 0000 0000 0000 0000 0000, transfer title: your order number"
MONEY_TRANSFER_SORT=8
```

| Variable | Default | Meaning |
| --- | --- | --- |
| `MONEY_TRANSFER_ENABLED` | `false` | Offer the method at checkout and in the panel at all. |
| `MONEY_TRANSFER_TITLE` | `Money Transfer` | Default title. |
| `MONEY_TRANSFER_DESCRIPTION` | `Money Transfer` | Default description. |
| `MONEY_TRANSFER_MAILING_ADDRESS` | unset | Default transfer instructions (Bagisto's "mailing address" field). |
| `MONEY_TRANSFER_SORT` | `8` | Default position among the checkout's methods. |

None of these values is a secret. The instructions are shown to every shopper who picks the method,
so they hold what a shopper needs to pay: the account holder, the account number and what to put in
the transfer title. Never put keys or passwords in them.

The environment gives the defaults. What the panel stores under **Configuration → Sales → Payment
Methods → Money Transfer** for a channel (and, for the title and description, a locale) wins over
them. That includes the settings a shop saved before the method moved out of the core. On a
channel, the method is offered when all of these hold:

1. `MONEY_TRANSFER_ENABLED` is on;
2. the channel's **Status** (`active`) is not switched off. Without a stored value it follows
   `MONEY_TRANSFER_ENABLED`;
3. the channel has transfer instructions, from the panel or from `MONEY_TRANSFER_MAILING_ADDRESS`.

Missing or blank instructions keep the method out of checkout and the panel. The plugin logs a
warning, because a manual transfer can't be paid without them.

### The settings section

The plugin brings the panel's settings section itself: **Configuration → Sales → Payment Methods →
Money Transfer** (`sales.payment_methods.moneytransfer` in `config('core')`). The core no longer
declares it. [`resources/config/core.json`](resources/config/core.json) holds Bagisto's definition
unchanged: the fields `active`, `title`, `description`, `image`, `generate_invoice`,
`invoice_status`, `order_status`, `mailing_address` and `sort`, with their validation, dependencies
and channel and locale scopes. Settings are stored in `core_config` under the same codes as before,
so the values a shop already saved keep applying.

At boot the plugin adds the section after the sections `config('core')` already lists. It never
replaces or reorders the others, and a list that already declares the section (an older core, or the
shop's own config) is left as it is, so the section never appears twice. The provider must boot
before anything reads the configuration's fields, which is the case when it is registered with the
other providers.

The labels stay the core's translation keys (`admin::app.configuration.index.sales.payment-methods.*`),
which the core's dictionary translates. Should the core's dictionary lack one of them, the label
becomes the plugin's copy of that line from [`resources/lang/core`](resources/lang/core) (every
locale the core ships) in the application's locale, so the form never shows a bare key.

## How an order goes

1. Checkout lists **Money Transfer** when it is available for the cart, including buy now carts
   and carts that don't ship (virtual and downloadable products).
2. The core places **one** order from the cart. Submitting the same cart again doesn't place a
   second one.
3. The shopper is sent to the storefront's standard success page
   (`/checkout/onepage/success`), which shows the order. No public page of the plugin is involved.
4. The order stays `pending`, with no transaction recorded. The instructions appear in the order's
   details in the customer account, in its PDF and e-mails, and on the panel's order screen.
5. When the money arrives, the shop invoices the order (or marks its invoice paid) and records the
   transaction in the panel, as for any offline payment.

### The invoice at placement

When the channel's **Generate Invoice** (`generate_invoice`) setting is on, the plugin's own
listener invoices each money transfer order once, right after it is placed:

- The invoice is always written as `pending`. A transfer that hasn't arrived is never recorded as
  paid, even if **Set Invoice Status** says `paid`; the plugin logs a warning in that case.
- The order takes the channel's **Set Order Status** (`pending`, `pending_payment` or
  `processing`), or `pending_payment` when none is set.
- An order is invoiced once. The listener locks the order and leaves it alone if it already has an
  invoice.
- **Downloadable products:** an order with a downloadable product gets no invoice at placement.
  Invoicing releases download links, and those must wait for the transfer. Invoice it in the panel
  once the money has arrived.

Orders paid with any other method are never touched.

## Core support

The plugin registers a standard `rusty_register::payment::gateways::Gateway`. In its `boot` it also
sets the method's entry in the core's `config('payment_methods')`, with no `class`:

```json
{
    "code": "moneytransfer",
    "title": "…", "description": "…", "active": false, "sort": 8, "generate_invoice": false,
    "offline": true,
    "instructions_field": "mailing_address",
    "instructions_title": "admin::app.configuration.index.sales.payment-methods.mailing-address",
    "mailing_address": "… only when MONEY_TRANSFER_MAILING_ADDRESS is set"
}
```

It also adds the settings section (see [The settings section](#the-settings-section)) to
`config('core')` when the core doesn't declare it.

A core with offline gateway support reads this entry to:

- flash the order to the session for an `offline` gateway and use the gateway's standard success
  URL, so the success page shows the order;
- offer registered offline gateways in the panel's order creation, after `is_available`;
- show the instructions under the field and title the entry names;
- fall back to these values in `core()->getConfigData('sales.payment_methods.moneytransfer.*')`
  when the shop stores nothing for the channel.

Upgrade the core and this plugin together. An older core can mark the invoice paid before the transfer arrives and does not support the plugin's confirmation page.

## Development

The tests need a PostgreSQL server whose user may create databases. Each test runs on its own copy
of the database:

```bash
export TEST_DATABASE_URL=postgres://postgres@127.0.0.1:5432/money_transfer_testing
```

```bash
cargo fmt --check
```

```bash
cargo clippy --locked --all-targets -- -D warnings
```

```bash
cargo test --locked
```

The default test run includes the offline gateway contract and the plugin's admin configuration.

To check an installation outside this repository (a fresh host with only the core and this plugin,
an empty database, migrations, the core's seeders, the settings section and a purchase):

```bash
DATABASE_URL=postgres://postgres@127.0.0.1:5432/money_transfer_host tools/install-check.sh
```

Add `CORE_PATH=../rusty-register` to install against a local checkout of the core.

## License

MIT, see [LICENSE](LICENSE).

The plugin is derived from Bagisto's `Webkul\Payment\Payment\MoneyTransfer` and
`Webkul\Payment\Listeners\GenerateInvoice`, as ported to Rust by Rusty Register.
`public/images/money-transfer.png` is Bagisto's money transfer image. Both are © 2010–2025 Webkul
Software and MIT licensed; see [LICENSE-BAGISTO.md](LICENSE-BAGISTO.md). This project is not
affiliated with or endorsed by Webkul Software.
