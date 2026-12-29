//! `/health`: is the server up, and can it reach its database?

use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};

use anyhow::{Result, bail};
use axum::{Json, extract::State, http::StatusCode};
use serde::Serialize;
use sqlx::PgPool;

const TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Serialize)]
pub struct Health {
    status: &'static str,
    database: &'static str,
}

/// Also answers `HEAD`, which uptime monitors send.
pub async fn health(State(pool): State<PgPool>) -> (StatusCode, Json<Health>) {
    let query = sqlx::query("SELECT 1").execute(&pool);
    if matches!(tokio::time::timeout(TIMEOUT, query).await, Ok(Ok(_))) {
        let body = Health {
            status: "ok",
            database: "ok",
        };
        (StatusCode::OK, Json(body))
    } else {
        let body = Health {
            status: "degraded",
            database: "unavailable",
        };
        (StatusCode::SERVICE_UNAVAILABLE, Json(body))
    }
}

/// Ask a running server for its health. The container's health check runs this, so
/// the image needs no extra tools.
///
/// # Errors
///
/// If nothing is listening on `port`, or the server there is not healthy.
pub fn probe(port: u16) -> Result<()> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, TIMEOUT)?;
    // Longer than the database check above, so a slow answer is still read.
    stream.set_read_timeout(Some(TIMEOUT * 2))?;
    stream.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    let status = reply.lines().next().unwrap_or_default();
    if !status.contains(" 200 ") {
        bail!("unhealthy: {status}");
    }
    Ok(())
}
