use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, Method, StatusCode},
    routing::{get, patch, post},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use url::Url;
use uuid::Uuid;

use crate::{ApiError, Supabase, authenticated_session, private_json};

const INVOICE_FIELDS: &str = "id,couple_id,month,year,active,is_paid,created_at,updated_at";
const PAYMENT_FIELDS: &str =
    "id,monthly_invoice_id,amount,item,memo,owner_id,created_at,updated_at,deleted_at";
const SUBSCRIPTION_FIELDS: &str = "id,couple_id,user_id,service_name,monthly_amount,billing_cycle,next_billing_date,created_at,is_active";

pub(crate) fn routes() -> Router<Supabase> {
    Router::new()
        .route("/v1/household/{household}/invoices", get(invoices))
        .route(
            "/v1/household/{household}/invoices/active",
            get(active_invoice),
        )
        .route(
            "/v1/household/{household}/invoices/{invoice}/close",
            post(close_month),
        )
        .route(
            "/v1/household/{household}/invoices/{invoice}/payments",
            get(payments),
        )
        .route(
            "/v1/household/{household}/invoices/{invoice}/balance",
            get(invoice_balance),
        )
        .route("/v1/household/{household}/payments", post(add_payment))
        .route(
            "/v1/household/{household}/payments/{payment}",
            patch(update_payment).delete(delete_payment),
        )
        .route(
            "/v1/household/{household}/subscriptions",
            get(subscriptions).post(add_subscription),
        )
        .route(
            "/v1/household/{household}/subscriptions/{subscription}",
            patch(update_subscription).delete(delete_subscription),
        )
        .layer(DefaultBodyLimit::max(16_384))
}

async fn household_session<'a>(
    database: &Supabase,
    headers: &'a HeaderMap,
    household: i64,
) -> Result<(&'a str, Uuid), ApiError> {
    let (token, user) = authenticated_session(database, headers).await?;
    if !database.has_household(token, user, household).await? {
        return Err(ApiError::HouseholdNotFound);
    }
    Ok((token, user))
}

fn scoped_invoices(database: &Supabase, household: i64) -> Url {
    let mut url = database.table_url("monthly_invoices");
    url.query_pairs_mut()
        .append_pair("select", INVOICE_FIELDS)
        .append_pair("couple_id", &format!("eq.{household}"));
    url
}

async fn invoice_exists(
    database: &Supabase,
    token: &str,
    household: i64,
    invoice: i64,
) -> Result<(), ApiError> {
    let mut url = scoped_invoices(database, household);
    url.query_pairs_mut()
        .append_pair("id", &format!("eq.{invoice}"));
    let rows: Vec<Value> = database.get_json(url, token, "invoice lookup").await?;
    if rows.is_empty() {
        return Err(ApiError::ResourceNotFound);
    }
    Ok(())
}

async fn all_rows<T: DeserializeOwned>(
    database: &Supabase,
    token: &str,
    url: Url,
    operation: &str,
    order: &str,
) -> Result<Vec<T>, ApiError> {
    const PAGE_SIZE: usize = 500;
    let mut rows = Vec::new();
    loop {
        let mut page = url.clone();
        page.query_pairs_mut()
            .append_pair("limit", &PAGE_SIZE.to_string())
            .append_pair("offset", &rows.len().to_string())
            .append_pair("order", order);
        let batch: Vec<T> = database.get_json(page, token, operation).await?;
        let last_page = batch.len() < PAGE_SIZE;
        rows.extend(batch);
        if last_page {
            return Ok(rows);
        }
    }
}

async fn active_invoice(
    State(database): State<Supabase>,
    Path(household): Path<i64>,
    headers: HeaderMap,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let (token, _) = household_session(&database, &headers, household).await?;
    let mut url = scoped_invoices(&database, household);
    url.query_pairs_mut()
        .append_pair("active", "eq.true")
        .append_pair("limit", "2");
    let rows: Vec<Value> = database.get_json(url, token, "active invoice").await?;
    let mut rows = rows.into_iter();
    let invoice = rows.next();
    if rows.next().is_some() {
        return Err(ApiError::Conflict);
    }
    Ok(private_json(invoice))
}

