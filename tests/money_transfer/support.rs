//! The storefront the tests shop in: the core and this plugin only, on PostgreSQL, products
//! created through the admin catalog, guests who check out through the storefront's API, and an
//! admin who places orders in the panel. The core ships no payment method; where a test needs a
//! second one, [`OtherMethodProvider`] registers a test-only offline method next to the plugin.

use std::sync::{Arc, Mutex};

use laravel::Application;
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use rusty_register::checkout::cart::Cart as CheckoutCart;
use rusty_register::http::auth;
use rusty_register::models::checkout::Cart;
use rusty_register::models::core::CoreConfig;
use rusty_register::models::customer::{Customer, CustomerAddress};
use rusty_register::models::product::{Product, ProductDownloadableLink, ProductDownloadableLinkTranslation};
use rusty_register::models::sales::{Invoice, Order, OrderTransaction};
use rusty_register::models::user::Admin;
use rusty_register::payment::gateways::{self, Gateway, GatewayFuture, Listing};
use rusty_register::support::{core, routes};
use rusty_register_money_transfer::MoneyTransferServiceProvider;
use serde_json::{Value, json};

/// The instructions the enabled storefront shows.
pub const INSTRUCTIONS: &str = "Test Shop Ltd, account PL00 0000 0000 0000 0000 0000 0000, title: your order number";

/// A storefront with `envs` set.
pub fn storefront(envs: &[(&str, &str)]) -> Application {
    rusty_register::testing::configure()
        .with_providers(|providers| {
            providers.add(MoneyTransferServiceProvider);
        })
        .with_envs(
            envs.iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
        )
        .create()
}

/// The code of the test-only method [`OtherMethodProvider`] registers.
pub const OTHER: &str = "testoffline";

/// A second offline method, registered only in the tests, so they can check the plugin next to
/// another method without depending on another plugin: always available for a cart, confirmed at
/// the storefront's success page, and declared offline like the plugin's own.
pub struct OtherMethodProvider;

impl ServiceProvider for OtherMethodProvider {
    fn register(&self, app: &mut Registrar) {
        gateways::register(app, Arc::new(OtherMethod));
    }

    async fn boot(&self, _: &Container) -> laravel::Result<()> {
        rusty_register::support::core::config::set(
            &format!("payment_methods.{OTHER}"),
            json!({ "title": "Test offline", "offline": true }),
        );

        Ok(())
    }
}

struct OtherMethod;

impl Gateway for OtherMethod {
    fn code(&self) -> &str {
        OTHER
    }

    fn is_available<'a>(&'a self, cart: &'a CheckoutCart) -> GatewayFuture<'a, bool> {
        Box::pin(async move { Ok(cart.get_cart().await?.is_some()) })
    }

    fn listing(&self) -> GatewayFuture<'_, Listing> {
        Box::pin(async move {
            Ok(Listing {
                title: "Test offline".into(),
                description: "A method of the tests".into(),
                image: String::new(),
                sort: 1,
            })
        })
    }

    fn checkout_redirect<'a>(&'a self, _: &'a Order) -> GatewayFuture<'a, String> {
        Box::pin(async move { routes::url("shop.checkout.onepage.success", Vec::new()) })
    }
}

/// A storefront with `envs` set and the test-only [`OtherMethodProvider`] beside the plugin.
pub fn storefront_with_other(envs: &[(&str, &str)]) -> Application {
    rusty_register::testing::configure()
        .with_providers(|providers| {
            providers.add(MoneyTransferServiceProvider);
            providers.add(OtherMethodProvider);
        })
        .with_envs(
            envs.iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
        )
        .create()
}

/// Installed, with no `MONEY_TRANSFER_*` setting at all.
pub fn installed() -> Application {
    storefront(&[])
}

/// Enabled, with default transfer instructions.
pub fn enabled() -> Application {
    storefront(&[
        ("MONEY_TRANSFER_ENABLED", "true"),
        ("MONEY_TRANSFER_TITLE", "Bank transfer"),
        ("MONEY_TRANSFER_MAILING_ADDRESS", INSTRUCTIONS),
    ])
}

/// Enabled without any transfer instructions.
pub fn without_instructions() -> Application {
    storefront(&[("MONEY_TRANSFER_ENABLED", "true")])
}

