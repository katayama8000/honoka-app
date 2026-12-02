use std::error::Error;

use axum::http::{HeaderValue, StatusCode};
use serde::{Deserialize, de::DeserializeOwned};
use url::Url;
use uuid::Uuid;

use crate::ApiError;

const UPSTREAM_TIMEOUT_MS: u32 = 10_000;

#[derive(Clone)]
pub(crate) struct Supabase {
    #[cfg(not(target_arch = "wasm32"))]
    client: reqwest::Client,
    #[cfg(target_arch = "wasm32")]
    api_key: HeaderValue,
    auth_url: Url,
    couples_url: Url,
}

impl Supabase {
    pub(crate) fn new(url: Url, key: &str, couples_table: &str) -> Result<Self, Box<dyn Error>> {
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
            auth_url: url.join("/auth/v1/user")?,
            couples_url: url.join(&format!("/rest/v1/{couples_table}"))?,
        })
    }

    pub(crate) async fn authenticated_user(&self, token: &str) -> Result<Uuid, ApiError> {
        let user: AuthUser = self.get_json(self.auth_url.clone(), token, "auth").await?;
        Ok(user.id)
    }

    pub(crate) async fn couple_id(
        &self,
        token: &str,
        user_id: Uuid,
    ) -> Result<Option<i64>, ApiError> {
        let user_id = user_id.to_string();
        let filter = format!("(user1_id.eq.{user_id},user2_id.eq.{user_id})");
        let mut url = self.couples_url.clone();
        url.query_pairs_mut()
            .append_pair("select", "id,user1_id,user2_id")
            .append_pair("or", &filter);
        let couples: Vec<Couple> = self.get_json(url, token, "household lookup").await?;
        Ok(
            unique_couple_id(couples.iter().filter(|couple| couple.user1_id == user_id)).or_else(
                || unique_couple_id(couples.iter().filter(|couple| couple.user2_id == user_id)),
            ),
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    async fn get_json<T: DeserializeOwned>(
        &self,
        url: Url,
        token: &str,
        operation: &str,
    ) -> Result<T, ApiError> {
        let response = self
            .client
            .get(url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|error| {
                eprintln!(
                    "Supabase {operation} request failed: {}",
                    error.without_url()
                );
                ApiError::Upstream
            })?;
        check_status(response.status(), operation)?;

        response.json().await.map_err(|error| {
            eprintln!(
                "Supabase {operation} response could not be read: {}",
                error.without_url()
            );
            ApiError::Upstream
        })
    }

    #[cfg(target_arch = "wasm32")]
    async fn get_json<T: DeserializeOwned>(
        &self,
        url: Url,
        token: &str,
        operation: &str,
    ) -> Result<T, ApiError> {
        use worker::{
            AbortSignal, Fetch, Headers, Request, RequestInit, RequestRedirect, send::SendFuture,
        };

        // Worker's Fetch futures stay on the isolate thread, while Axum requires Send handlers.
        SendFuture::new(async {
            let failed = |_| {
                worker::console_error!("Supabase {operation} request failed");
                ApiError::Upstream
            };
            let headers = Headers::new();
            headers
                .set(
                    "apikey",
                    self.api_key.to_str().map_err(|_| ApiError::Upstream)?,
                )
                .map_err(failed)?;
            headers
                .set("Authorization", &format!("Bearer {token}"))
                .map_err(failed)?;
            let mut init = RequestInit::new();
            init.with_headers(headers)
                .with_redirect(RequestRedirect::Manual);
            let request = Request::new_with_init(url.as_str(), &init).map_err(failed)?;
            let timeout =
                AbortSignal::from(web_sys::AbortSignal::timeout_with_u32(UPSTREAM_TIMEOUT_MS));
            let mut response = Fetch::Request(request)
                .send_with_signal(&timeout)
                .await
                .map_err(failed)?;
            let status =
                StatusCode::from_u16(response.status_code()).map_err(|_| ApiError::Upstream)?;
            check_status(status, operation)?;
            response.json().await.map_err(|_| {
                worker::console_error!("Supabase {operation} response could not be read");
                ApiError::Upstream
            })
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
        .timeout(std::time::Duration::from_millis(u64::from(
            UPSTREAM_TIMEOUT_MS,
        )))
        .build()
}

fn check_status(status: StatusCode, operation: &str) -> Result<(), ApiError> {
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(ApiError::Unauthorized),
        status if status.is_success() => Ok(()),
        status => {
            #[cfg(not(target_arch = "wasm32"))]
            eprintln!("Supabase {operation} returned {status}");
            #[cfg(target_arch = "wasm32")]
            worker::console_error!("Supabase {operation} returned {status}");
            Err(ApiError::Upstream)
        }
    }
}

#[derive(Deserialize)]
struct AuthUser {
    id: Uuid,
}

#[derive(Deserialize)]
struct Couple {
    id: i64,
    user1_id: String,
    user2_id: String,
}

fn unique_couple_id<'a>(mut matches: impl Iterator<Item = &'a Couple>) -> Option<i64> {
    let first = matches.next()?;
    matches.next().is_none().then_some(first.id)
}
