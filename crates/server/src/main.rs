use anyhow::{Context, Result};
use std::{net::SocketAddr, time::Duration};

use detour_server::{Settings, config::Config, health, models::Models, rooms::Rooms, routes};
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
    let rooms = Rooms::new(pool.clone());
    // Built before listening, so the first visitor does not wait for it.
    rooms.sample().await?;
    tokio::spawn(tidy(rooms.clone()));
    let settings = Settings {
        models: Models::new(config.providers),
        limits: config.limits,
        web_origins: config.web_origins,
    };
    let app = routes(pool, rooms, settings);
    let listener = TcpListener::bind(config.bind_addr).await?;
    tracing::info!(address = %config.bind_addr, "listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown())
    .await?;
    Ok(())
}

/// Delete old days now and then.
async fn tidy(rooms: Rooms) {
    let mut every = tokio::time::interval(Duration::from_hours(1));
    loop {
        every.tick().await;
        match rooms.purge().await {
            Ok(days) => tracing::info!(days, "deleted old days"),
            Err(error) => tracing::warn!(%error, "could not delete old days"),
        }
    }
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
