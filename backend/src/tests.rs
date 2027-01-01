use axum::{
    Json,
    http::{HeaderMap, StatusCode, header},
    routing::post,
};
use reqwest::Method;
use serde_json::{Value, json};

use super::{Api, Auth, Database, PushSender, app, database::statement, parse_web_origin};

const USER: &str = "1e92bc77-49bb-48ae-8de4-065899a16a6c";
const OTHER: &str = "acf7fb56-2f64-4c6c-925d-5a3c7fe7cdbc";
const STRANGER: &str = "57abccfa-506d-43aa-8242-21d4daaf6191";

async fn serve(router: axum::Router) -> reqwest::Url {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{address}/").parse().unwrap()
}

struct TestApi {
    base: reqwest::Url,
    client: reqwest::Client,
    database: Database,
}

impl TestApi {
    /// USER and OTHER share household 27, whose active invoice is 42 (December 2026). Household 99
    /// belongs to STRANGER. The session of each user is their ID.
    async fn start() -> Self {
        let auth = serve(axum::Router::new().route(
            "/v1/accounts:lookup",
            post(|headers: HeaderMap, Json(body): Json<Value>| async move {
                assert_eq!(headers["x-goog-api-key"], "test-api-key");
                let failed = |message: &str| {
                    let body = json!({"error": {"code": 400, "message": message}});
                    (StatusCode::BAD_REQUEST, Json(body))
                };
                match body["idToken"].as_str().unwrap() {
                    user @ (USER | OTHER | STRANGER | "FirebaseGeneratedId") => {
                        (StatusCode::OK, Json(json!({"users": [{"localId": user}]})))
                    }
                    "expired-session" => failed("TOKEN_EXPIRED"),
                    "wrong-api-key" => failed("API key not valid. Please pass a valid API key."),
                    _ => failed("INVALID_ID_TOKEN"),
                }
            }),
        ))
        .await;
        let database = Database::open(":memory:").unwrap();
        let api = Self {
            base: serve(app(
                Api {
                    auth: Auth::new(&auth, "test-api-key").unwrap(),
                    database: database.clone(),
                },
                None,
                PushSender::new(None),
            ))
            .await,
            client: reqwest::Client::new(),
            database,
        };
        for (id, user) in [(1, USER), (2, OTHER), (3, STRANGER)] {
            api.sql(
                "INSERT INTO users (id, user_id, name, expo_push_token) VALUES (?1, ?2, 'Example', '')",
                [json!(id), json!(user)],
            )
            .await;
        }
        for (id, user1, user2) in [(27, USER, OTHER), (99, STRANGER, STRANGER)] {
            api.sql(
                "INSERT INTO couples (id, user1_id, user2_id) VALUES (?1, ?2, ?3)",
                [json!(id), json!(user1), json!(user2)],
            )
            .await;
        }
        for (id, household) in [(42, 27), (98, 99)] {
            api.sql(
                "INSERT INTO monthly_invoices (id, couple_id, year, month, active, is_paid)
                 VALUES (?1, ?2, 2026, 12, 1, 0)",
                [json!(id), json!(household)],
            )
            .await;
        }
        api
    }

    async fn sql<const N: usize>(&self, sql: &'static str, parameters: [Value; N]) -> Vec<Value> {
        let rows = self.database.query(statement(sql, parameters)).await;
        rows.unwrap_or_else(|_| panic!("{sql}"))
    }

    async fn send(
        &self,
        session: &str,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, self.base.join(path).unwrap())
            .bearer_auth(session);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.unwrap();
        let status = response.status();
        if path != "health" {
            let cache = response.headers().get(header::CACHE_CONTROL);
            assert!(cache.is_some_and(|value| value == "no-store") || status.is_success());
        }
        let text = response.text().await.unwrap();
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    async fn get(&self, session: &str, path: &str) -> (StatusCode, Value) {
        self.send(session, Method::GET, path, None).await
    }

    async fn pay(&self, session: &str, item: &str, amount: i64) -> StatusCode {
        let body = json!({"item": item, "amount": amount, "memo": null});
        self.send(
            session,
            Method::POST,
            "v1/household/27/payments",
            Some(body),
        )
        .await
        .0
    }

    async fn close(&self, invoice: i64) -> (StatusCode, Value) {
        let path = format!("v1/household/27/invoices/{invoice}/close");
        self.send(USER, Method::POST, &path, None).await
    }
}

