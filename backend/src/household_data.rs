use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, patch, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    Api, ApiError, Database, authenticated_user,
    database::{Statement, sql_bool, statement},
    private_json,
};

pub(crate) fn routes() -> Router<Api> {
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

async fn household_user(api: &Api, headers: &HeaderMap, household: i64) -> Result<Uuid, ApiError> {
    let user = authenticated_user(api, headers).await?;
    if api.database.partner_id(user, household).await?.is_none() {
        return Err(ApiError::HouseholdNotFound);
    }
    Ok(user)
}

#[derive(Deserialize, Serialize)]
struct Invoice {
    id: i64,
    couple_id: i64,
    month: u32,
    year: i32,
    #[serde(deserialize_with = "sql_bool")]
    active: bool,
    #[serde(deserialize_with = "sql_bool")]
    is_paid: bool,
    created_at: String,
    updated_at: String,
}

#[derive(Deserialize, Serialize)]
struct InvoiceWithBalance {
    #[serde(flatten)]
    invoice: Invoice,
    balance: i64,
}

async fn invoice(database: &Database, household: i64, invoice: i64) -> Result<Invoice, ApiError> {
    let invoices = database
        .query(statement(
            "SELECT id, couple_id, month, year, active, is_paid, created_at, updated_at
             FROM monthly_invoices WHERE couple_id = ?1 AND id = ?2",
            [json!(household), json!(invoice)],
        ))
        .await?;
    invoices
        .into_iter()
        .next()
        .ok_or(ApiError::ResourceNotFound)
}

async fn active_invoice(
    State(api): State<Api>,
    Path(household): Path<i64>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    household_user(&api, &headers, household).await?;
    // The schema allows one active invoice per household.
    let invoices: Vec<Invoice> = api
        .database
        .query(statement(
            "SELECT id, couple_id, month, year, active, is_paid, created_at, updated_at
             FROM monthly_invoices WHERE couple_id = ?1 AND active = 1",
            [json!(household)],
        ))
        .await?;
    Ok(private_json(invoices.into_iter().next()))
}

async fn invoices(
    State(api): State<Api>,
    Path(household): Path<i64>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let user = household_user(&api, &headers, household).await?;
    let invoices: Vec<InvoiceWithBalance> = api
        .database
        .query(statement(
            "SELECT i.id, i.couple_id, i.month, i.year, i.active, i.is_paid, i.created_at,
               i.updated_at,
               coalesce(sum(iif(p.owner_id = ?2, p.amount, -p.amount)), 0) AS balance
             FROM monthly_invoices i
             LEFT JOIN payments p ON p.monthly_invoice_id = i.id AND p.deleted_at IS NULL
             WHERE i.couple_id = ?1 GROUP BY i.id ORDER BY i.id",
            [json!(household), json!(user)],
        ))
        .await?;
    Ok(private_json(invoices))
}

async fn payments(
    State(api): State<Api>,
    Path((household, invoice_id)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    household_user(&api, &headers, household).await?;
    invoice(&api.database, household, invoice_id).await?;
    let payments: Vec<Value> = api
        .database
        .query(statement(
            "SELECT id, monthly_invoice_id, amount, item, memo, owner_id, created_at, updated_at,
               deleted_at
             FROM payments WHERE monthly_invoice_id = ?1 AND deleted_at IS NULL ORDER BY id",
            [json!(invoice_id)],
        ))
        .await?;
    Ok(private_json(payments))
}

async fn invoice_balance(
    State(api): State<Api>,
    Path((household, invoice_id)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let user = household_user(&api, &headers, household).await?;
    invoice(&api.database, household, invoice_id).await?;
    let balances: Vec<Value> = api
        .database
        .query(statement(
            "SELECT coalesce(sum(iif(owner_id = ?2, amount, -amount)), 0) AS balance
             FROM payments WHERE monthly_invoice_id = ?1 AND deleted_at IS NULL",
            [json!(invoice_id), json!(user)],
        ))
        .await?;
    Ok(private_json(balances.into_iter().next()))
}

#[derive(Deserialize)]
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
    State(api): State<Api>,
    Path(household): Path<i64>,
    headers: HeaderMap,
    Json(payment): Json<PaymentInput>,
) -> Result<StatusCode, ApiError> {
    let user = household_user(&api, &headers, household).await?;
    payment.validate()?;
    if payment.amount == 0 {
        return Err(ApiError::InvalidData);
    }
    // One statement finds the active invoice and adds to it, so a month close cannot come between.
    let added: Vec<Value> = api
        .database
        .query(statement(
            "INSERT INTO payments (monthly_invoice_id, owner_id, item, amount, memo)
             SELECT id, ?2, ?3, ?4, ?5 FROM monthly_invoices WHERE couple_id = ?1 AND active = 1
             RETURNING id",
            [
                json!(household),
                json!(user),
                json!(payment.item),
                json!(payment.amount),
                json!(payment.memo),
            ],
        ))
        .await?;
    if added.is_empty() {
        return Err(ApiError::Conflict);
    }
    Ok(StatusCode::CREATED)
}

async fn change_one(api: &Api, change: Statement) -> Result<StatusCode, ApiError> {
    let changed: Vec<Value> = api.database.query(change).await?;
    if changed.is_empty() {
        return Err(ApiError::ResourceNotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn update_payment(
    State(api): State<Api>,
    Path((household, payment)): Path<(i64, i64)>,
    headers: HeaderMap,
    Json(change): Json<PaymentInput>,
) -> Result<StatusCode, ApiError> {
    change.validate()?;
    let user = household_user(&api, &headers, household).await?;
    let update = statement(
        "UPDATE payments SET item = ?4, amount = ?5, memo = ?6,
           updated_at = strftime('%Y-%m-%dT%H:%M:%f', 'now')
         WHERE id = ?2 AND owner_id = ?3 AND deleted_at IS NULL
           AND monthly_invoice_id IN (SELECT id FROM monthly_invoices WHERE couple_id = ?1)
         RETURNING id",
        [
            json!(household),
            json!(payment),
            json!(user),
            json!(change.item),
            json!(change.amount),
            json!(change.memo),
        ],
    );
    change_one(&api, update).await
}

async fn delete_payment(
    State(api): State<Api>,
    Path((household, payment)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let user = household_user(&api, &headers, household).await?;
    let delete = statement(
        "UPDATE payments SET deleted_at = strftime('%Y-%m-%dT%H:%M:%f', 'now')
         WHERE id = ?2 AND owner_id = ?3 AND deleted_at IS NULL
           AND monthly_invoice_id IN (SELECT id FROM monthly_invoices WHERE couple_id = ?1)
         RETURNING id",
        [json!(household), json!(payment), json!(user)],
    );
    change_one(&api, delete).await
}

async fn close_month(
    State(api): State<Api>,
    Path((household, invoice_id)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    household_user(&api, &headers, household).await?;
    // If another request closes the month first, the second pass returns the invoice it created.
    for _ in 0..2 {
        let prior = invoice(&api.database, household, invoice_id).await?;
        let (year, month) = match prior.month {
            12 => (prior.year + 1, 1),
            month => (prior.year, month + 1),
        };
        let successor: Option<Invoice> = api
            .database
            .query(statement(
                "SELECT id, couple_id, month, year, active, is_paid, created_at, updated_at
                 FROM monthly_invoices WHERE couple_id = ?1 AND year = ?2 AND month = ?3",
                [json!(household), json!(year), json!(month)],
            ))
            .await?
            .into_iter()
            .next();
        match successor {
            Some(successor) if !prior.active && prior.is_paid && successor.active => {
                return Ok(private_json(successor));
            }
            None if prior.active => {}
            _ => return Err(ApiError::Conflict),
        }
        let statements = close_statements(household, invoice_id, year, month);
        let results = api.database.batch(statements).await?;
        if let Some(created) = results.into_iter().nth(1).and_then(|mut rows| rows.pop()) {
            let created: Invoice =
                serde_json::from_value(created).map_err(|_| ApiError::Upstream)?;
            return Ok(private_json(created));
        }
    }
    Err(ApiError::Conflict)
}

/// Closes the invoice, creates the next one and adds the recurring payments. The batch runs in one
/// transaction, and does nothing if the month was closed after the caller looked.
fn close_statements(household: i64, invoice: i64, year: i32, month: u32) -> Vec<Statement> {
    let add_recurring = |rent: i64, item: &str, amount: i64, memo: &str| {
        // The payments of a new invoice are the ones added here, one for each item.
        statement(
            "INSERT INTO payments
               (monthly_invoice_id, item, amount, memo, owner_id, created_at, updated_at)
             SELECT i.id, ?5, ?6, ?7,
               iif((r.rent_payer_member = 1) = ?4, c.user1_id, c.user2_id), ?8, ?8
             FROM monthly_invoices i
             JOIN couples c ON c.id = i.couple_id
             JOIN recurring_payment_owners r ON r.couple_id = c.id
             WHERE i.couple_id = ?1 AND i.year = ?2 AND i.month = ?3 AND i.active = 1
               AND NOT EXISTS (
                 SELECT 1 FROM payments p WHERE p.monthly_invoice_id = i.id AND p.item = ?5
               )",
            [
                json!(household),
                json!(year),
                json!(month),
                json!(rent),
                json!(item),
                json!(amount),
                json!(memo),
                json!(format!("{year:04}-{month:02}-01T00:00:00")),
            ],
        )
    };
    vec![
        statement(
            "UPDATE monthly_invoices SET active = 0, is_paid = 1,
               updated_at = strftime('%Y-%m-%dT%H:%M:%f', 'now')
             WHERE couple_id = ?1 AND id = ?2 AND active = 1",
            [json!(household), json!(invoice)],
        ),
        statement(
            "INSERT INTO monthly_invoices (couple_id, year, month, active, is_paid)
             SELECT ?1, ?2, ?3, 1, 0
             WHERE NOT EXISTS (
               SELECT 1 FROM monthly_invoices
               WHERE couple_id = ?1 AND (active = 1 OR (year = ?2 AND month = ?3))
             )
             RETURNING id, couple_id, month, year, active, is_paid, created_at, updated_at",
            [json!(household), json!(year), json!(month)],
        ),
        add_recurring(0, "ガソリン", 2000, "自動追加"),
        add_recurring(
            1,
            "家賃",
            26809,
            "自動追加 (68450+170-15000)/2 \n 振り込み手数料：170 家賃手当：15,000",
        ),
    ]
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum BillingCycle {
    Monthly,
    Yearly,
}

#[derive(Deserialize)]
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
    user_id: Uuid,
    service_name: String,
    monthly_amount: i64,
    billing_cycle: BillingCycle,
    next_billing_date: String,
    created_at: String,
    #[serde(deserialize_with = "sql_bool")]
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

async fn subscriptions(
    State(api): State<Api>,
    Path(household): Path<i64>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let user = household_user(&api, &headers, household).await?;
    let rows: Vec<Subscription> = api
        .database
        .query(statement(
            "SELECT id, couple_id, user_id, service_name, monthly_amount, billing_cycle,
               next_billing_date, created_at, is_active
             FROM couple_subscriptions WHERE couple_id = ?1 AND is_active = 1
             ORDER BY created_at DESC, id DESC",
            [json!(household)],
        ))
        .await?;
    let (mut my_amount, mut partner_amount) = (0_i64, 0_i64);
    for subscription in &rows {
        let total = if subscription.user_id == user {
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
    State(api): State<Api>,
    Path(household): Path<i64>,
    headers: HeaderMap,
    Json(subscription): Json<SubscriptionInput>,
) -> Result<StatusCode, ApiError> {
    let user = household_user(&api, &headers, household).await?;
    subscription.validate()?;
    let _: Vec<Value> = api
        .database
        .query(statement(
            "INSERT INTO couple_subscriptions
               (couple_id, user_id, service_name, monthly_amount, billing_cycle, next_billing_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            [
                json!(household),
                json!(user),
                json!(subscription.service_name),
                json!(subscription.monthly_amount),
                json!(subscription.billing_cycle),
                json!(subscription.next_billing_date),
            ],
        ))
        .await?;
    Ok(StatusCode::CREATED)
}

async fn update_subscription(
    State(api): State<Api>,
    Path((household, subscription)): Path<(i64, i64)>,
    headers: HeaderMap,
    Json(change): Json<SubscriptionInput>,
) -> Result<StatusCode, ApiError> {
    change.validate()?;
    let user = household_user(&api, &headers, household).await?;
    let update = statement(
        "UPDATE couple_subscriptions SET service_name = ?4, monthly_amount = ?5,
           billing_cycle = ?6, next_billing_date = ?7
         WHERE couple_id = ?1 AND id = ?2 AND user_id = ?3 AND is_active = 1 RETURNING id",
        [
            json!(household),
            json!(subscription),
            json!(user),
            json!(change.service_name),
            json!(change.monthly_amount),
            json!(change.billing_cycle),
            json!(change.next_billing_date),
        ],
    );
    change_one(&api, update).await
}

async fn delete_subscription(
    State(api): State<Api>,
    Path((household, subscription)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let user = household_user(&api, &headers, household).await?;
    let delete = statement(
        "UPDATE couple_subscriptions SET is_active = 0
         WHERE couple_id = ?1 AND id = ?2 AND user_id = ?3 AND is_active = 1 RETURNING id",
        [json!(household), json!(subscription), json!(user)],
    );
    change_one(&api, delete).await
}