#[derive(Deserialize)]
struct PaymentBalance {
    monthly_invoice_id: i64,
    owner_id: Option<Uuid>,
    amount: i64,
}

fn signed_amount(payment: &PaymentBalance, user: Uuid) -> i128 {
    let amount = i128::from(payment.amount);
    if payment.owner_id == Some(user) {
        amount
    } else {
        -amount
    }
}

fn invoice_total(amount: i128) -> Result<i64, ApiError> {
    i64::try_from(amount).map_err(|_| ApiError::Upstream)
}

async fn invoices(
    State(database): State<Supabase>,
    Path(household): Path<i64>,
    headers: HeaderMap,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let (token, user) = household_session(&database, &headers, household).await?;
    let rows: Vec<Value> = all_rows(
        &database,
        token,
        scoped_invoices(&database, household),
        "invoice history",
        "id.asc",
    )
    .await?;
    let relation = format!("{}monthly_invoices", database.table_prefix);
    let mut url = database.table_url("payments");
    url.query_pairs_mut()
        .append_pair(
            "select",
            &format!("monthly_invoice_id,owner_id,amount,{relation}!inner(couple_id)"),
        )
        .append_pair(&format!("{relation}.couple_id"), &format!("eq.{household}"))
        .append_pair("deleted_at", "is.null");
    let payments: Vec<PaymentBalance> =
        all_rows(&database, token, url, "invoice balances", "id.asc").await?;
    let mut balances = std::collections::HashMap::<i64, i128>::new();
    for payment in payments {
        let total = balances.entry(payment.monthly_invoice_id).or_default();
        *total += signed_amount(&payment, user);
    }
    let rows = rows
        .into_iter()
        .map(|mut invoice| {
            let id = invoice["id"].as_i64().ok_or(ApiError::Upstream)?;
            invoice["balance"] = json!(invoice_total(
                balances.get(&id).copied().unwrap_or_default()
            )?);
            Ok(invoice)
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(private_json(rows))
}

fn invoice_payments(database: &Supabase, invoice: i64, fields: &str) -> Url {
    let mut url = database.table_url("payments");
    url.query_pairs_mut()
        .append_pair("monthly_invoice_id", &format!("eq.{invoice}"))
        .append_pair("deleted_at", "is.null")
        .append_pair("select", fields);
    url
}

async fn payments(
    State(database): State<Supabase>,
    Path((household, invoice)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let (token, _) = household_session(&database, &headers, household).await?;
    invoice_exists(&database, token, household, invoice).await?;
    let url = invoice_payments(&database, invoice, PAYMENT_FIELDS);
    let rows: Vec<Value> = all_rows(&database, token, url, "invoice payments", "id.asc").await?;
    Ok(private_json(rows))
}

async fn invoice_balance(
    State(database): State<Supabase>,
    Path((household, invoice)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let (token, user) = household_session(&database, &headers, household).await?;
    invoice_exists(&database, token, household, invoice).await?;
    let url = invoice_payments(&database, invoice, "monthly_invoice_id,amount,owner_id");
    let rows: Vec<PaymentBalance> =
        all_rows(&database, token, url, "invoice balance", "id.asc").await?;
    let balance = invoice_total(
        rows.iter()
            .map(|payment| signed_amount(payment, user))
            .sum(),
    )?;
    Ok(private_json(json!({"balance": balance})))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PaymentInput {
    item: String,
    amount: i64,
    memo: Option<String>,
}

impl PaymentInput {
    fn validate(&self) -> Result<(), ApiError> {
        if self.item.is_empty() || !safe_amount(self.amount) {
            return Err(ApiError::InvalidData);
        }
        Ok(())
    }
}

fn safe_amount(amount: i64) -> bool {
    amount.unsigned_abs() <= 9_007_199_254_740_991
}

async fn add_payment(
    State(database): State<Supabase>,
    Path(household): Path<i64>,
    headers: HeaderMap,
    Json(payment): Json<PaymentInput>,
) -> Result<StatusCode, ApiError> {
    let (token, _) = household_session(&database, &headers, household).await?;
    payment.validate()?;
    if payment.amount == 0 {
        return Err(ApiError::InvalidData);
    }
    let url = database.rpc_url("honoka_add_payment");
    let _: Value = database
        .request_json(
            url,
            token,
            "add payment",
            Method::POST,
            Some(json!({
                "p_preview": !database.table_prefix.is_empty(), "p_household": household,
                "p_item": payment.item, "p_amount": payment.amount, "p_memo": payment.memo,
            })),
        )
        .await?;
    Ok(StatusCode::CREATED)
}

#[derive(Deserialize)]
struct PaymentInvoice {
    monthly_invoice_id: Option<i64>,
}

async fn change_payment(
    database: &Supabase,
    headers: &HeaderMap,
    household: i64,
    payment: i64,
    change: Value,
) -> Result<StatusCode, ApiError> {
    let (token, user) = household_session(database, headers, household).await?;
    let mut url = database.table_url("payments");
    url.query_pairs_mut()
        .append_pair("id", &format!("eq.{payment}"))
        .append_pair("owner_id", &format!("eq.{user}"))
        .append_pair("deleted_at", "is.null");
    let mut lookup = url.clone();
    lookup
        .query_pairs_mut()
        .append_pair("select", "monthly_invoice_id");
    let rows: Vec<PaymentInvoice> = database.get_json(lookup, token, "payment lookup").await?;
    let invoice = rows
        .first()
        .and_then(|row| row.monthly_invoice_id)
        .ok_or(ApiError::ResourceNotFound)?;
    invoice_exists(database, token, household, invoice).await?;
    url.query_pairs_mut()
        .append_pair("monthly_invoice_id", &format!("eq.{invoice}"))
        .append_pair("select", "id");
    let changed: Vec<Value> = database
        .request_json(url, token, "update payment", Method::PATCH, Some(change))
        .await?;
    changed_one(changed)
}

async fn update_payment(
    State(database): State<Supabase>,
    Path((household, payment)): Path<(i64, i64)>,
    headers: HeaderMap,
    Json(change): Json<PaymentInput>,
) -> Result<StatusCode, ApiError> {
    change.validate()?;
    change_payment(&database, &headers, household, payment, json!(change)).await
}

async fn delete_payment(
    State(database): State<Supabase>,
    Path((household, payment)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    // PostgreSQL resolves "now" as a timestamp when decoding the patch.
    change_payment(
        &database,
        &headers,
        household,
        payment,
        json!({"deleted_at": "now"}),
    )
    .await
}

fn changed_one(rows: Vec<Value>) -> Result<StatusCode, ApiError> {
    if rows.len() != 1 {
        return Err(ApiError::ResourceNotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn close_month(
    State(database): State<Supabase>,
    Path((household, invoice)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let (token, _) = household_session(&database, &headers, household).await?;
    let url = database.rpc_url("honoka_close_month");
    let invoice: Value = database.request_json(url, token, "close month", Method::POST, Some(json!({
        "p_preview": !database.table_prefix.is_empty(), "p_household": household, "p_invoice": invoice,
    }))).await?;
    Ok(private_json(invoice))
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum BillingCycle {
    Monthly,
    Yearly,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SubscriptionInput {
    service_name: String,
    monthly_amount: i64,
    billing_cycle: BillingCycle,
    next_billing_date: String,
}

impl SubscriptionInput {
    fn validate(&self) -> Result<(), ApiError> {
        if self.service_name.is_empty()
            || !safe_amount(self.monthly_amount)
            || self.next_billing_date.len() != 10
            || self.next_billing_date.parse::<chrono::NaiveDate>().is_err()
        {
            return Err(ApiError::InvalidData);
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
struct Subscription {
    id: i64,
    couple_id: i64,
    user_id: Option<Uuid>,
    service_name: String,
    monthly_amount: i64,
    billing_cycle: BillingCycle,
    next_billing_date: String,
    created_at: String,
    is_active: bool,
}

fn monthly_amount(subscription: &Subscription) -> i64 {
    match subscription.billing_cycle {
        BillingCycle::Monthly => subscription.monthly_amount,
        // Math.round(amount / 12), including negative legacy amounts and ties toward +infinity.
        BillingCycle::Yearly => {
            let amount = subscription.monthly_amount;
            amount.div_euclid(12) + i64::from(amount.rem_euclid(12) >= 6)
        }
    }
}

fn scoped_subscriptions(database: &Supabase, household: i64) -> Url {
    let mut url = database.table_url("couple_subscriptions");
    url.query_pairs_mut()
        .append_pair("couple_id", &format!("eq.{household}"))
        .append_pair("is_active", "eq.true");
    url
}

async fn subscriptions(
    State(database): State<Supabase>,
    Path(household): Path<i64>,
    headers: HeaderMap,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let (token, user) = household_session(&database, &headers, household).await?;
    let mut url = scoped_subscriptions(&database, household);
    url.query_pairs_mut()
        .append_pair("select", SUBSCRIPTION_FIELDS);
    let rows: Vec<Subscription> = all_rows(
        &database,
        token,
        url,
        "subscriptions",
        "created_at.desc,id.desc",
    )
    .await?;
    let (mut my_amount, mut partner_amount) = (0_i64, 0_i64);
    for subscription in &rows {
        let total = if subscription.user_id == Some(user) {
            &mut my_amount
        } else {
            &mut partner_amount
        };
        *total = total
            .checked_add(monthly_amount(subscription))
            .ok_or(ApiError::Upstream)?;
    }
    let total = my_amount
        .checked_add(partner_amount)
        .ok_or(ApiError::Upstream)?;
    Ok(private_json(json!({
        "subscriptions": rows, "myAmount": my_amount, "partnerAmount": partner_amount, "total": total,
    })))
}

async fn add_subscription(
    State(database): State<Supabase>,
    Path(household): Path<i64>,
    headers: HeaderMap,
    Json(subscription): Json<SubscriptionInput>,
) -> Result<StatusCode, ApiError> {
    let (token, user) = household_session(&database, &headers, household).await?;
    subscription.validate()?;
    let mut url = database.table_url("couple_subscriptions");
    url.query_pairs_mut().append_pair("select", "id");
    let mut body = json!(subscription);
    body["couple_id"] = json!(household);
    body["user_id"] = json!(user);
    body["is_active"] = json!(true);
    let _: Vec<Value> = database
        .request_json(url, token, "add subscription", Method::POST, Some(body))
        .await?;
    Ok(StatusCode::CREATED)
}

async fn change_subscription(
    database: &Supabase,
    headers: &HeaderMap,
    household: i64,
    subscription: i64,
    change: Value,
) -> Result<StatusCode, ApiError> {
    let (token, user) = household_session(database, headers, household).await?;
    let mut url = scoped_subscriptions(database, household);
    url.query_pairs_mut()
        .append_pair("id", &format!("eq.{subscription}"))
        .append_pair("user_id", &format!("eq.{user}"))
        .append_pair("select", "id");
    let rows: Vec<Value> = database
        .request_json(
            url,
            token,
            "update subscription",
            Method::PATCH,
            Some(change),
        )
        .await?;
    changed_one(rows)
}

async fn update_subscription(
    State(database): State<Supabase>,
    Path((household, subscription)): Path<(i64, i64)>,
    headers: HeaderMap,
    Json(change): Json<SubscriptionInput>,
) -> Result<StatusCode, ApiError> {
    change.validate()?;
    change_subscription(&database, &headers, household, subscription, json!(change)).await
}

async fn delete_subscription(
    State(database): State<Supabase>,
    Path((household, subscription)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    change_subscription(
        &database,
        &headers,
        household,
        subscription,
        json!({"is_active": false}),
    )
    .await
}
