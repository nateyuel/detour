//! Sample days for measuring: made-up jobs at real junctions in Bristol.

use std::collections::BTreeMap;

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
pub fn broken(network: &Network, engineers: usize, jobs: u32, seed: usize, search: Search) -> Day {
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