#[tokio::test]
async fn protected_routes_allow_only_the_configured_web_origin() {
    let web_origin = "http://localhost:8081";
    let base = serve(app(
        Api {
            auth: Auth::new(
                &reqwest::Url::parse("https://example.invalid/").unwrap(),
                "test-api-key",
            )
            .unwrap(),
            database: Database::open(":memory:").unwrap(),
        },
        Some(parse_web_origin(web_origin).unwrap()),
        PushSender::new(None),
    ))
    .await;
    let client = reqwest::Client::new();

    for path in ["v1/household", "v1/me", "v1/household/27/partner"] {
        let url = base.join(path).unwrap();
        let preflight = |origin| {
            client
                .request(reqwest::Method::OPTIONS, url.clone())
                .header(header::ORIGIN, origin)
                .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
                .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "authorization")
                .send()
        };

        let allowed = preflight(web_origin).await.unwrap();
        assert!(allowed.status().is_success());
        assert_eq!(
            allowed.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
            web_origin
        );
        assert_eq!(
            allowed.headers()[header::ACCESS_CONTROL_ALLOW_METHODS],
            "GET,PUT,POST,PATCH,DELETE"
        );
        assert_eq!(
            allowed.headers()[header::ACCESS_CONTROL_ALLOW_HEADERS],
            "authorization,content-type"
        );

        let denied = preflight("https://other.example").await.unwrap();
        assert!(
            !denied
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        );

        let response = client
            .get(url)
            .header(header::ORIGIN, web_origin)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            response.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
            web_origin
        );
    }
}

#[tokio::test]
async fn sessions_are_required_outside_the_health_check() {
    let api = TestApi::start().await;
    let health = api.client.get(api.base.join("health").unwrap());
    assert_eq!(health.send().await.unwrap().status(), StatusCode::OK);

    for path in ["v1/me", "v1/household", "v1/household/27/invoices"] {
        let url = api.base.join(path).unwrap();
        for request in [
            api.client.get(url.clone()),
            api.client.get(url.clone()).bearer_auth("invalid-session"),
            api.client.get(url.clone()).bearer_auth("expired-session"),
            api.client.get(url).bearer_auth("FirebaseGeneratedId"),
        ] {
            let response = request.send().await.unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            assert_eq!(response.headers()[header::WWW_AUTHENTICATE], "Bearer");
        }
    }
}

