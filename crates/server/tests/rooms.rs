//! Two screens on one day, through random changes and dropped connections, then a
//! server restart. Needs the database from `docker compose up -d db`.

use std::{sync::Arc, time::Duration};

use axum::{body::Body, http::Request};
use detour_server::{app, rooms::Rooms, state::Command, store};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::{
    net::{TcpListener, TcpStream},
    task::JoinHandle,
    time::timeout,
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

fn database_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://detour:detour@localhost:5433/detour".into())
}

fn database() -> PgPool {
    PgPoolOptions::new()
        .connect_lazy(&database_url())
        .expect("a valid url")
}

async fn serve() -> (String, JoinHandle<()>) {
    let pool = database();
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
    let address = listener.local_addr().expect("an address");
    let server = tokio::spawn(async move {
        axum::serve(listener, app(pool)).await.expect("serving");
    });
    (address.to_string(), server)
}

/// Make a day the way a browser would.
async fn create(address: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = TcpStream::connect(address).await.expect("a connection");
    let request =
        "POST /days HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    stream.write_all(request.as_bytes()).await.expect("sent");
    let mut reply = String::new();
    stream.read_to_string(&mut reply).await.expect("an answer");
    assert!(reply.starts_with("HTTP/1.1 201"), "{reply}");
    assert!(!reply.contains("access-control-allow-origin"), "{reply}");
    let body = reply.split("\r\n\r\n").nth(1).expect("a body");
    let body: Value = serde_json::from_str(body).expect("json");
    body["id"].as_str().expect("an id").to_string()
}

struct Screen {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    /// The last day it was shown.
    day: Value,
}

impl Screen {
    async fn open(address: &str, id: &str) -> Self {
        let url = format!("ws://{address}/days/{id}/live");
        let (socket, _) = connect_async(url).await.expect("a seat");
        let mut screen = Self {
            socket,
            day: Value::Null,
        };
        screen.read().await;
        screen
    }

    /// Take the next message: a day, or a refusal's reason.
    async fn read(&mut self) -> Option<String> {
        loop {
            let next = timeout(Duration::from_secs(20), self.socket.next()).await;
            let message = next.expect("in time").expect("open").expect("readable");
            let Message::Text(text) = message else {
                continue;
            };
            let value: Value = serde_json::from_str(&text).expect("json");
            if value["type"] == "here" {
                continue;
            }
            if value["type"] == "refused" {
                return Some(value["reason"].as_str().expect("a reason").to_string());
            }
            self.day = value;
            return None;
        }
    }

    /// Ask for a change and wait to see it, or to be told why not.
    async fn ask(&mut self, command: &Value) -> Option<String> {
        let before = self.version();
        let text = command.to_string();
        self.socket.send(Message::text(text)).await.expect("sent");
        loop {
            if let Some(reason) = self.read().await {
                return Some(reason);
            }
            if self.version() > before {
                return None;
            }
        }
    }

    /// Read until this screen has seen `version`.
    async fn catch_up(&mut self, version: u64) {
        while self.version() < version {
            assert_eq!(self.read().await, None);
        }
    }

