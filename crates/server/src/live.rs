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
use detour_engine::Time;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use tokio::time::{Instant, interval_at};
use uuid::Uuid;

use crate::{
    intake::{self, Trouble},
    limits::{Limits, Pace, Use, Visitor},
    models::Models,
    rooms::{Rooms, Seat},
    state::Command,
};

/// Commands are tiny. Anything longer is not one.
const LONGEST_MESSAGE: usize = 1024;
/// More drives than one screen draws at once.
const MOST_LEGS: usize = 200;
/// How often a quiet connection says it is still there. A page cannot see a
/// `WebSocket` ping, so this is an ordinary message: a screen that stops hearing it
/// knows that what it shows may be old.
const BEAT: Duration = Duration::from_secs(10);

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
pub async fn create(
    State(rooms): State<Rooms>,
    State(limits): State<Limits>,
    visitor: Visitor,
) -> Response {
    if !limits.allow(Use::NewDay, visitor) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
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
pub async fn legs(
    State(rooms): State<Rooms>,
    State(limits): State<Limits>,
    visitor: Visitor,
    Query(asked): Query<Legs>,
) -> Response {
    if !limits.allow(Use::Roads, visitor) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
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

const SILENT: &str = "Typed messages cannot be read right now. The buttons do the same.";

/// The one part of a snapshot that reading a message needs.
#[derive(Deserialize)]
struct Moment {
    now: Time,
}

/// `POST /days/{id}/read`: what a typed message says, as a form to confirm. It
/// changes nothing.
pub async fn read(
    State(rooms): State<Rooms>,
    State(models): State<Models>,
    State(limits): State<Limits>,
    visitor: Visitor,
    Path(id): Path<Uuid>,
    text: String,
) -> Response {
    let refuse = |status, reason: &str| (status, Json(json!({"reason": reason}))).into_response();
    let (seat, sample) = match (rooms.join(id).await, rooms.sample().await) {
        (Ok(Some(seat)), Ok(sample)) => (seat, sample),
        (Ok(None), _) => return refuse(StatusCode::NOT_FOUND, "This day has ended."),
        (Err(error), _) | (_, Err(error)) => return unavailable(&error),
    };
    let snapshot = seat.snapshots.borrow().clone();
    let Ok(Moment { now }) = serde_json::from_str(&snapshot) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let text = match intake::tidy(&text) {
        Ok(text) => text,
        Err(Trouble::Unreadable(reason)) => {
            return refuse(StatusCode::UNPROCESSABLE_ENTITY, &reason);
        }
        Err(Trouble::Unavailable) => return refuse(StatusCode::SERVICE_UNAVAILABLE, SILENT),
    };
    if !limits.allow(Use::Message, visitor) {
        return refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "One moment. Try again in a minute.",
        );
    }
    if !limits.allow(Use::MessageToday, visitor) {
        let reason = "That is all the messages the demo reads for one visitor today. The \
                      buttons do the same.";
        return refuse(StatusCode::TOO_MANY_REQUESTS, reason);
    }
    if let Some(most) = limits.messages_a_day() {
        match rooms.count_message(most).await {
            Ok(true) => {}
            Ok(false) => {
                let reason = "The demo has read all the messages it can today. The buttons do \
                              the same.";
                return refuse(StatusCode::TOO_MANY_REQUESTS, reason);
            }
            Err(error) => return unavailable(&error),
        }
    }
    let team: Vec<&str> = sample.day.team().iter().map(|m| m.name.as_str()).collect();
    match intake::read(&models, text, &team, now).await {
        Ok(form) => Json(form).into_response(),
        Err(Trouble::Unreadable(reason)) => refuse(StatusCode::UNPROCESSABLE_ENTITY, &reason),
        Err(Trouble::Unavailable) => refuse(StatusCode::SERVICE_UNAVAILABLE, SILENT),
    }
}

/// `GET /days/{id}/live`
pub async fn live(
    State(rooms): State<Rooms>,
    State(limits): State<Limits>,
    visitor: Visitor,
    Path(id): Path<Uuid>,
    upgrade: WebSocketUpgrade,
) -> Response {
    // Held for as long as the socket is open.
    let Some(screen) = limits.screen(visitor) else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let pace = limits.pace();
    match rooms.join(id).await {
        Ok(Some(seat)) => {
            upgrade
                .max_message_size(LONGEST_MESSAGE)
                .on_upgrade(move |socket| async move {
                    sit(socket, seat, pace).await;
                    drop(screen);
                })
        }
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
async fn sit(mut socket: WebSocket, mut seat: Seat, mut pace: Pace) {
    let mut beat = interval_at(Instant::now() + BEAT, BEAT);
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
                    Ok(_) if !pace.allow() => Err("One thing at a time, please.".to_string()),
                    Ok(command) => seat.send(command).await,
                    Err(_) => Err("That is not something Detour can do.".to_string()),
                };
                let Err(reason) = outcome else { continue };
                let refused = Refused { r#type: "refused", reason };
                let Ok(refused) = serde_json::to_string(&refused) else { return };
                Message::text(refused)
            }
            _ = beat.tick() => Message::text(r#"{"type":"here"}"#),
        };
        if socket.send(out).await.is_err() {
            return;
        }
    }
}
