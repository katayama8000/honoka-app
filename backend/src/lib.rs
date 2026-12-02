mod supabase;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
#[cfg(target_arch = "wasm32")]
mod worker_entry;

use std::error::Error;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Serialize;
use supabase::Supabase;
use tower_http::cors::{AllowOrigin, CorsLayer};
use url::Url;
use uuid::Uuid;

pub fn configured_app(
    environment: &str,
    supabase_url: &str,
    publishable_key: &str,
    web_origin: Option<&str>,
) -> Result<Router, Box<dyn Error>> {
    let (couples_table, users_table) = match environment {
        "production" => ("couples", "users"),
        "development" | "preview" => ("dev_couples", "dev_users"),
        _ => return Err("HONOKA_ENV must be development, preview, or production".into()),
    };
    let url = Url::parse(supabase_url)?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("SUPABASE_URL must be the HTTPS origin of the Supabase project".into());
    }
    let supabase = Supabase::new(url, publishable_key, couples_table, users_table)?;
    Ok(app(supabase, web_origin.map(parse_web_origin).transpose()?))
}

fn parse_web_origin(value: &str) -> Result<HeaderValue, Box<dyn Error>> {
    let url = Url::parse(value)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("HONOKA_WEB_ORIGIN must be an HTTP or HTTPS origin".into());
    }
    Ok(HeaderValue::from_str(&url.origin().ascii_serialization())?)
}

fn app(supabase: Supabase, web_origin: Option<HeaderValue>) -> Router {
    let protected = Router::new()
        .route("/v1/me", get(get_profile))
        .route("/v1/household", get(get_household))
        .route("/v1/household/{couple_id}/partner", get(get_partner));
    let protected = match web_origin {
        Some(origin) => protected.layer(
            CorsLayer::new()
                .allow_origin(AllowOrigin::list([origin]))
                .allow_methods([Method::GET])
                .allow_headers([header::AUTHORIZATION]),
        ),
        None => protected,
    };
    protected
        .route("/health", get(|| async { "ok" }))
        .with_state(supabase)
}

async fn get_household(
    State(supabase): State<Supabase>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let (token, user_id) = authenticated_session(&supabase, &headers).await?;
    let couple_id = supabase
        .couple_id(token, user_id)
        .await?
        .ok_or(ApiError::HouseholdNotFound)?;
    Ok(private_json(Household { couple_id }))
}

async fn get_profile(
    State(supabase): State<Supabase>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let (token, user_id) = authenticated_session(&supabase, &headers).await?;
    let profile = supabase
        .profile(token, user_id)
        .await?
        .ok_or(ApiError::ProfileNotFound)?;
    Ok(private_json(profile))
}

async fn get_partner(
    State(supabase): State<Supabase>,
    Path(couple_id): Path<i64>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let (token, user_id) = authenticated_session(&supabase, &headers).await?;
    let partner_id = supabase
        .partner_id(token, user_id, couple_id)
        .await?
        .ok_or(ApiError::HouseholdNotFound)?;
    let partner = supabase
        .profile(token, partner_id)
        .await?
        .ok_or(ApiError::ProfileNotFound)?;
    Ok(private_json(partner))
}

async fn authenticated_session<'a>(
    supabase: &Supabase,
    headers: &'a HeaderMap,
) -> Result<(&'a str, Uuid), ApiError> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|header| header.to_str().ok())
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, token)| {
            scheme.eq_ignore_ascii_case("Bearer")
                && !token.is_empty()
                && !token.bytes().any(|byte| byte.is_ascii_whitespace())
        })
        .map(|(_, token)| token)
        .ok_or(ApiError::Unauthorized)?;

    Ok((token, supabase.authenticated_user(token).await?))
}

fn private_json(value: impl Serialize) -> impl IntoResponse {
    ([(header::CACHE_CONTROL, "no-store")], Json(value))
}

#[derive(Serialize)]
struct Household {
    couple_id: i64,
}

#[derive(Serialize)]
struct ErrorBody {
    error: &'static str,
}

enum ApiError {
    Unauthorized,
    HouseholdNotFound,
    ProfileNotFound,
    Upstream,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, error) = match self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "authentication_required"),
            Self::HouseholdNotFound => (StatusCode::NOT_FOUND, "household_not_found"),
            Self::ProfileNotFound => (StatusCode::NOT_FOUND, "profile_not_found"),
            Self::Upstream => (StatusCode::BAD_GATEWAY, "supabase_unavailable"),
        };
        let mut response = (
            status,
            [(header::CACHE_CONTROL, "no-store")],
            Json(ErrorBody { error }),
        )
            .into_response();
        if status == StatusCode::UNAUTHORIZED {
            response
                .headers_mut()
                .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        response
    }
}
