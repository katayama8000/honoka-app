use std::error::Error;

use axum::http::{HeaderValue, Method, StatusCode};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use url::Url;
use uuid::Uuid;

use crate::ApiError;

#[cfg(not(target_arch = "wasm32"))]
const UPSTREAM_TIMEOUT_MS: u32 = 10_000;

#[derive(Clone)]
pub(crate) struct Supabase {
    #[cfg(not(target_arch = "wasm32"))]
    client: reqwest::Client,
    #[cfg(target_arch = "wasm32")]
    api_key: HeaderValue,
    rest_url: Url,
    pub(crate) table_prefix: &'static str,
    auth_url: Url,
    couples_url: Url,
    users_url: Url,
}

impl Supabase {
    pub(crate) fn new(
        url: Url,
        key: &str,
        couples_table: &str,
        users_table: &str,
    ) -> Result<Self, Box<dyn Error>> {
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
            rest_url: url.join("/rest/v1/")?,
            table_prefix: if couples_table == "dev_couples" {
                "dev_"
            } else {
                ""
            },
            auth_url: url.join("/auth/v1/user")?,
            couples_url: url.join(&format!("/rest/v1/{couples_table}"))?,
            users_url: url.join(&format!("/rest/v1/{users_table}"))?,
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
        let couples = self.couples_for_user(token, &user_id, None).await?;
        Ok(
            unique_couple_id(couples.iter().filter(|couple| couple.user1_id == user_id)).or_else(
                || unique_couple_id(couples.iter().filter(|couple| couple.user2_id == user_id)),
            ),
        )
    }

    pub(crate) async fn partner_id(
        &self,
        token: &str,
        user_id: Uuid,
        couple_id: i64,
    ) -> Result<Option<Uuid>, ApiError> {
        let user_id = user_id.to_string();
        let couples = self
            .couples_for_user(token, &user_id, Some(couple_id))
            .await?;
        let partner = match couples.as_slice() {
            [couple] if couple.id == couple_id && couple.user1_id == user_id => &couple.user2_id,
            [couple] if couple.id == couple_id && couple.user2_id == user_id => &couple.user1_id,
            _ => return Ok(None),
        };
        Ok(Uuid::parse_str(partner).ok())
    }

    pub(crate) async fn profile(
        &self,
        token: &str,
        user_id: Uuid,
    ) -> Result<Option<Profile>, ApiError> {
        let user_id = user_id.to_string();
        let mut url = self.users_url.clone();
        url.query_pairs_mut()
            .append_pair("select", "id,user_id,created_at,name,expo_push_token")
            .append_pair("user_id", &format!("eq.{user_id}"))
            .append_pair("limit", "2");
        let profiles: Vec<Profile> = self.get_json(url, token, "profile lookup").await?;
        let mut profiles = profiles.into_iter();
        Ok(match (profiles.next(), profiles.next()) {
            (Some(profile), None) if profile.user_id == user_id => Some(profile),
            _ => None,
        })
    }

    pub(crate) async fn update_push_token(
        &self,
        token: &str,
        user_id: Uuid,
        expo_push_token: &str,
    ) -> Result<bool, ApiError> {
        let user_id = user_id.to_string();
        let mut url = self.users_url.clone();
        url.query_pairs_mut()
            .append_pair("user_id", &format!("eq.{user_id}"))
            .append_pair("select", "user_id");
        let body = serde_json::json!({ "expo_push_token": expo_push_token });
        let updated: Vec<ProfileIdentity> = self
            .request_json(url, token, "push token update", Method::PATCH, Some(body))
            .await?;
        Ok(updated.iter().any(|row| row.user_id == user_id))
    }

    async fn couples_for_user(
        &self,
        token: &str,
        user_id: &str,
        couple_id: Option<i64>,
    ) -> Result<Vec<Couple>, ApiError> {
        let filter = format!("(user1_id.eq.{user_id},user2_id.eq.{user_id})");
        let mut url = self.couples_url.clone();
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("select", "id,user1_id,user2_id")
                .append_pair("or", &filter);
            if let Some(id) = couple_id {
                query.append_pair("id", &format!("eq.{id}"));
            }
        }
        self.get_json(url, token, "household lookup").await
    }

    pub(crate) async fn has_household(
        &self,
        token: &str,
        user_id: Uuid,
        couple_id: i64,
    ) -> Result<bool, ApiError> {
        let user_id = user_id.to_string();
        let households = self
            .couples_for_user(token, &user_id, Some(couple_id))
            .await?;
        Ok(households
            .iter()
            .any(|row| row.id == couple_id && (row.user1_id == user_id || row.user2_id == user_id)))
    }

    pub(crate) fn table_url(&self, table: &str) -> Url {
        self.rest_url
            .join(&format!("{}{table}", self.table_prefix))
            .expect("known table name")
    }

    pub(crate) fn rpc_url(&self, function: &str) -> Url {
        self.rest_url
            .join(&format!("rpc/{function}"))
            .expect("known function name")
    }

    pub(crate) async fn get_json<T: DeserializeOwned>(
        &self,
        url: Url,
        token: &str,
        operation: &str,
    ) -> Result<T, ApiError> {
        self.request_json(url, token, operation, Method::GET, None)
            .await
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) async fn request_json<T: DeserializeOwned>(
        &self,
        url: Url,
        token: &str,
        operation: &str,
        method: Method,
        body: Option<serde_json::Value>,
    ) -> Result<T, ApiError> {
        let request = self.client.request(method, url);
        let request = match body {
            Some(body) => request
                .header("prefer", "return=representation")
                .json(&body),
            None => request,
        };
        let response = request.bearer_auth(token).send().await.map_err(|error| {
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
    pub(crate) async fn request_json<T: DeserializeOwned>(
        &self,
        url: Url,
        token: &str,
        operation: &str,
        method: Method,
        body: Option<serde_json::Value>,
    ) -> Result<T, ApiError> {
        use worker::{Headers, Method as WorkerMethod, send::SendFuture};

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
            let method = match method {
                Method::GET => WorkerMethod::Get,
                Method::PATCH => WorkerMethod::Patch,
                Method::POST => WorkerMethod::Post,
                _ => return Err(ApiError::Upstream),
            };
            let body = match body {
                Some(body) => {
                    headers
                        .set("prefer", "return=representation")
                        .map_err(failed)?;
                    headers
                        .set("content-type", "application/json")
                        .map_err(failed)?;
                    Some(body.to_string())
                }
                None => None,
            };
            let mut response = crate::worker_http::send(url.as_str(), method, headers, body)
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
        StatusCode::CONFLICT => Err(ApiError::Conflict),
        StatusCode::NOT_FOUND if operation == "close month" => Err(ApiError::ResourceNotFound),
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

#[derive(Deserialize, Serialize)]
pub(crate) struct Profile {
    id: i64,
    user_id: String,
    created_at: String,
    pub(crate) name: String,
    pub(crate) expo_push_token: String,
}

#[derive(Deserialize)]
struct ProfileIdentity {
    user_id: String,
}

fn unique_couple_id<'a>(mut matches: impl Iterator<Item = &'a Couple>) -> Option<i64> {
    let first = matches.next()?;
    matches.next().is_none().then_some(first.id)
}
