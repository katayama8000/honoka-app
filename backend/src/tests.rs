use axum::{
    extract::RawQuery,
    http::{HeaderMap, StatusCode, header},
    routing::get,
};

use super::{Supabase, app};

const USER: &str = "1e92bc77-49bb-48ae-8de4-065899a16a6c";
const OTHER: &str = "acf7fb56-2f64-4c6c-925d-5a3c7fe7cdbc";

async fn serve(router: axum::Router) -> reqwest::Url {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{address}/").parse().unwrap()
}

async fn mock_api(table: &'static str, couples: String) -> reqwest::Url {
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
            ),
    )
    .await;

    serve(app(
        Supabase::new(upstream, "test-public-key", table).unwrap()
    ))
    .await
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