/// Enabled like [`enabled`], beside the test-only method.
pub fn enabled_with_other() -> Application {
    storefront_with_other(&[
        ("MONEY_TRANSFER_ENABLED", "true"),
        ("MONEY_TRANSFER_TITLE", "Bank transfer"),
        ("MONEY_TRANSFER_MAILING_ADDRESS", INSTRUCTIONS),
    ])
}

/// Disabled like [`disabled`], beside the test-only method.
pub fn disabled_with_other() -> Application {
    storefront_with_other(&[
        ("MONEY_TRANSFER_ENABLED", "false"),
        ("MONEY_TRANSFER_MAILING_ADDRESS", INSTRUCTIONS),
    ])
}

/// Explicitly disabled, though the instructions are set.
pub fn disabled() -> Application {
    storefront(&[
        ("MONEY_TRANSFER_ENABLED", "false"),
        ("MONEY_TRANSFER_MAILING_ADDRESS", INSTRUCTIONS),
    ])
}

/// Stores the settings for the current channel and locale, as the panel's configuration does.
pub async fn set_config(settings: &[(&str, &str)]) -> laravel::Result<()> {
    let current = core::load().await?;
    let channel = current.current_channel_code().unwrap_or("default").to_owned();
    let locale = current
        .current_locale()
        .map(|locale| locale.code.clone())
        .unwrap_or_else(|| "en".into());

    for (code, value) in settings {
        CoreConfig::query().filter(CoreConfig::code.eq(*code)).delete().await?;
        create!(CoreConfig {
            code: *code,
            value: (*value).to_owned(),
            channel_code: Some(channel.clone()),
            locale_code: Some(locale.clone()),
        })
        .await?;
    }

    core::refresh().await?;

    Ok(())
}

pub fn admin_session(admin: &Admin) -> Value {
    json!({ auth::admin::SESSION_KEY: admin.id })
}

pub fn url(name: &str) -> String {
    routes::url(name, Vec::new()).expect("the route exists")
}

pub fn url_with(name: &str, id: u32) -> String {
    routes::url(name, vec![id.into()]).expect("the route exists")
}

/// A product of `type` (`simple`, `virtual` or `downloadable`), created and filled in by an
/// admin through the catalog's endpoints; a downloadable one gets one link.
pub async fn product(app: &Application, r#type: &str, price: &str) -> laravel::Result<Product> {
    let admin = Admin::factory().create().await?;
    let session = admin_session(&admin);
    let sku = format!("moneytransfer-{type}-{}", laravel::str::uuid().simple());

    app.post(url("admin.catalog.products.store"))
        .with_session(session.clone())
        .header("accept", "application/json")
        .json(json!({ "type": r#type, "attribute_family_id": 1, "sku": sku }))
        .await
        .assert_successful();

    let product = Product::query()
        .filter(Product::sku.eq(sku.as_str()))
        .first()
        .await?
        .expect("the product is created");

    let mut data = json!({
        "sku": sku,
        "url_key": sku,
        "name": format!("Money transfer {type} product"),
        "short_description": "A product for money transfer tests.",
        "description": "A product for money transfer tests.",
        "price": price,
        "channel": "default",
        "locale": "en",
        "status": 1,
        "visible_individually": 1,
        "new": 0,
        "featured": 0,
        "guest_checkout": 1,
    });
    match r#type {
        "simple" => {
            data["weight"] = json!(1);
            data["inventories"] = json!({ "1": 100 });
        }
        "virtual" => data["inventories"] = json!({ "1": 100 }),
        _ => {}
    }

    app.put(url_with("admin.catalog.products.update", product.id))
        .with_session(session)
        .json(data)
        .await
        .assert_redirect();

    if r#type == "downloadable" {
        let link = create!(ProductDownloadableLink {
            product_id: product.id,
            price: "0".parse::<laravel::numeric::Decimal>()?,
            r#type: "url",
            url: "https://example.test/manual.pdf".to_owned(),
            sort_order: 0,
            downloads: 0,
        })
        .await?;

        create!(ProductDownloadableLinkTranslation {
            product_downloadable_link_id: link.id,
            locale: "en".to_owned(),
            title: "Manual".to_owned(),
        })
        .await?;
    }

    Product::find_or_fail(product.id).await
}

/// The ids of the product's download links.
pub async fn link_ids(product: &Product) -> laravel::Result<Vec<u32>> {
    Ok(ProductDownloadableLink::query()
        .filter(ProductDownloadableLink::product_id.eq(product.id))
        .get()
        .await?
        .iter()
        .map(|link| link.id)
        .collect())
}

/// A guest shopping in one browser session.
pub struct Shopper<'a> {
    app: &'a Application,
    session: Mutex<Option<String>>,
    /// The session the first request starts with: a signed in customer's.
    initial: Option<Value>,
    /// The token of the buy now cart checkout works on, sent with every checkout request.
    buy_now: Mutex<Option<String>>,
}

