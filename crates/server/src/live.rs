//! The HTTP side of rooms: make a day, then watch and change it over a
//! `WebSocket`.

use std::time::Duration;

use axum::{
    Json,
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tokio::time::{Instant, interval_at};
use uuid::Uuid;

use crate::{
    rooms::{Rooms, Seat},
    state::Command,
};

/// Commands are tiny. Anything longer is not one.
const LONGEST_MESSAGE: usize = 1024;
/// More drives than one screen draws at once.
const MOST_LEGS: usize = 200;
/// Keeps proxies from closing a quiet connection, and notices dead ones.
const PING: Duration = Duration::from_secs(30);

#[derive(Debug, Serialize)]
pub struct Created {
    id: Uuid,
}

#[derive(Serialize)]
struct Refused {
    r#type: &'static str,
    reason: String,
}

fn unavailable(error: &anyhow::Error) -> Response {
    tracing::error!(%error, "the database is not answering");
    StatusCode::SERVICE_UNAVAILABLE.into_response()
}

/// `POST /days`
pub async fn create(State(rooms): State<Rooms>) -> Response {
    match rooms.create().await {
        Ok(id) => (StatusCode::CREATED, Json(Created { id })).into_response(),
        Err(error) => unavailable(&error),
    }
}

#[derive(Debug, Deserialize)]
pub struct Legs {
    /// Pairs of sites, such as `0-5,5-12`.
    pairs: String,
}

/// `GET /legs?pairs=0-5,5-12`: the roads each drive follows.
pub async fn legs(State(rooms): State<Rooms>, Query(asked): Query<Legs>) -> Response {
    let sample = match rooms.sample().await {
        Ok(sample) => sample,
        Err(error) => return unavailable(&error),
    };
    let names: Vec<&str> = asked.pairs.split(',').collect();
    let pairs: Option<Vec<(usize, usize)>> = names
        .iter()
        .take(MOST_LEGS + 1)
        .map(|name| {
            let (from, to) = name.split_once('-')?;
            Some((from.parse().ok()?, to.parse().ok()?))
        })
        .collect();
    let shapes = pairs
        .filter(|pairs| pairs.len() <= MOST_LEGS)
        .and_then(|pairs| sample.shapes(&pairs));
    let Some(shapes) = shapes else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let by_name: BTreeMap<&str, _> = names.into_iter().zip(shapes).collect();
    // The roads never change while the server runs.
    let keep = [(header::CACHE_CONTROL, "public, max-age=3600")];
    (keep, Json(by_name)).into_response()
}

/// `GET /days/{id}/live`
pub async fn live(
    State(rooms): State<Rooms>,
    Path(id): Path<Uuid>,
    upgrade: WebSocketUpgrade,
) -> Response {
    match rooms.join(id).await {
        Ok(Some(seat)) => upgrade
            .max_message_size(LONGEST_MESSAGE)
            .on_upgrade(move |socket| sit(socket, seat)),
        // Said over the socket, since a browser cannot read why one was refused.
        Ok(None) => upgrade.on_upgrade(gone),
        Err(error) => unavailable(&error),
    }
}

/// Tell a screen that there is no such day, so that it stops asking.
async fn gone(mut socket: WebSocket) {
    let message = Message::text(r#"{"type":"gone"}"#);
    if socket.send(message).await.is_ok() {
        let _ = socket.send(Message::Close(None)).await;
    }
}

/// Serve one screen until it leaves.
async fn sit(mut socket: WebSocket, mut seat: Seat) {
    let mut ping = interval_at(Instant::now() + PING, PING);
    seat.snapshots.mark_changed();
    loop {
        let out = tokio::select! {
            changed = seat.snapshots.changed() => {
                if changed.is_err() {
                    return;
                }
                let snapshot = seat.snapshots.borrow_and_update().clone();
                Message::text(snapshot.as_ref())
            }
            incoming = socket.recv() => {
                let Some(Ok(message)) = incoming else { return };
                let Message::Text(text) = message else { continue };
                let outcome = match serde_json::from_str::<Command>(&text) {
                    Ok(command) => seat.send(command).await,
                    Err(_) => Err("That is not something Detour can do.".to_string()),
                };
                let Err(reason) = outcome else { continue };
                let refused = Refused { r#type: "refused", reason };
                let Ok(refused) = serde_json::to_string(&refused) else { return };
                Message::text(refused)
            }
            _ = ping.tick() => Message::Ping(Vec::new().into()),
        };
        if socket.send(out).await.is_err() {
            return;
        }
    }
}