#[tokio::test]
async fn a_wrong_api_key_is_not_reported_as_a_bad_session() {
    let api = TestApi::start().await;
    let (status, _) = api.get("wrong-api-key", "v1/me").await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn profiles_and_household_come_from_the_session() {
    let api = TestApi::start().await;
    assert_eq!(
        api.get(USER, &format!("v1/household?user_id={STRANGER}"))
            .await,
        (StatusCode::OK, json!({"couple_id": 27}))
    );
    let (_, me) = api.get(USER, &format!("v1/me?user_id={OTHER}")).await;
    assert_eq!(me["user_id"], USER);
    assert_eq!(me["id"], 1);
    for (session, partner) in [(USER, OTHER), (OTHER, USER)] {
        let (status, body) = api.get(session, "v1/household/27/partner").await;
        assert_eq!(
            (status, &body["user_id"]),
            (StatusCode::OK, &json!(partner))
        );
    }
}

#[tokio::test]
async fn another_household_cannot_be_read_or_changed() {
    let api = TestApi::start().await;
    assert_eq!(api.pay(OTHER, "Example", 100).await, StatusCode::CREATED);
    let payment = json!({"item": "Changed", "amount": 1, "memo": null});
    let subscription = json!({"service_name": "Changed", "billing_cycle": "monthly",
        "monthly_amount": 1, "next_billing_date": "2027-01-01"});
    let notification = json!({"kind": "payment", "item": "x", "amount": 1, "edited": false});
    let requests = [
        (Method::GET, "partner", None),
        (Method::GET, "invoices", None),
        (Method::GET, "invoices/active", None),
        (Method::GET, "invoices/42/payments", None),
        (Method::GET, "invoices/42/balance", None),
        (Method::POST, "invoices/42/close", None),
        (Method::POST, "payments", Some(payment.clone())),
        (Method::PATCH, "payments/1", Some(payment.clone())),
        (Method::DELETE, "payments/1", None),
        (Method::GET, "subscriptions", None),
        (Method::POST, "subscriptions", Some(subscription)),
        (Method::POST, "notifications", Some(notification)),
    ];
    for (method, path, body) in requests {
        let path = format!("v1/household/27/{path}");
        let (status, _) = api.send(STRANGER, method, &path, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    // Nor through the caller's own household.
    for (method, path, body) in [
        (Method::GET, "invoices/42/payments", None),
        (Method::GET, "invoices/42/balance", None),
        (Method::POST, "invoices/42/close", None),
        (Method::PATCH, "payments/1", Some(payment)),
        (Method::DELETE, "payments/1", None),
    ] {
        let path = format!("v1/household/99/{path}");
        let (status, _) = api.send(STRANGER, method, &path, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn push_tokens_are_validated_and_saved_for_the_session() {
    let api = TestApi::start().await;
    for (token, expected) in [
        ("invalid-token", StatusCode::BAD_REQUEST),
        ("ExpoPushToken[test-token]", StatusCode::NO_CONTENT),
    ] {
        let body = Some(json!({"expo_push_token": token}));
        let (status, _) = api.send(USER, Method::PUT, "v1/me/push-token", body).await;
        assert_eq!(status, expected);
    }
    let (_, me) = api.get(USER, "v1/me").await;
    assert_eq!(me["expo_push_token"], "ExpoPushToken[test-token]");
    let (_, other) = api.get(OTHER, "v1/me").await;
    assert_eq!(other["expo_push_token"], "");

    // The partner has no push token, so there is no outbound notification.
    let body = json!({"kind": "payment", "item": "Example", "amount": 100, "edited": false});
    let path = "v1/household/27/notifications";
    let (status, _) = api.send(USER, Method::POST, path, Some(body)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn balances_are_signed_for_the_caller_and_skip_deleted_payments() {
    let api = TestApi::start().await;
    let balance = "v1/household/27/invoices/42/balance";
    assert_eq!(api.get(USER, balance).await.1, json!({"balance": 0}));
    for (session, amount) in [(USER, 300), (OTHER, 200), (USER, 50)] {
        assert_eq!(
            api.pay(session, "Example", amount).await,
            StatusCode::CREATED
        );
    }
    assert_eq!(api.pay(USER, "Example", 0).await, StatusCode::BAD_REQUEST);

    let change = Some(json!({"item": "Changed", "amount": 400, "memo": "memo"}));
    let path = "v1/household/27/payments/1";
    for (session, expected) in [
        (OTHER, StatusCode::NOT_FOUND),
        (USER, StatusCode::NO_CONTENT),
    ] {
        let (status, _) = api.send(session, Method::PATCH, path, change.clone()).await;
        assert_eq!(status, expected);
    }
    for (session, expected) in [
        (OTHER, StatusCode::NOT_FOUND),
        (USER, StatusCode::NO_CONTENT),
        (USER, StatusCode::NOT_FOUND),
    ] {
        let path = "v1/household/27/payments/3";
        let (status, _) = api.send(session, Method::DELETE, path, None).await;
        assert_eq!(status, expected);
    }

    assert_eq!(api.get(USER, balance).await.1, json!({"balance": 200}));
    assert_eq!(api.get(OTHER, balance).await.1, json!({"balance": -200}));
    let (_, payments) = api.get(USER, "v1/household/27/invoices/42/payments").await;
    assert_eq!(payments.as_array().unwrap().len(), 2);
    assert_eq!(payments[0]["item"], "Changed");
    assert_eq!(payments[0]["memo"], "memo");
    assert_eq!(payments[1]["memo"], Value::Null);
    let (_, invoices) = api.get(USER, "v1/household/27/invoices").await;
    assert_eq!(invoices.as_array().unwrap().len(), 1);
    assert_eq!(invoices[0]["balance"], 200);
    assert_eq!(invoices[0]["active"], true);
    assert_eq!(invoices[0]["is_paid"], false);
}

#[tokio::test]
async fn closing_a_month_creates_the_next_one_and_can_be_retried() {
    let api = TestApi::start().await;
    api.sql(
        "INSERT INTO recurring_payment_owners (couple_id, rent_payer_member) VALUES (27, ?1)",
        [json!(2)],
    )
    .await;
    assert_eq!(api.close(41).await.0, StatusCode::NOT_FOUND);

    // Two requests at once and a later retry all get the same invoice.
    let (first, second) = tokio::join!(api.close(42), api.close(42));
    assert_eq!(first.0, StatusCode::OK);
    assert_eq!(
        (&first.1["year"], &first.1["month"]),
        (&json!(2027), &json!(1))
    );
    assert_eq!(
        (&first.1["active"], &first.1["is_paid"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(first, second);
    assert_eq!(api.close(42).await, first);

    let (_, invoices) = api.get(USER, "v1/household/27/invoices").await;
    assert_eq!(invoices.as_array().unwrap().len(), 2);
    assert_eq!(
        (&invoices[0]["active"], &invoices[0]["is_paid"]),
        (&json!(false), &json!(true))
    );
    let next = first.1["id"].as_i64().unwrap();
    let path = format!("v1/household/27/invoices/{next}/payments");
    let (_, payments) = api.get(USER, &path).await;
    let recurring: Vec<_> = payments
        .as_array()
        .unwrap()
        .iter()
        .map(|payment| (&payment["item"], &payment["amount"], &payment["owner_id"]))
        .collect();
    assert_eq!(
        recurring,
        [
            (&json!("ガソリン"), &json!(2000), &json!(USER)),
            (&json!("家賃"), &json!(26809), &json!(OTHER)),
        ]
    );
    assert_eq!(payments[0]["created_at"], "2027-01-01T00:00:00");

    // New payments go to the new invoice, and the old one cannot be closed once that is closed too.
    assert_eq!(api.pay(USER, "Example", 100).await, StatusCode::CREATED);
    let (_, payments) = api.get(USER, &path).await;
    assert_eq!(payments.as_array().unwrap().len(), 3);
    assert_eq!(api.close(next).await.0, StatusCode::OK);
    assert_eq!(api.close(42).await.0, StatusCode::CONFLICT);
}

#[tokio::test]
async fn a_month_whose_successor_exists_is_left_open() {
    let api = TestApi::start().await;
    api.sql(
        "INSERT INTO monthly_invoices (couple_id, year, month, active, is_paid)
         VALUES (?1, 2027, 1, 0, 0)",
        [json!(27)],
    )
    .await;
    assert_eq!(api.close(42).await.0, StatusCode::CONFLICT);
    let (_, active) = api.get(USER, "v1/household/27/invoices/active").await;
    assert_eq!(active["id"], 42);
}

#[tokio::test]
async fn a_failed_batch_changes_nothing() {
    let api = TestApi::start().await;
    let insert =
        "INSERT INTO recurring_payment_owners (couple_id, rent_payer_member) VALUES (27, ?1)";
    let batch = vec![statement(insert, [json!(1)]), statement(insert, [json!(2)])];
    assert!(api.database.batch(batch).await.is_err());
    let rows = api
        .sql("SELECT couple_id FROM recurring_payment_owners", [])
        .await;
    assert!(rows.is_empty());
}

#[tokio::test]
async fn without_an_active_invoice_there_is_nothing_to_pay_into() {
    let api = TestApi::start().await;
    api.sql("UPDATE monthly_invoices SET active = 0", []).await;
    assert_eq!(api.pay(USER, "Example", 100).await, StatusCode::CONFLICT);
    assert_eq!(
        api.get(USER, "v1/household/27/invoices/active").await,
        (StatusCode::OK, Value::Null)
    );
}

#[tokio::test]
async fn subscription_totals_round_each_yearly_payment_and_partner_cannot_edit() {
    let api = TestApi::start().await;
    let body = |cycle: &str, amount: i64| {
        Some(json!({"service_name": "Example", "billing_cycle": cycle,
            "monthly_amount": amount, "next_billing_date": "2027-01-01"}))
    };
    let path = "v1/household/27/subscriptions";
    for (session, cycle, amount) in [
        (USER, "yearly", 6),
        (USER, "yearly", 6),
        (OTHER, "yearly", -6),
        (OTHER, "monthly", 50),
    ] {
        let (status, _) = api
            .send(session, Method::POST, path, body(cycle, amount))
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let (_, list) = api.get(USER, path).await;
    assert_eq!(list["subscriptions"].as_array().unwrap().len(), 4);
    assert_eq!(list["subscriptions"][0]["is_active"], true);
    assert_eq!(list["myAmount"], 2);
    assert_eq!(list["partnerAmount"], 50);
    assert_eq!(list["total"], 52);

    for (id, expected) in [(1, StatusCode::NO_CONTENT), (3, StatusCode::NOT_FOUND)] {
        let path = format!("{path}/{id}");
        let edit = api
            .send(USER, Method::PATCH, &path, body("monthly", 100))
            .await;
        assert_eq!(edit.0, expected);
        let deletion = api.send(USER, Method::DELETE, &path, None).await;
        assert_eq!(deletion.0, expected);
    }
    let (_, list) = api.get(USER, path).await;
    assert_eq!(
        (&list["myAmount"], &list["partnerAmount"]),
        (&json!(1), &json!(50))
    );
}
