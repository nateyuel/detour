//! What repairs cost on real Bristol roads, and what the rebuilding search adds:
//! `cargo run --release -p detour-engine --example measure`.
//!
//! The days are samples: made-up jobs at real junctions.

use std::{collections::BTreeMap, time::Instant};

use detour_engine::{Day, Disruption, Engineer, Job, Search, Travel, at};
use detour_roads::{Junction, Network};

fn day(network: &Network, engineers: usize, jobs: u32, seed: usize) -> Day {
    let all: Vec<Junction> = network.junctions().collect();
    let sites: Vec<Junction> = (0..=jobs as usize)
        .map(|i| all[(seed * 6_151 + i * 7_919) % all.len()])
        .collect();
    let travel = Travel::new(&network.router().table(&sites));
    let team = (0..engineers)
        .map(|e| Engineer {
            name: format!("Engineer {e}"),
            heat_pumps: e % 3 == 0,
        })
        .collect();
    let jobs: BTreeMap<_, _> = (1..=jobs)
        .map(|id| {
            let n = id + u32::try_from(seed).unwrap_or(0);
            let from = at(8, 0) + (n % 8) * 3600;
            let job = Job {
                site: id as usize,
                duration: (35 + n % 4 * 10) * 60,
                from,
                to: from + 2 * 3600,
                heat_pump: n % 7 == 5,
            };
            (id, job)
        })
        .collect();
    Day::new(travel, 0, team, jobs)
}

/// A morning's plan, then a van lost mid-morning.
fn broken(network: &Network, engineers: usize, jobs: u32, seed: usize, search: Search) -> Day {
    let mut day = day(network, engineers, jobs, seed);
    let morning = day.plan(search);
    day.apply(&morning);
    day.advance(at(9, 30) + u32::try_from(seed % 5).unwrap_or(0) * 1800);
    day.disrupt(Disruption::VanOff {
        engineer: seed % engineers,
        until: None,
    });
    day
}

fn main() -> anyhow::Result<()> {
    let network = Network::bristol()?;
    let default = Search::default();

    for (engineers, jobs) in [(8, 46), (32, 200), (80, 500)] {
        let day = broken(&network, engineers, jobs, 1, default);
        let started = Instant::now();
        let repairs = day.repairs(default);
        println!(
            "{jobs} jobs, {engineers} engineers: {} repairs in {:?}",
            repairs.len(),
            started.elapsed()
        );
        if jobs > 46 {
            continue;
        }
        for plan in &repairs {
            let [missed, late, told, extra] = plan.score();
            println!(
                "  missed {missed}, late {late}, calls {told}, extra driving {} min",
                extra / 60
            );
        }
    }

    // The gentlest repair, with and without the rounds of rebuilding.
    let without = Search {
        rounds: 0,
        ..default
    };
    let mut sums = [[0; 4]; 2];
    let scenarios = 40;
    for seed in 0..scenarios {
        let day = broken(&network, 8, 46, seed, default);
        for (sum, search) in sums.iter_mut().zip([without, default]) {
            let score = day.repairs(search)[0].score();
            sum.iter_mut().zip(score).for_each(|(s, x)| *s += x);
        }
    }
    for (name, [missed, late, told, extra]) in
        ["insert and swap", "with rebuilding"].iter().zip(sums)
    {
        println!(
            "{name}, {scenarios} breakdowns: missed {missed}, late {late}, calls {told}, extra driving {} min",
            extra / 60
        );
    }
    Ok(())
}
