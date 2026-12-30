//! The Detour API.

pub mod config;
pub mod health;
pub mod live;
pub mod rooms;
pub mod sample;
pub mod state;
pub mod store;

use axum::{
    Router,
    extract::FromRef,
    routing::{get, post},
};
use rooms::Rooms;
use sqlx::PgPool;

#[derive(Debug, Clone)]
struct Shared {
    pool: PgPool,
    rooms: Rooms,
}

impl FromRef<Shared> for PgPool {
    fn from_ref(shared: &Shared) -> Self {
        shared.pool.clone()
    }
}

impl FromRef<Shared> for Rooms {
    fn from_ref(shared: &Shared) -> Self {
        shared.rooms.clone()
    }
}

/// All the routes, with the database they use.
pub fn app(pool: PgPool) -> Router {
    routes(pool.clone(), Rooms::new(pool))
}

/// The same, with rooms the caller also holds.
pub fn routes(pool: PgPool, rooms: Rooms) -> Router {
    Router::new()
        .route("/health", get(health::health))
        .route("/days", post(live::create))
        .route("/days/{id}/live", get(live::live))
        .with_state(Shared { pool, rooms })
}
