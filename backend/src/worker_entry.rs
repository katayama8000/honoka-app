use axum::{Router, body::Body, http::StatusCode, response::IntoResponse};
use tower::ServiceExt;
use worker::{Context, Env, HttpRequest, event};

use crate::configured_app;

#[event(fetch)]
async fn fetch(
    request: HttpRequest,
    env: Env,
    _context: Context,
) -> worker::Result<axum::http::Response<Body>> {
    match worker_app(&env) {
        Ok(app) => Ok(app.oneshot(request).await?),
        Err(error) => {
            worker::console_error!("Could not configure Honoka API: {error}");
            Ok(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

fn worker_app(env: &Env) -> Result<Router, Box<dyn std::error::Error>> {
    let environment = env.var("HONOKA_ENV")?.to_string();
    let supabase_url = env.secret("SUPABASE_URL")?.to_string();
    let publishable_key = env.secret("SUPABASE_PUBLISHABLE_KEY")?.to_string();
    let web_origin = env
        .var("HONOKA_WEB_ORIGIN")
        .ok()
        .map(|value| value.to_string());

    configured_app(
        &environment,
        &supabase_url,
        &publishable_key,
        web_origin.as_deref(),
        env.secret("EXPO_PUSH_ACCESS_TOKEN")
            .ok()
            .map(|token| token.to_string()),
    )
}
