#[cfg(not(target_arch = "wasm32"))]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{env, net::SocketAddr};

    let address: SocketAddr = env::var("HONOKA_BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:3000".to_owned())
        .parse()?;
    let web_origin = match env::var("HONOKA_WEB_ORIGIN") {
        Ok(origin) => Some(origin),
        Err(env::VarError::NotPresent) => None,
        Err(error) => return Err(error.into()),
    };
    let app = honoka_api::configured_app(
        honoka_api::Database::open(
            &env::var("HONOKA_DATABASE_PATH").unwrap_or_else(|_| "honoka.sqlite3".to_owned()),
        )?,
        &env::var("SUPABASE_URL")?,
        &env::var("SUPABASE_PUBLISHABLE_KEY")?,
        web_origin.as_deref(),
        env::var("EXPO_PUSH_ACCESS_TOKEN").ok(),
    )?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    eprintln!("Listening on {}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn main() {}
