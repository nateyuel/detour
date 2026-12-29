//! The Detour API.

pub mod config;
pub mod health;

use axum::{Router, routing::get};
use sqlx::PgPool;

/// All the routes, with the database they use.
pub fn app(pool: PgPool) -> Router {
    Router::new()
        .route("/health", get(health::health))
        .with_state(pool)
}