impl<'a> Shopper<'a> {
    pub fn new(app: &'a Application) -> Self {
        Self {
            app,
            session: Mutex::new(None),
            initial: None,
            buy_now: Mutex::new(None),
        }
    }

    /// A customer signed in to the storefront.
    pub fn signed_in(app: &'a Application, customer: &Customer) -> Self {
        Self {
            app,
            session: Mutex::new(None),
            initial: Some(json!({ auth::customer::SESSION_KEY: customer.id })),
            buy_now: Mutex::new(None),
        }
    }

    fn cookie_name(&self) -> String {
        self.app.config().session.cookie.clone()
    }

    fn keep(&self, response: TestResponse) -> TestResponse {
        if let Some(session) = response.cookie(&self.cookie_name()) {
            *self.session.lock().unwrap() = Some(session);
        }
        response
    }

    fn with_session(&self, request: TestRequest) -> TestRequest {
        match (self.session.lock().unwrap().clone(), &self.initial) {
            (Some(session), _) => request.cookie(&self.cookie_name(), session),
            (None, Some(initial)) => request.with_session(initial.clone()),
            (None, None) => request,
        }
    }

    pub async fn get(&self, url: &str) -> TestResponse {
        let request = self.with_session(self.app.get(url));
        self.keep(request.await)
    }

    pub async fn post_json(&self, url: &str, mut body: Value) -> TestResponse {
        if let (Some(token), Value::Object(fields)) = (self.buy_now.lock().unwrap().clone(), &mut body) {
            fields.entry("buy_now").or_insert(Value::String(token));
        }

        let request = self.with_session(self.app.post(url).header("accept", "application/json").json(body));
        self.keep(request.await)
    }

    /// Adds the product to the basket, or buys it now.
    pub async fn add(&self, product: &Product, buy_now: bool) -> laravel::Result<TestResponse> {
        let mut body = json!({ "product_id": product.id, "quantity": 1, "is_buy_now": i32::from(buy_now) });

        if product.r#type == "downloadable" {
            body["links"] = json!(link_ids(product).await?);
        }

        let response = self.post_json(&url("shop.api.checkout.cart.store"), body).await;

        if buy_now {
            // Checkout works on the buy now cart the token in its redirect names.
            let json = response.json();
            let redirect = json["redirect"]
                .as_str()
                .or(json["data"]["redirect"].as_str())
                .unwrap_or_default();
            let token = redirect
                .split_once("buy_now=")
                .map(|(_, token)| routes::urldecode(token.split('&').next().unwrap_or_default()));
            assert!(token.is_some(), "a buy now cart has a token: {json}");
            *self.buy_now.lock().unwrap() = token;
        }

        Ok(response)
    }

    /// The cart up to the payment step; the codes checkout lists.
    pub async fn prepare(&self, product: &Product) -> laravel::Result<Vec<String>> {
        self.add(product, false).await?.assert_ok();

        self.to_payment(product).await
    }

    /// The address and, for a product that ships, free shipping; the codes checkout lists.
    pub async fn to_payment(&self, product: &Product) -> laravel::Result<Vec<String>> {
        let address = json!({
            "first_name": "Jan",
            "last_name": "Testowy",
            "email": "shopper@example.test",
            "address": ["ul. Testowa 1"],
            "city": "Warszawa",
            "postcode": "00-001",
            "phone": "500600700",
            "country": "PL",
            "state": "MZ",
        });
        let mut billing = address.clone();
        billing["use_for_shipping"] = json!(true);

        let addresses = self
            .post_json(
                &url("shop.checkout.onepage.addresses.store"),
                json!({ "billing": billing, "shipping": address }),
            )
            .await;
        addresses.assert_ok();

        let methods = if product.r#type == "simple" {
            let methods = self
                .post_json(
                    &url("shop.checkout.onepage.shipping_methods.store"),
                    json!({ "shipping_method": "free_free" }),
                )
                .await;
            methods.assert_ok();
            methods.json()["payment_methods"].clone()
        } else {
            // A cart that does not ship goes straight to its payment methods.
            addresses.json()["data"]["payment_methods"].clone()
        };

        Ok(codes(&methods))
    }

    pub async fn choose(&self, method: &str) -> TestResponse {
        self.post_json(
            &url("shop.checkout.onepage.payment_methods.store"),
            json!({ "payment": { "method": method } }),
        )
        .await
    }

    /// The cart up to the chosen method; the codes checkout listed.
    pub async fn checkout_with(&self, product: &Product, method: &str) -> laravel::Result<Vec<String>> {
        let listed = self.prepare(product).await?;
        self.choose(method).await.assert_ok();

        Ok(listed)
    }

    /// Places the order; checkout's answer.
    pub async fn submit(&self) -> TestResponse {
        self.post_json(&url("shop.checkout.onepage.orders.store"), json!({}))
            .await
    }

    /// Places the order; where checkout sends the shopper.
    pub async fn place_order(&self) -> String {
        let response = self.submit().await;
        response.assert_ok();

        response.json()["data"]["redirect_url"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }
}

