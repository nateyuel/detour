//! The Detour API.

pub mod config;
pub mod health;
pub mod intake;
pub mod live;
pub mod models;
pub mod rooms;
pub mod sample;
pub mod state;
pub mod store;

use std::convert::Infallible;
use std::sync::Arc;

use axum::{
    Router,
    extract::{FromRef, Request, State},
    http::{HeaderValue, header},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
};
use models::Models;
use rooms::Rooms;
use sqlx::PgPool;
use tower_http::compression::CompressionLayer;

#[derive(Debug, Clone)]
struct Shared {
    pool: PgPool,
    rooms: Rooms,
    models: Models,
}

impl FromRef<Shared> for Models {
    fn from_ref(shared: &Shared) -> Self {
        shared.models.clone()
    }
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
    let web = config::origins(config::LOCAL_WEB);
    routes(pool.clone(), Rooms::new(pool), Models::new(Vec::new()), web)
}

/// The same, with rooms the caller also holds.
pub fn routes(pool: PgPool, rooms: Rooms, models: Models, web_origins: Vec<String>) -> Router {
    let web_origins: Arc<[String]> = web_origins.into();
    let web = middleware::from_fn_with_state(web_origins, allow_web);
    let create = post(live::create).layer(web.clone());
    let read = post(live::read).layer(web.clone());
    // A morning of road shapes is 150 kB of numbers, and a third of that squeezed.
    let legs = get(live::legs).layer::<_, Infallible>(CompressionLayer::new());
    let legs = legs.layer(web);
    Router::new()
        .route("/health", get(health::health))
        .route("/days", create)
        .route("/legs", legs)
        .route("/days/{id}/read", read)
        .route("/days/{id}/live", get(live::live))
        .with_state(Shared {
            pool,
            rooms,
            models,
        })
}

/// Let the web app read the answer when it is served from another address. Making
/// a day is a plain request, so the browser asks nothing beforehand.
async fn allow_web(State(allowed): State<Arc<[String]>>, request: Request, next: Next) -> Response {
    let origin: Option<HeaderValue> = request.headers().get(header::ORIGIN).cloned();
    let mut response = next.run(request).await;
    if let Some(origin) = origin
        && allowed.iter().any(|a| origin == a.as_str())
    {
        let headers = response.headers_mut();
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        headers.append(header::VARY, HeaderValue::from_static("origin"));
    }
    response
}
