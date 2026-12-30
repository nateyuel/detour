//! What repairs cost on real Bristol roads, and what the rebuilding search adds:
//! `cargo run --release -p detour-engine --example measure`.

mod sample;

use std::time::Instant;

use detour_engine::Search;
use detour_roads::Network;
use sample::broken;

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
