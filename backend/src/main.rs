mod supabase;
#[cfg(test)]
mod tests;

use std::{env, error::Error, net::SocketAddr};

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use reqwest::Url;
use serde::Serialize;
use supabase::Supabase;
use tower_http::cors::{AllowOrigin, CorsLayer};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let address: SocketAddr = env::var("HONOKA_BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:3000".to_owned())
        .parse()?;
    let table = match env::var("HONOKA_ENV")
        .unwrap_or_else(|_| "development".to_owned())
        .as_str()
    {
        "production" => "couples",
        "development" | "preview" => "dev_couples",
        _ => return Err("HONOKA_ENV must be development, preview, or production".into()),
    };
    let url = Url::parse(&env::var("SUPABASE_URL")?)?;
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
    let supabase = Supabase::new(url, &env::var("SUPABASE_PUBLISHABLE_KEY")?, table)?;
    let web_origin = match env::var("HONOKA_WEB_ORIGIN") {
        Ok(origin) => Some(parse_web_origin(&origin)?),
        Err(env::VarError::NotPresent) => None,
        Err(error) => return Err(error.into()),
    };
    let listener = tokio::net::TcpListener::bind(address).await?;
    eprintln!("Listening on {}", listener.local_addr()?);
    axum::serve(listener, app(supabase, web_origin)).await?;
    Ok(())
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
    let household = get(get_household);
    let household = match web_origin {
        Some(origin) => household.layer(
            CorsLayer::new()
                .allow_origin(AllowOrigin::list([origin]))
                .allow_methods([Method::GET])
                .allow_headers([header::AUTHORIZATION]),
        ),
        None => household,
    };
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/v1/household", household)
        .with_state(supabase)
}

async fn get_household(
    State(supabase): State<Supabase>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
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

    let user_id = supabase.authenticated_user(token).await?;
    let couple_id = supabase
        .couple_id(token, user_id)
        .await?
        .ok_or(ApiError::HouseholdNotFound)?;

    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(Household { couple_id }),
    ))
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
    Upstream,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, error) = match self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "authentication_required"),
            Self::HouseholdNotFound => (StatusCode::NOT_FOUND, "household_not_found"),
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
