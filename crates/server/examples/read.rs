//! Measures how well a real model reads the labelled messages:
//!
//!     cargo run -p detour-server --example read -- groq
//!     cargo run -p detour-server --example read -- gemini
//!
//! Uses the keys in the environment, one provider at a time and slowly enough for a
//! free plan. Prints a line for each miss, then the totals.

use std::time::Duration;

use anyhow::{Context, Result, ensure};
use detour_engine::at;
use detour_server::{
    intake::{Event, Field, Form, Trouble, read},
    models::{Models, providers},
};

const MESSAGES: &str = include_str!("../data/messages.tsv");
const TEAM: [&str; 8] = [
    "Priya", "Sam", "Owen", "Leila", "Tomasz", "Grace", "Dev", "Nia",
];

/// A form written the way the labels are.
fn row(form: &Form) -> String {
    let show = |field, value: Option<String>, otherwise: &str| {
        if form.missing.contains(&field) {
            "?".to_string()
        } else {
            value.unwrap_or_else(|| otherwise.to_string())
        }
    };
    let engineer = form.engineer.map(|e| TEAM[e].to_string());
    let until = form
        .until
        .map(|t| format!("{:02}:{:02}", t / 3600, t / 60 % 60));
    let (event, until_blank) = match form.event {
        Event::VanOff => ("van_off", "day"),
        Event::RunningLate => ("running_late", "-"),
        Event::UrgentCall => ("urgent_call", "-"),
    };
    let minutes = form.minutes.map(|m| m.to_string());
    [
        event.to_string(),
        show(Field::Engineer, engineer, "-"),
        show(Field::Minutes, minutes, "-"),
        show(Field::Until, until, until_blank),
    ]
    .join("\t")
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().init();
    let name = std::env::args().nth(1).context("say groq or gemini")?;
    let mut chosen = providers(|name| std::env::var(name).ok());
    chosen.retain(|p| p.name == name);
    ensure!(!chosen.is_empty(), "there is no key for {name}");
    println!("{name}, {}", chosen[0].model);
    let models = Models::new(chosen);

    let (mut right, mut wrong, mut blank, mut silent) = (0, 0, 0, 0);
    let mut took = Vec::new();
    for line in MESSAGES.lines().filter(|line| !line.starts_with('#')) {
        let (text, label) = line.split_once('\t').context("a label")?;
        // Ten requests a minute is the least that either free plan allows.
        tokio::time::sleep(Duration::from_millis(6500)).await;
        let began = std::time::Instant::now();
        let given = match read(&models, text, &TEAM, at(11, 4)).await {
            Ok(form) => row(&form),
            Err(Trouble::Unreadable(_)) => "refuse\t-\t-\t-".to_string(),
            Err(Trouble::Unavailable) => {
                silent += 1;
                println!("no answer   {text}");
                continue;
            }
        };
        took.push(began.elapsed());
        if given == label {
            right += 1;
            continue;
        }
        // Asking the person is a nuisance. Telling them something false is worse.
        let asks = given.starts_with("refuse")
            || given
                .split('\t')
                .zip(label.split('\t'))
                .all(|(g, l)| g == l || g == "?");
        *(if asks { &mut blank } else { &mut wrong }) += 1;
        let kind = if asks { "asked more " } else { "WRONG      " };
        println!("{kind} {text}\n    label {label}\n    given {given}");
    }
    took.sort();
    let middle = took.get(took.len() / 2).copied().unwrap_or_default();
    println!(
        "{right} right, {blank} asked for more than needed, {wrong} wrong, {silent} without an \
         answer. Half took under {} ms.",
        middle.as_millis()
    );
    Ok(())
}
