//! Reading typed messages with stand-in providers, so no key or network is needed.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use axum::{Json, Router, body::Body, http::Request, http::StatusCode, routing::post};
use detour_server::{
    models::{Models, Provider},
    rooms::Rooms,
    routes,
};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tower::ServiceExt;

/// A provider that always gives this answer, and counts how often it is asked.
async fn provider(status: StatusCode, content: &str) -> (Provider, Arc<AtomicUsize>) {
    let asked = Arc::new(AtomicUsize::new(0));
    let body = json!({"choices": [{"message": {"content": content}}]});
    let count = Arc::clone(&asked);
    let answer = post(move |Json(request): Json<Value>| async move {
        count.fetch_add(1, Ordering::SeqCst);
        assert_eq!(request["response_format"]["json_schema"]["strict"], true);
        (status, Json(body))
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
    let url = format!("http://{}", listener.local_addr().expect("an address"));
    let router = Router::new().route("/chat/completions", answer);
    tokio::spawn(async move { axum::serve(listener, router).await });
    let provider = Provider {
        name: "stand-in",
        url,
        model: "none".into(),
        key: "none".into(),
        effort: "low",
    };
    (provider, asked)
}

fn database() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://detour:detour@localhost:5433/detour".into())
}

/// Send a message about a new day, and return the status and the answer.
async fn read(providers: Vec<Provider>, text: &str) -> (StatusCode, Value) {
    let url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://detour:detour@localhost:5433/detour".into());
    let pool = PgPoolOptions::new()
        .connect_lazy(&url)
        .expect("a valid url");
    let rooms = Rooms::new(pool.clone());
    let id = rooms.create().await.expect("a day");
    let router = routes(pool, rooms, Models::new(providers), Vec::new());
    let request = Request::post(format!("/days/{id}/read"));
    let request = request
        .body(Body::from(text.to_string()))
        .expect("a request");
    let response = router.oneshot(request).await.expect("an answer");
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 4096).await;
    let body = serde_json::from_slice(&body.expect("a body")).expect("json");
    (status, body)
}

const OWEN: &str = r#"{"event":"van_off","engineer":"Owen","minutes":null,"until":"14:00"}"#;

#[tokio::test]
async fn a_message_becomes_a_form() {
    let (model, _) = provider(StatusCode::OK, OWEN).await;

    let (status, form) = read(vec![model], "Owen is out until 2pm").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        form,
        json!({"event": "van_off", "engineer": 2, "minutes": null, "until": 14 * 3600,
               "missing": []})
    );
}

#[tokio::test]
async fn the_second_provider_steps_in_when_the_first_fails_or_babbles() {
    for (status, content) in [
        (StatusCode::TOO_MANY_REQUESTS, OWEN),
        (StatusCode::OK, "Sure! Owen is out."),
    ] {
        let (first, asked) = provider(status, content).await;
        let (second, _) = provider(StatusCode::OK, OWEN).await;

        let (status, form) = read(vec![first, second], "Owen is out until 2pm").await;

        assert_eq!((status, &form["engineer"]), (StatusCode::OK, &json!(2)));
        assert_eq!(asked.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn without_a_model_it_says_to_use_the_buttons() {
    let (status, body) = read(Vec::new(), "Owen is out until 2pm").await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(body["reason"].as_str().unwrap().contains("buttons"));
}

#[tokio::test]
async fn an_empty_or_endless_message_never_reaches_a_model() {
    let (model, asked) = provider(StatusCode::OK, OWEN).await;

    for text in ["  ", &"Owen ".repeat(100)] {
        let (status, _) = read(vec![model.clone()], text).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_day_that_is_gone_says_so_without_asking_a_model() {
    let (model, asked) = provider(StatusCode::OK, OWEN).await;
    let pool = PgPoolOptions::new()
        .connect_lazy(&database())
        .expect("a valid url");
    let rooms = Rooms::new(pool.clone());
    let router = routes(pool, rooms, Models::new(vec![model]), Vec::new());
    let request = Request::post("/days/00000000-0000-4000-8000-000000000000/read");
    let request = request.body(Body::from("Owen is out")).expect("a request");

    let response = router.oneshot(request).await.expect("an answer");

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}
