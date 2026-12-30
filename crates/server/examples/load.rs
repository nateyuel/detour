//! Many visitors at once, each with a day on two screens, reporting breakdowns and
//! applying repairs:
//!
//!     cargo run --release -p detour-server --example load -- ws://localhost:8200 50
//!
//! Every visitor has an address of its own, so run it straight against the server and
//! not through the proxy. Prints how long a screen waits to see what it asked for.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

const ROUNDS: usize = 5;
/// People read before they press the next button.
const THINKING: Duration = Duration::from_secs(2);

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn open(base: &str, id: &str, address: &str) -> Result<Socket> {
    let mut request = format!("{base}/days/{id}/live").into_client_request()?;
    let headers = request.headers_mut();
    headers.insert("x-forwarded-for", address.parse()?);
    Ok(connect_async(request).await?.0)
}

/// The next state of the day.
async fn next(socket: &mut Socket) -> Result<Value> {
    loop {
        let message = tokio::time::timeout(Duration::from_mins(1), socket.next());
        let message = message.await.context("silence")?.context("closed")??;
        let Message::Text(text) = message else {
            continue;
        };
        let value: Value = serde_json::from_str(&text)?;
        match value["type"].as_str() {
            Some("state") => return Ok(value),
            Some("here") => {}
            _ => bail!("refused: {value}"),
        }
    }
}

/// Send a command, and time it until both screens show the result.
async fn ask(screens: &mut [Socket; 2], command: Value) -> Result<(Value, Duration)> {
    let began = Instant::now();
    screens[0].send(Message::text(command.to_string())).await?;
    let [desk, phone] = screens;
    let (day, other) = tokio::try_join!(next(desk), next(phone))?;
    if day != other {
        bail!("two screens differ");
    }
    Ok((day, began.elapsed()))
}

async fn visit(base: String, number: usize) -> Result<Vec<(&'static str, Duration)>> {
    // Arrive over a few seconds rather than in one instant.
    tokio::time::sleep(Duration::from_millis(number as u64 * 5000 / 100)).await;
    let address = format!("10.0.{}.{}", number / 250, number % 250 + 1);
    let http = base.replacen("ws", "http", 1);
    let mut took = Vec::new();
    let began = Instant::now();
    let made = reqwest::Client::new()
        .post(format!("{http}/days"))
        .header("x-forwarded-for", &address)
        .send()
        .await?
        .error_for_status()?;
    let made: Value = made.json().await?;
    let id = made["id"].as_str().context("an id")?;
    let mut screens = [
        open(&base, id, &address).await?,
        open(&base, id, &address).await?,
    ];
    for screen in &mut screens {
        next(screen).await?;
    }
    took.push(("open", began.elapsed()));

    for round in 0..ROUNDS {
        let engineer = (number + round) % 8;
        let command = json!({"type": "van_off", "engineer": engineer, "until": null});
        let (day, time) = ask(&mut screens, command).await?;
        took.push(("repair", time));
        tokio::time::sleep(THINKING).await;
        let proposal = &day["proposal"]["id"];
        let command = json!({"type": "apply", "proposal": proposal, "option": 0});
        took.push(("apply", ask(&mut screens, command).await?.1));
        tokio::time::sleep(THINKING).await;
        took.push(("undo", ask(&mut screens, json!({"type": "undo"})).await?.1));
        tokio::time::sleep(THINKING).await;
    }
    Ok(took)
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let base = args
        .next()
        .context("say where, such as ws://localhost:8200")?;
    let visitors: usize = args.next().context("say how many visitors")?.parse()?;

    let all: Vec<_> = (0..visitors)
        .map(|number| tokio::spawn(visit(base.clone(), number)))
        .collect();
    let (mut took, mut failed) = (Vec::new(), 0);
    for one in all {
        match one.await? {
            Ok(times) => took.extend(times),
            Err(error) => {
                failed += 1;
                println!("a visitor failed: {error:#}");
            }
        }
    }

    println!("{visitors} visitors, two screens each, {failed} failed");
    for what in ["open", "repair", "apply", "undo"] {
        let mut times: Vec<_> = took.iter().filter(|t| t.0 == what).map(|t| t.1).collect();
        times.sort();
        let at = |percent: usize| {
            let index = (times.len() * percent / 100).min(times.len().saturating_sub(1));
            times.get(index).map_or(0, Duration::as_millis)
        };
        println!(
            "{what:7} {:5} times, typical {:4} ms, 95 in 100 under {:4} ms, slowest {:4} ms",
            times.len(),
            at(50),
            at(95),
            at(100)
        );
    }
    Ok(())
}
