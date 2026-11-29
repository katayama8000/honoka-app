use std::{error::Error, time::Duration};

use reqwest::{
    Client, RequestBuilder, StatusCode, Url,
    header::{HeaderMap, HeaderValue},
};
use serde::{Deserialize, de::DeserializeOwned};
use uuid::Uuid;

use crate::ApiError;

#[derive(Clone)]
pub(crate) struct Supabase {
    client: Client,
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
        let mut headers = HeaderMap::new();
        headers.insert("apikey", api_key);

        Ok(Self {
            client: Client::builder()
                .default_headers(headers)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(10))
                .build()?,
            auth_url: url.join("/auth/v1/user")?,
            couples_url: url.join(&format!("/rest/v1/{couples_table}"))?,
        })
    }

    pub(crate) async fn authenticated_user(&self, token: &str) -> Result<Uuid, ApiError> {
        let user: AuthUser = self
            .get_json(self.client.get(self.auth_url.clone()), token, "auth")
            .await?;
        Ok(user.id)
    }

    pub(crate) async fn couple_id(
        &self,
        token: &str,
        user_id: Uuid,
    ) -> Result<Option<i64>, ApiError> {
        let user_id = user_id.to_string();
        let filter = format!("(user1_id.eq.{user_id},user2_id.eq.{user_id})");
        let request = self
            .client
            .get(self.couples_url.clone())
            .query(&[("select", "id,user1_id,user2_id"), ("or", filter.as_str())]);
        let couples: Vec<Couple> = self.get_json(request, token, "household lookup").await?;
        Ok(
            unique_couple_id(couples.iter().filter(|couple| couple.user1_id == user_id)).or_else(
                || unique_couple_id(couples.iter().filter(|couple| couple.user2_id == user_id)),
            ),
        )
    }

    async fn get_json<T: DeserializeOwned>(
        &self,
        request: RequestBuilder,
        token: &str,
        operation: &str,
    ) -> Result<T, ApiError> {
        let response = request.bearer_auth(token).send().await.map_err(|error| {
            eprintln!(
                "Supabase {operation} request failed: {}",
                error.without_url()
            );
            ApiError::Upstream
        })?;
        match response.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(ApiError::Unauthorized),
            status if !status.is_success() => {
                eprintln!("Supabase {operation} returned {status}");
                return Err(ApiError::Upstream);
            }
            _ => {}
        }

        response.json().await.map_err(|error| {
            eprintln!(
                "Supabase {operation} response could not be read: {}",
                error.without_url()
            );
            ApiError::Upstream
        })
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
