use axum::{
    Json,
    extract::RawQuery,
    http::{HeaderMap, StatusCode, header},
    routing::get,
};

use super::{PushSender, Supabase, app, parse_web_origin};

const USER: &str = "1e92bc77-49bb-48ae-8de4-065899a16a6c";
const OTHER: &str = "acf7fb56-2f64-4c6c-925d-5a3c7fe7cdbc";
const STRANGER: &str = "57abccfa-506d-43aa-8242-21d4daaf6191";

async fn serve(router: axum::Router) -> reqwest::Url {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{address}/").parse().unwrap()
}

async fn mock_api(table: &'static str, couples: String) -> reqwest::Url {
    let users_table = if table == "dev_couples" {
        "dev_users"
    } else {
        "users"
    };
    let upstream = serve(
        axum::Router::new()
            .route(
                "/auth/v1/user",
                get(|headers: HeaderMap| async move {
                    assert_eq!(headers["apikey"], "test-public-key");
                    if headers[header::AUTHORIZATION] != "Bearer verified-session" {
                        return (StatusCode::UNAUTHORIZED, String::new());
                    }
                    (StatusCode::OK, format!(r#"{{"id":"{USER}"}}"#))
                }),
            )
            .route(
                &format!("/rest/v1/{table}"),
                get(
                    move |headers: HeaderMap, RawQuery(query): RawQuery| async move {
                        assert_eq!(headers[header::AUTHORIZATION], "Bearer verified-session");
                        assert_eq!(headers["apikey"], "test-public-key");
                        let query = query.unwrap();
                        assert!(query.contains(&format!("user1_id.eq.{USER}")));
                        assert!(query.contains(&format!("user2_id.eq.{USER}")));
                        assert!(!query.contains(OTHER));
                        couples
                    },
                ),
            )
            .route(
                &format!("/rest/v1/{users_table}"),
                get(|headers: HeaderMap, RawQuery(query): RawQuery| async move {
                    assert_eq!(headers[header::AUTHORIZATION], "Bearer verified-session");
                    assert_eq!(headers["apikey"], "test-public-key");
                    let query = query.unwrap();
                    let user_id = if query.contains(&format!("user_id=eq.{USER}")) {
                        USER
                    } else {
                        assert!(query.contains(&format!("user_id=eq.{OTHER}")));
                        OTHER
                    };
                    format!(r#"[{{"id":1,"user_id":"{user_id}","created_at":"2026-12-01T00:00:00","name":"Example","expo_push_token":"test-token","unrelated_field":"private"}}]"#)
                }).patch(|headers: HeaderMap, RawQuery(query): RawQuery, Json(body): Json<serde_json::Value>| async move {
                    assert_eq!(headers[header::AUTHORIZATION], "Bearer verified-session");
                    assert_eq!(headers["prefer"], "return=representation");
                    let query = query.unwrap();
                    assert!(query.contains(&format!("user_id=eq.{USER}")));
                    assert!(!query.contains(OTHER));
                    assert_eq!(body, serde_json::json!({"expo_push_token": "ExpoPushToken[test-token]"}));
                    format!(r#"[{{"user_id":"{USER}"}}]"#)
                }),
            ),
    )
    .await;

    serve(app(
        Supabase::new(upstream, "test-public-key", table, users_table).unwrap(),
        None,
        PushSender::new(None),
    ))
    .await
}

#[tokio::test]
async fn protected_routes_allow_only_the_configured_web_origin() {
    let web_origin = "http://localhost:8081";
    let supabase = Supabase::new(
        "https://example.invalid/".parse().unwrap(),
        "test-public-key",
        "dev_couples",
        "dev_users",
    )
    .unwrap();
    let base = serve(app(
        supabase,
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
            "GET,PUT,POST"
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
async fn household_uses_verified_identity_and_forwards_the_user_session() {
    let rows = format!(
        r#"[{{"id":9,"user1_id":"{OTHER}","user2_id":"{USER}"}},{{"id":27,"user1_id":"{USER}","user2_id":"{OTHER}"}}]"#
    );
    let base = mock_api("dev_couples", rows).await;
    let url = base.join(&format!("v1/household?user_id={OTHER}")).unwrap();
    let response = reqwest::Client::new()
        .get(url)
        .bearer_auth("verified-session")
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(response.text().await.unwrap(), r#"{"couple_id":27}"#);
}

#[tokio::test]
async fn household_rejects_missing_and_invalid_sessions() {
    let base = mock_api("couples", "[]".to_owned()).await;
    let client = reqwest::Client::new();
    let url = base.join("v1/household").unwrap();
    let health = client
        .get(base.join("health").unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::OK);

    for authorization in [None, Some("Bearer invalid-session")] {
        let mut request = client.get(url.clone());
        if let Some(authorization) = authorization {
            request = request.header(header::AUTHORIZATION, authorization);
        }
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(response.headers()[header::WWW_AUTHENTICATE], "Bearer");
    }
}

#[tokio::test]
async fn household_ignores_rows_for_other_users() {
    let rows = format!(r#"[{{"id":99,"user1_id":"{OTHER}","user2_id":"{OTHER}"}}]"#);
    let base = mock_api("couples", rows).await;
    let response = reqwest::Client::new()
        .get(base.join("v1/household").unwrap())
        .bearer_auth("verified-session")
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn profile_uses_the_verified_identity_and_returns_only_expected_fields() {
    let base = mock_api("dev_couples", "[]".to_owned()).await;
    let response = reqwest::Client::new()
        .get(base.join(&format!("v1/me?user_id={OTHER}")).unwrap())
        .bearer_auth("verified-session")
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = response.text().await.unwrap();
    assert!(body.contains(&format!(r#""user_id":"{USER}""#)));
    assert!(body.contains(r#""expo_push_token":"test-token""#));
    assert!(!body.contains("unrelated_field"));
}

#[tokio::test]
async fn partner_lookup_requires_membership_in_the_requested_household() {
    let rows = format!(r#"[{{"id":27,"user1_id":"{OTHER}","user2_id":"{USER}"}}]"#);
    let base = mock_api("dev_couples", rows).await;
    let client = reqwest::Client::new();
    let lookup = |path: &str| {
        client
            .get(base.join(path).unwrap())
            .bearer_auth("verified-session")
            .send()
    };

    let partner = lookup(&format!("v1/household/27/partner?user_id={STRANGER}"))
        .await
        .unwrap();
    assert_eq!(partner.status(), StatusCode::OK);
    assert_eq!(partner.headers()[header::CACHE_CONTROL], "no-store");
    assert!(
        partner
            .text()
            .await
            .unwrap()
            .contains(&format!(r#""user_id":"{OTHER}""#))
    );
    // Even if the upstream sends the caller's own row, its ID must match the requested household.
    assert_eq!(
        lookup("v1/household/99/partner").await.unwrap().status(),
        StatusCode::NOT_FOUND
    );

    let unrelated = format!(r#"[{{"id":99,"user1_id":"{OTHER}","user2_id":"{STRANGER}"}}]"#);
    let base = mock_api("dev_couples", unrelated).await;
    let response = client
        .get(
            base.join(&format!("v1/household/99/partner?user_id={OTHER}"))
                .unwrap(),
        )
        .bearer_auth("verified-session")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn push_token_registration_uses_the_verified_user() {
    let base = mock_api("dev_couples", "[]".to_owned()).await;
    let client = reqwest::Client::new();
    let url = base
        .join(&format!("v1/me/push-token?user_id={OTHER}"))
        .unwrap();
    let register = |token: &str, session: &str| {
        client
            .put(url.clone())
            .bearer_auth(session)
            .json(&serde_json::json!({"expo_push_token": token}))
            .send()
    };
    assert_eq!(
        register("ExpoPushToken[test-token]", "invalid-session")
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        register("invalid-token", "verified-session")
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        register("ExpoPushToken[test-token]", "verified-session")
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn a_notification_requires_membership_in_the_requested_household() {
    let rows = format!(r#"[{{"id":27,"user1_id":"{USER}","user2_id":"{OTHER}"}}]"#);
    let base = mock_api("dev_couples", rows).await;
    let client = reqwest::Client::new();
    let send = |id: i64, session: &str| {
        client.post(base.join(&format!("v1/household/{id}/notifications")).unwrap())
            .bearer_auth(session)
            .json(&serde_json::json!({"kind": "payment", "item": "Example", "amount": 100, "edited": false}))
            .send()
    };
    assert_eq!(
        send(27, "invalid-session").await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(99, "verified-session").await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    // The fixture partner has no valid Expo token, so there is no outbound notification.
    assert_eq!(
        send(27, "verified-session").await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
}