/// The method codes of a list of payment methods.
pub fn codes(methods: &Value) -> Vec<String> {
    methods
        .as_array()
        .map(|methods| {
            methods
                .iter()
                .filter_map(|method| method["method"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

pub async fn orders() -> laravel::Result<Vec<Order>> {
    Order::query().order_by(Order::id).get().await
}

pub async fn invoices_of(order: &Order) -> laravel::Result<Vec<Invoice>> {
    Invoice::query().filter(Invoice::order_id.eq(order.id)).get().await
}

pub async fn transactions_of(order: &Order) -> laravel::Result<Vec<OrderTransaction>> {
    OrderTransaction::query()
        .filter(OrderTransaction::order_id.eq(order.id))
        .get()
        .await
}

/// The order's payment method code.
pub async fn method_of(order: &Order) -> laravel::Result<Option<String>> {
    Ok(order.payment().first().await?.map(|payment| payment.method))
}

/// A customer with a saved address and an empty admin cart for them, as the panel's order
/// creation starts.
pub async fn admin_cart() -> laravel::Result<(Customer, Cart)> {
    let customer = Customer::factory().create().await?;

    create!(CustomerAddress::factory() {
        customer_id: customer.id,
        address_type: CustomerAddress::ADDRESS_TYPE,
    })
    .await?;

    let cart = create!(Cart::factory() {
        customer_id: customer.id,
        customer_first_name: customer.first_name.clone(),
        customer_last_name: customer.last_name.clone(),
        customer_email: customer.email.clone(),
        is_guest: false,
        is_active: false,
        items_count: None,
    })
    .await?;

    Ok((customer, cart))
}

/// The admin cart up to the payment step; the codes the panel lists.
pub async fn admin_cart_to_payment(
    app: &Application,
    session: &Value,
    customer: &Customer,
    cart: &Cart,
    product: &Product,
) -> laravel::Result<Vec<String>> {
    app.post(url_with("admin.sales.cart.items.store", cart.id))
        .with_session(session.clone())
        .header("accept", "application/json")
        .json(json!({ "product_id": product.id, "quantity": 1 }))
        .await
        .assert_ok();

    let address = create!(CustomerAddress::factory() { customer_id: customer.id }).await?;
    let mut billing = serde_json::to_value(&address)?;
    billing["address"] = json!(["ul. Panelowa 2"]);
    billing["use_for_shipping"] = json!(true);

    app.post(url_with("admin.sales.cart.addresses.store", cart.id))
        .with_session(session.clone())
        .header("accept", "application/json")
        .json(json!({ "billing": billing }))
        .await
        .assert_ok();

    let methods = app
        .post(url_with("admin.sales.cart.shipping_methods.store", cart.id))
        .with_session(session.clone())
        .header("accept", "application/json")
        .json(json!({ "shipping_method": "free_free" }))
        .await;
    methods.assert_ok();

    Ok(codes(&methods.json()["payment_methods"]))
}

/// The props of an Inertia page response.
pub fn page_props(response: &TestResponse) -> Value {
    let text = response.text();

    if let Ok(page) = serde_json::from_str::<Value>(&text) {
        return page["props"].clone();
    }

    let start = text
        .find("<script data-page=\"app\" type=\"application/json\">")
        .expect("an Inertia page");
    let json = &text[start..];
    let json = &json[json.find('>').unwrap() + 1..];
    let json = &json[..json.find("</script>").unwrap()];

    serde_json::from_str::<Value>(json).expect("the page's JSON")["props"].clone()
}