    fn version(&self) -> u64 {
        self.day["version"].as_u64().unwrap_or(0)
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn command(random: &mut Random, day: &Value) -> Value {
    let proposal = day["proposal"]["id"].as_u64();
    let options = day["proposal"]["options"].as_array().map_or(1, Vec::len);
    // Sometimes a proposal that is no longer there, as a slow screen would send.
    let id = proposal.unwrap_or(1) - u64::from(random.below(8) == 0);
    let engineer = random.below(8);
    // A visit nobody has set off for, so that asking to keep its time can work.
    let now = day["now"].as_u64().expect("a time");
    let waiting: Vec<u64> = day["stops"]
        .as_object()
        .expect("stops")
        .iter()
        .filter(|(_, stop)| stop["depart"].as_u64() > Some(now))
        .map(|(id, _)| id.parse().expect("a number"))
        .collect();
    let any = 1 + random.below(46);
    let job = waiting
        .get(usize::try_from(any).unwrap() % waiting.len().max(1))
        .copied()
        .unwrap_or(any);
    // With a time pinned, sometimes let it go again while the repair is open.
    if let Some(pinned) = day["proposal"]["pins"][0].as_u64()
        && random.below(3) == 0
    {
        return json!({"type": "unpin", "job": pinned});
    }
    match random.below(10) {
        0 => json!({"type": "van_off", "engineer": engineer, "until": null}),
        1 => json!({"type": "running_late", "engineer": engineer, "minutes": 5 + random.below(60)}),
        2 => json!({"type": "urgent_call"}),
        3 | 8 => json!({"type": "pin", "job": job}),
        4 | 5 => json!({"type": "apply", "proposal": id,
                        "option": random.below(options as u64)}),
        6 => json!({"type": "discard", "proposal": id}),
        7 => json!({"type": "undo"}),
        _ => json!({"type": "advance", "minutes": 1 + random.below(20)}),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_screens_stay_identical_and_a_restart_changes_nothing() {
    let (address, server) = serve().await;
    let id = create(&address).await;
    let mut screens = [
        Screen::open(&address, &id).await,
        Screen::open(&address, &id).await,
    ];
    assert_eq!(screens[0].day, screens[1].day);
    let random = &mut Random(0x5eed);
    let (mut accepted, mut refused) = (0, 0);
    let mut kinds = std::collections::BTreeSet::new();

    for _ in 0..200 {
        let who = usize::try_from(random.below(2)).unwrap();
        let ask = command(random, &screens[who].day);
        if screens[who].ask(&ask).await.is_some() {
            refused += 1;
        } else {
            accepted += 1;
            kinds.insert(ask["type"].as_str().unwrap().to_string());
        }
        let version = screens[who].version();
        screens[1 - who].catch_up(version).await;
        assert_eq!(screens[0].day, screens[1].day, "after {ask}");

        // A screen drops out and comes back to the day as it is now.
        if random.below(10) == 0 {
            let back = Screen::open(&address, &id).await;
            assert_eq!(back.day, screens[who].day);
            screens[1 - who] = back;
        }
    }
    assert!(
        accepted > 60 && refused > 10,
        "{accepted} accepted, {refused} refused"
    );
    assert_eq!(kinds.len(), 9, "every kind of change happened: {kinds:?}");

    let before = Arc::new(screens[0].day.clone());
    drop(screens);
    server.abort();
    let (address, server) = serve().await;
    assert_eq!(
        Screen::open(&address, &id).await.day,
        *before,
        "after a restart"
    );
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn each_day_is_its_own_and_an_unknown_one_is_not_found() {
    let (address, server) = serve().await;
    let (first, second) = (create(&address).await, create(&address).await);
    let mut screen = Screen::open(&address, &first).await;
    let other = Screen::open(&address, &second).await;

    assert_eq!(screen.ask(&json!({"type": "urgent_call"})).await, None);

    assert_eq!(Screen::open(&address, &second).await.day, other.day);
    let unknown = format!("ws://{address}/days/00000000-0000-4000-8000-000000000000/live");
    let (mut socket, _) = connect_async(unknown).await.expect("a socket");
    let said = socket.next().await.expect("open").expect("readable");
    assert_eq!(
        said.into_text().expect("text").as_str(),
        r#"{"type":"gone"}"#
    );
    let nonsense = screen.ask(&json!({"type": "drop_tables"})).await;
    assert_eq!(
        nonsense.as_deref(),
        Some("That is not something Detour can do.")
    );
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_save_that_goes_wrong_reloads_the_day_instead_of_jamming_it() {
    let pool = database();
    let rooms = Rooms::new(pool.clone());
    let id = rooms.create().await.expect("a day");
    let mut seat = rooms.join(id).await.expect("a room").expect("a day");

    // As if this had been saved and only the answer was lost.
    store::append(&pool, id, 1, Command::UrgentCall)
        .await
        .expect("saved");
    let reason = seat.send(Command::UrgentCall).await.expect_err("a clash");
    assert!(reason.starts_with("That may not have been saved"));
    let closed = timeout(Duration::from_secs(5), seat.snapshots.changed()).await;
    assert!(closed.expect("in time").is_err(), "the screen is let go");

    let seat = rooms.join(id).await.expect("a room").expect("a day");
    let day: Value = serde_json::from_str(&seat.snapshots.borrow()).expect("json");
    assert_eq!(day["version"], 1);
    assert_eq!(seat.send(Command::UrgentCall).await, Ok(()));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_old_event_that_no_longer_applies_does_not_stop_the_day() {
    let pool = database();
    let rooms = Rooms::new(pool.clone());
    let id = rooms.create().await.expect("a day");
    store::append(&pool, id, 1, Command::Undo)
        .await
        .expect("saved");

    let seat = rooms.join(id).await.expect("a room").expect("a day");

    assert_eq!(seat.send(Command::UrgentCall).await, Ok(()));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_web_app_may_read_a_new_day_from_another_address() {
    use tower::ServiceExt;
    let router = app(database());
    let ask = |origin: &str| {
        let request = Request::post("/days").header("origin", origin);
        router
            .clone()
            .oneshot(request.body(Body::empty()).expect("a request"))
    };

    let ours = ask("http://localhost:3200").await.expect("an answer");
    let other = ask("https://example.com").await.expect("an answer");

    let allowed = "access-control-allow-origin";
    assert_eq!(ours.headers()[allowed], "http://localhost:3200");
    assert_eq!(other.status(), 403);
}

#[tokio::test(flavor = "multi_thread")]
async fn road_shapes_are_given_for_known_sites_only() {
    use tower::ServiceExt;
    let router = app(database());
    let ask = |pairs: &str| {
        let request =
            Request::get(format!("/legs?pairs={pairs}")).header("origin", "http://localhost:3200");
        let request = request.header("accept-encoding", "gzip");
        router
            .clone()
            .oneshot(request.body(Body::empty()).expect("a request"))
    };

    let good = ask("0-1,1-2").await.expect("an answer");
    assert_eq!(good.status(), 200);
    assert!(good.headers().contains_key("access-control-allow-origin"));
    assert_eq!(good.headers()["content-encoding"], "gzip");
    // A cache must keep one copy for each of these, not hand gzip to everyone.
    let vary: Vec<_> = good.headers().get_all("vary").iter().collect();
    assert_eq!(vary, ["accept-encoding", "origin"]);
    let too_many = vec!["0-1"; 201].join(",");
    for bad in ["0-999", "1", "a-b", "", too_many.as_str()] {
        assert_eq!(ask(bad).await.expect("an answer").status(), 400, "{bad}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_quiet_day_still_says_it_is_there() {
    let (address, server) = serve().await;
    let id = create(&address).await;
    let mut screen = Screen::open(&address, &id).await;

    let next = timeout(Duration::from_secs(15), screen.socket.next()).await;

    let said = next.expect("in time").expect("open").expect("readable");
    assert_eq!(
        said.into_text().expect("text").as_str(),
        r#"{"type":"here"}"#
    );
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn another_site_cannot_watch_a_day() {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let (address, server) = serve().await;
    let id = create(&address).await;
    let ask = async |origin: &str| {
        let url = format!("ws://{address}/days/{id}/live");
        let mut request = url.into_client_request().expect("a request");
        let origin = origin.parse().expect("a header");
        request.headers_mut().insert("origin", origin);
        connect_async(request).await.is_ok()
    };

    assert!(ask("http://localhost:3200").await);
    assert!(!ask("https://example.com").await);
    server.abort();
}
