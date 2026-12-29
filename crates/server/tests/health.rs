//! `/health` against a real database, and against one that is not there.

use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use detour_server::{app, health::probe};
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tower::ServiceExt;

/// The database started by `docker compose up -d db`, unless the environment names one.
fn database_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://detour:detour@localhost:5433/detour".into())
}

/// Nothing listens on port 9, so connecting fails at once.
const NO_DATABASE: &str = "postgres://detour:detour@127.0.0.1:9/detour";

async fn ask(url: &str, method: Method) -> (StatusCode, String) {
    let pool = PgPoolOptions::new().connect_lazy(url).expect("a valid url");
    let request = Request::builder()
        .method(method)
        .uri("/health")
        .body(Body::empty())
        .expect("a valid request");
    let response = app(pool).oneshot(request).await.expect("a response");
    let status = response.status();
    let body = to_bytes(response.into_body(), 1024).await.expect("a body");
    (status, String::from_utf8(body.to_vec()).expect("text"))
}

#[tokio::test]
async fn reports_ok_when_the_database_answers() {
    let (status, body) = ask(&database_url(), Method::GET).await;

    assert_eq!(status, StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(body, serde_json::json!({"status": "ok", "database": "ok"}));
}

#[tokio::test]
async fn reports_unavailable_when_the_database_is_unreachable() {
    let (status, body) = ask(NO_DATABASE, Method::GET).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(body.contains("unavailable"), "{body}");
}

#[tokio::test]
async fn answers_head_the_way_an_uptime_monitor_asks() {
    let (status, body) = ask(&database_url(), Method::HEAD).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_probe_follows_the_health_of_a_running_server() {
    for (url, healthy) in [(database_url(), true), (NO_DATABASE.into(), false)] {
        let pool = PgPoolOptions::new()
            .connect_lazy(&url)
            .expect("a valid url");
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let port = listener.local_addr().expect("an address").port();
        let server = tokio::spawn(async move { axum::serve(listener, app(pool)).await });

        let result = tokio::task::spawn_blocking(move || probe(port))
            .await
            .expect("the probe runs");

        assert_eq!(result.is_ok(), healthy, "{result:?}");
        server.abort();
    }
}
