//! Confirms a session with Supabase Auth, which still signs users in.

use std::error::Error;

use axum::http::{HeaderValue, StatusCode};
use serde::Deserialize;
use url::Url;
use uuid::Uuid;

use crate::ApiError;

#[derive(Clone)]
pub(crate) struct Auth {
    #[cfg(not(target_arch = "wasm32"))]
    client: reqwest::Client,
    #[cfg(target_arch = "wasm32")]
    api_key: HeaderValue,
    user_url: Url,
}

impl Auth {
    pub(crate) fn new(url: Url, key: &str) -> Result<Self, Box<dyn Error>> {
        if key.trim().is_empty() || key.starts_with("sb_secret_") {
            return Err("SUPABASE_PUBLISHABLE_KEY must be a publishable or legacy anon key".into());
        }
        let mut api_key = HeaderValue::from_str(key)?;
        api_key.set_sensitive(true);

        Ok(Self {
            #[cfg(not(target_arch = "wasm32"))]
            client: native_client(api_key)?,
            #[cfg(target_arch = "wasm32")]
            api_key,
            user_url: url.join("/auth/v1/user")?,
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) async fn authenticated_user(&self, token: &str) -> Result<Uuid, ApiError> {
        let request = self.client.get(self.user_url.clone()).bearer_auth(token);
        let response = request.send().await.map_err(|error| {
            eprintln!("Supabase auth request failed: {}", error.without_url());
            ApiError::Upstream
        })?;
        check_status(response.status())?;
        let user: AuthUser = response.json().await.map_err(|error| {
            eprintln!(
                "Supabase auth response could not be read: {}",
                error.without_url()
            );
            ApiError::Upstream
        })?;
        Ok(user.id)
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) async fn authenticated_user(&self, token: &str) -> Result<Uuid, ApiError> {
        use worker::{Headers, Method, send::SendFuture};

        // Worker's Fetch futures stay on the isolate thread, while Axum requires Send handlers.
        SendFuture::new(async {
            let failed = |_| {
                worker::console_error!("Supabase auth request failed");
                ApiError::Upstream
            };
            let headers = Headers::new();
            let api_key = self.api_key.to_str().map_err(|_| ApiError::Upstream)?;
            headers.set("apikey", api_key).map_err(failed)?;
            headers
                .set("Authorization", &format!("Bearer {token}"))
                .map_err(failed)?;
            let url = self.user_url.as_str();
            let mut response = crate::worker_http::send(url, Method::Get, headers, None)
                .await
                .map_err(failed)?;
            let status =
                StatusCode::from_u16(response.status_code()).map_err(|_| ApiError::Upstream)?;
            check_status(status)?;
            let user: AuthUser = response.json().await.map_err(|_| {
                worker::console_error!("Supabase auth response could not be read");
                ApiError::Upstream
            })?;
            Ok(user.id)
        })
        .await
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn native_client(api_key: HeaderValue) -> Result<reqwest::Client, reqwest::Error> {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert("apikey", api_key);
    reqwest::Client::builder()
        .default_headers(headers)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .build()
}

fn check_status(status: StatusCode) -> Result<(), ApiError> {
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(ApiError::Unauthorized),
        status if status.is_success() => Ok(()),
        status => {
            #[cfg(not(target_arch = "wasm32"))]
            eprintln!("Supabase auth returned {status}");
            #[cfg(target_arch = "wasm32")]
            worker::console_error!("Supabase auth returned {status}");
            Err(ApiError::Upstream)
        }
    }
}

#[derive(Deserialize)]
struct AuthUser {
    id: Uuid,
}
