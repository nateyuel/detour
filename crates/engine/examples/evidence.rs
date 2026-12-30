//! Writes the two engine results that the Evidence page shows:
//! `cargo run --release -p detour-engine --example evidence`.

mod sample;

use std::{fmt::Write, fs, path::Path, time::Instant};

use detour_engine::Search;
use detour_roads::Network;
use sample::broken;

const BREAKDOWNS: usize = 100;
const TIMED: usize = 15;

fn main() -> anyhow::Result<()> {
    let network = Network::bristol()?;
    let search = Search::default();
    let results = Path::new(env!("CARGO_MANIFEST_DIR")).join("results");
    fs::create_dir_all(&results)?;

    let mut out = String::from("jobs\tengineers\tseed\trepairs\tmilliseconds\n");
    for (engineers, jobs) in [(8, 46), (32, 200), (80, 500)] {
        for seed in 0..TIMED {
            let day = broken(&network, engineers, jobs, seed, search);
            let started = Instant::now();
            let repairs = day.repairs(search).len();
            let took = started.elapsed().as_millis();
            writeln!(out, "{jobs}\t{engineers}\t{seed}\t{repairs}\t{took}")?;
        }
    }
    fs::write(results.join("timing.tsv"), out)?;

    // Detour solves five times for its choices, so planning again gets five times the
    // rounds. Both see the same roads, promises and rules.
    let again = Search {
        rounds: search.rounds * 5,
        ..search
    };
    let mut out = String::from("seed\tplan\tmissed\tlate\tcalls\textra_driving_seconds\n");
    for seed in 0..BREAKDOWNS {
        let day = broken(&network, 8, 46, seed, search);
        let repairs = day.repairs(search);
        let least = repairs.iter().min_by_key(|plan| {
            let [missed, late, told, extra] = plan.score();
            (missed, late, extra, told)
        });
        let scratch = day.replan(again);
        for (name, plan) in [
            ("fewest-calls", repairs.first()),
            ("least-driving", least),
            ("from-scratch", Some(&scratch)),
        ] {
            let Some(plan) = plan else { continue };
            let [missed, late, told, extra] = plan.score();
            writeln!(out, "{seed}\t{name}\t{missed}\t{late}\t{told}\t{extra}")?;
        }
    }
    fs::write(results.join("disturbance.tsv"), out)?;
    Ok(())
}
