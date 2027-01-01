//! Confirms a session with Firebase Auth.

use std::error::Error;

use axum::http::{HeaderValue, StatusCode};
use serde::Deserialize;
use serde_json::json;
use url::Url;
use uuid::Uuid;

use crate::ApiError;

pub(crate) const FIREBASE_AUTH_URL: &str = "https://identitytoolkit.googleapis.com/";

#[derive(Clone)]
pub(crate) struct Auth {
    #[cfg(not(target_arch = "wasm32"))]
    client: reqwest::Client,
    api_key: HeaderValue,
    lookup_url: Url,
}

impl Auth {
    pub(crate) fn new(url: &Url, key: &str) -> Result<Self, Box<dyn Error>> {
        if key.trim().is_empty() {
            return Err("FIREBASE_API_KEY must be the web API key of the Firebase project".into());
        }
        let mut api_key = HeaderValue::from_str(key)?;
        api_key.set_sensitive(true);

        Ok(Self {
            #[cfg(not(target_arch = "wasm32"))]
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(10))
                .build()?,
            api_key,
            lookup_url: url.join("v1/accounts:lookup")?,
        })
    }

    pub(crate) async fn authenticated_user(&self, token: &str) -> Result<Uuid, ApiError> {
        let body = json!({"idToken": token}).to_string();
        let (status, response) = self.lookup(body).await?;
        signed_in_user(status, &response)
    }

    #[cfg(not(target_arch = "wasm32"))]
    async fn lookup(&self, body: String) -> Result<(StatusCode, String), ApiError> {
        let failed = |error: reqwest::Error| {
            eprintln!("Firebase Auth request failed: {}", error.without_url());
            ApiError::Upstream
        };
        let response = self
            .client
            .post(self.lookup_url.clone())
            .header("x-goog-api-key", self.api_key.clone())
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .map_err(failed)?;
        Ok((response.status(), response.text().await.map_err(failed)?))
    }

    #[cfg(target_arch = "wasm32")]
    async fn lookup(&self, body: String) -> Result<(StatusCode, String), ApiError> {
        use worker::{Headers, Method, send::SendFuture};

        // Worker's Fetch futures stay on the isolate thread, while Axum requires Send handlers.
        SendFuture::new(async {
            let failed = |_| {
                worker::console_error!("Firebase Auth request failed");
                ApiError::Upstream
            };
            let headers = Headers::new();
            let api_key = self.api_key.to_str().map_err(|_| ApiError::Upstream)?;
            headers.set("x-goog-api-key", api_key).map_err(failed)?;
            headers
                .set("content-type", "application/json")
                .map_err(failed)?;
            let url = self.lookup_url.as_str();
            let mut response =
                crate::worker_http::send(url, Method::Post, headers, Some(body.into()))
                    .await
                    .map_err(failed)?;
            let status =
                StatusCode::from_u16(response.status_code()).map_err(|_| ApiError::Upstream)?;
            Ok((status, response.text().await.map_err(failed)?))
        })
        .await
    }
}

fn signed_in_user(status: StatusCode, response: &str) -> Result<Uuid, ApiError> {
    if status.is_success() {
        let accounts: Accounts =
            serde_json::from_str(response).map_err(|_| unexpected(status, "unreadable"))?;
        let account = accounts.users.first().ok_or(ApiError::Unauthorized)?;
        // Accounts that belong to a household have a UUID. Firebase gives others a different ID.
        return account.local_id.parse().map_err(|_| ApiError::Unauthorized);
    }
    // Firebase answers 400 for a bad session and also for a bad API key.
    let failure: Failure =
        serde_json::from_str(response).map_err(|_| unexpected(status, "unreadable"))?;
    match failure.error.message.split(' ').next() {
        Some("INVALID_ID_TOKEN" | "TOKEN_EXPIRED" | "USER_NOT_FOUND" | "USER_DISABLED") => {
            Err(ApiError::Unauthorized)
        }
        _ => Err(unexpected(status, &failure.error.message)),
    }
}

fn unexpected(status: StatusCode, message: &str) -> ApiError {
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("Firebase Auth returned {status}: {message}");
    #[cfg(target_arch = "wasm32")]
    worker::console_error!("Firebase Auth returned {status}: {message}");
    ApiError::Upstream
}

#[derive(Deserialize)]
struct Accounts {
    #[serde(default)]
    users: Vec<Account>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Account {
    local_id: String,
}

#[derive(Deserialize)]
struct Failure {
    error: FailureDetail,
}

#[derive(Deserialize)]
struct FailureDetail {
    message: String,
}
