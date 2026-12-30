//! The Detour API.

pub mod config;
pub mod health;
pub mod intake;
pub mod limits;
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
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use limits::Limits;
use models::Models;
use rooms::Rooms;
use sqlx::PgPool;
use tower_http::compression::CompressionLayer;

#[derive(Debug, Clone)]
struct Shared {
    pool: PgPool,
    rooms: Rooms,
    models: Models,
    limits: Limits,
}

/// What the routes need besides the days themselves.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub models: Models,
    pub limits: Limits,
    /// Pages on other addresses that may use the API.
    pub web_origins: Vec<String>,
}

impl FromRef<Shared> for Limits {
    fn from_ref(shared: &Shared) -> Self {
        shared.limits.clone()
    }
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
    let settings = Settings {
        web_origins: config::origins(config::LOCAL_WEB),
        ..Settings::default()
    };
    routes(pool.clone(), Rooms::new(pool), settings)
}

/// The same, with rooms the caller also holds.
pub fn routes(pool: PgPool, rooms: Rooms, settings: Settings) -> Router {
    let web_origins: Arc<[String]> = settings.web_origins.into();
    let web = middleware::from_fn_with_state(web_origins, allow_web);
    let create = post(live::create).layer(web.clone());
    let read = post(live::read).layer(web.clone());
    // A morning of road shapes is 150 kB of numbers, and a third of that squeezed.
    let legs = get(live::legs).layer::<_, Infallible>(CompressionLayer::new());
    let legs = legs.layer(web.clone());
    let live = get(live::live).layer(web);
    Router::new()
        .route("/health", get(health::health))
        .route("/days", create)
        .route("/legs", legs)
        .route("/days/{id}/read", read)
        .route("/days/{id}/live", live)
        .with_state(Shared {
            pool,
            rooms,
            models: settings.models,
            limits: settings.limits,
        })
}

/// Serve the web app, wherever it is, and no other page: another site could spend its
/// visitors' share of the demo. A caller that is not a browser sends no origin.
/// Every request is a plain one, so the browser asks nothing beforehand.
async fn allow_web(State(allowed): State<Arc<[String]>>, request: Request, next: Next) -> Response {
    let origin: Option<HeaderValue> = request.headers().get(header::ORIGIN).cloned();
    let Some(origin) = origin else {
        return next.run(request).await;
    };
    if !allowed.iter().any(|a| origin == a.as_str()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    headers.append(header::VARY, HeaderValue::from_static("origin"));
    response
}
