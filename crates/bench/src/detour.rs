//! The benchmark's rules, given to the search that repairs a day in the product.

use std::time::{Duration, Instant};

use detour_engine::search::{Problem, improve};

use crate::instance::Instance;

/// Worth more than any saving in distance: the rankings count vehicles first.
const VEHICLE: i64 = 1_000_000_000;
const UNPLACED: i64 = 1_000 * VEHICLE;
const IMPOSSIBLE: i64 = 1_000_000 * VEHICLE;

struct Rules<'a>(&'a Instance);

impl Problem for Rules<'_> {
    #[allow(clippy::cast_possible_truncation)] // distances are a few thousand
    fn cost(&self, _vehicle: usize, route: impl Iterator<Item = u32>) -> i64 {
        let instance = self.0;
        let depot = instance.customers[0];
        let (mut at, mut time, mut load, mut distance) = (0, depot.ready, 0, 0.0);
        for id in route {
            let id = id as usize;
            let customer = instance.customers[id];
            let leg = instance.distance(at, id);
            time = (time + leg).max(customer.ready);
            load += customer.demand;
            if time > customer.due || load > instance.capacity {
                return IMPOSSIBLE;
            }
            time += customer.service;
            distance += leg;
            at = id;
        }
        if at == 0 {
            return 0;
        }
        let home = instance.distance(at, 0);
        if time + home > depot.due {
            return IMPOSSIBLE;
        }
        VEHICLE + ((distance + home) * 1000.0).round() as i64
    }

    fn serves(&self, _vehicle: usize, _job: u32) -> bool {
        true
    }

    fn unplaced(&self, _job: u32) -> i64 {
        UNPLACED
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn deadline(&self, job: u32) -> u32 {
        self.0.customers[job as usize].due as u32
    }

    /// Near in place and in time.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn apart(&self, a: u32, b: u32) -> u64 {
        let (a, b) = (a as usize, b as usize);
        let waiting = (self.0.customers[a].ready - self.0.customers[b].ready).abs();
        ((self.0.distance(a, b) + waiting / 10.0) * 1000.0) as u64
    }
}

pub fn solve(instance: &Instance, limit: Duration) -> Vec<Vec<usize>> {
    let started = Instant::now();
    let vehicles: Vec<usize> = (0..instance.vehicles).collect();
    let customers = u32::try_from(instance.customers.len()).unwrap_or(u32::MAX);
    let draft = improve(
        &Rules(instance),
        &vehicles,
        vec![Vec::new(); instance.vehicles],
        (1..customers).collect(),
        1,
        || started.elapsed() < limit,
    );
    draft
        .tails
        .into_iter()
        .map(|route| route.into_iter().map(|id| id as usize).collect())
        .collect()
}
