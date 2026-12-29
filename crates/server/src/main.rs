use anyhow::{Context, Result};
use detour_server::{app, config::Config, health};
use sqlx::postgres::PgPoolOptions;
use tokio::{net::TcpListener, signal};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::read(|name| std::env::var(name).ok())?;
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        return health::probe(config.bind_addr.port());
    }

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    // Connects when first used, so the server can start before the database and
    // report the outage through /health.
    let pool = PgPoolOptions::new()
        .connect_lazy(&config.database_url)
        .context("DATABASE_URL is not a Postgres address")?;
    let listener = TcpListener::bind(config.bind_addr).await?;
    tracing::info!(address = %config.bind_addr, "listening");
    axum::serve(listener, app(pool))
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

/// Ctrl-C, or the SIGTERM that `docker stop` sends.
async fn shutdown() {
    let mut terminate = signal::unix::signal(signal::unix::SignalKind::terminate())
        .expect("a signal handler can be installed");
    tokio::select! {
        _ = signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}
