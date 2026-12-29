//! Finding repairs: put waiting jobs where they hurt least, then improve by moving,
//! swapping, and tearing out small groups to place them again.

use std::collections::BTreeMap;

use crate::{
    day::{Day, JobId, SHIFT_END, Stop, Time},
    schedule::{Start, TOLD_AFTER},
};

// Costs are in seconds of driving: what each thing is worth in time behind a wheel.
const LATE_SECOND: i64 = 5;
const LATE_VISIT: i64 = 40 * 60;
const PIN_BROKEN: i64 = 900 * 60;
/// Leaving a job for another day. A placement dearer than this is not worth it.
const MISSED: i64 = 600 * 60;
/// Spreads the morning's work across the team.
const BALANCE: i64 = 132;
/// How much each call to a customer is worth, for each of the repairs tried.
const CALL_WEIGHTS: [i64; 5] = [0, 5 * 60, 12 * 60, 30 * 60, 90 * 60];

/// How hard to look. The same settings always give the same answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Search {
    /// Rounds of tearing out a few jobs and placing them again.
    pub rounds: u32,
    pub seed: u64,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            rounds: 300,
            seed: 1,
        }
    }
}

/// A proposed schedule and what it would mean.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub routes: Vec<Vec<JobId>>,
    pub stops: BTreeMap<JobId, Stop>,
    /// Jobs nobody can do today.
    pub missed: Vec<JobId>,
    /// Customers whose visit moves, by the new start time.
    pub told: Vec<JobId>,
    /// Driving left in the day, in seconds.
    pub driving: Time,
    /// Driving this adds over the day as it was, in seconds.
    pub extra_driving: i64,
    /// Visits that start after their promised window.
    pub late: usize,
}

impl Plan {
    /// Lower is better on every count.
    #[must_use]
    pub fn score(&self) -> [i64; 4] {
        let count = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
        [
            count(self.missed.len()),
            count(self.late),
            count(self.told.len()),
            self.extra_driving,
        ]
    }
}

/// Small, fast and repeatable. Quality of randomness hardly matters here.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).unwrap_or(0)
    }
}

/// The part of each route that can still change, and the jobs left over.
#[derive(Clone)]
struct Draft {
    tails: Vec<Vec<JobId>>,
    missed: Vec<JobId>,
}

struct Solver<'a> {
    day: &'a Day,
    starts: Vec<Start>,
    /// Engineers who can still take work.
    can: Vec<usize>,
    call_weight: i64,
    balance: i64,
}

/// Where a job would go, and what that adds to the cost.
#[derive(Clone, Copy)]
struct Spot {
    added: i64,
    engineer: usize,
    at: usize,
}

impl Solver<'_> {
    /// What one engineer's remaining visits cost.
    fn cost(&self, engineer: usize, tail: impl Iterator<Item = JobId>) -> i64 {
        let day = self.day;
        let mut cost = 0;
        let mut visits = 0;
        let (driving, home) = day.run(engineer, &self.starts[engineer], tail, |id, stop| {
            visits += 1;
            let job = day.jobs[&id];
            if job.heat_pump && !day.team[engineer].heat_pumps {
                cost += 100 * MISSED;
            }
            let late = stop.start.saturating_sub(job.to);
            if late > 0 {
                cost += i64::from(late) * LATE_SECOND + LATE_VISIT;
            }
            if day.changed(id, stop) {
                cost += self.call_weight;
            }
            if let Some(&pinned) = day.pins.get(&id)
                && pinned.abs_diff(stop.start) > TOLD_AFTER
            {
                cost += PIN_BROKEN;
            }
        });
        let overtime = i64::from(home.saturating_sub(SHIFT_END));
        cost + i64::from(driving) + overtime * 3 / 2 + self.balance * visits * visits
    }

    fn route_cost(&self, engineer: usize, tail: &[JobId]) -> i64 {
        self.cost(engineer, tail.iter().copied())
    }

    fn total(&self, draft: &Draft) -> i64 {
        let routes: i64 = self
            .can
            .iter()
            .map(|&e| self.route_cost(e, &draft.tails[e]))
            .sum();
        routes + draft.missed.iter().map(|&id| self.leaving(id)).sum::<i64>()
    }

    /// Dropping a pinned job breaks the promise as well.
    fn leaving(&self, id: JobId) -> i64 {
        if self.day.pins.contains_key(&id) {
            MISSED + PIN_BROKEN
        } else {
            MISSED
        }
    }

    /// The best place for `id` in one route.
    fn best_in(&self, engineer: usize, tail: &[JobId], id: JobId) -> Option<Spot> {
        if self.day.jobs[&id].heat_pump && !self.day.team[engineer].heat_pumps {
            return None;
        }
        let base = self.route_cost(engineer, tail);
        (0..=tail.len())
            .map(|at| {
                let with = tail[..at]
                    .iter()
                    .copied()
                    .chain([id])
                    .chain(tail[at..].iter().copied());
                Spot {
                    added: self.cost(engineer, with) - base,
                    engineer,
                    at,
                }
            })
            .min_by_key(|spot| spot.added)
    }

    /// Place the waiting jobs, always the one that would lose most by waiting.
    fn insert(&self, draft: &mut Draft, mut waiting: Vec<JobId>) {
        // For each waiting job, its best place with each engineer.
        let mut spots: Vec<Vec<Option<Spot>>> = waiting
            .iter()
            .map(|&id| {
                self.can
                    .iter()
                    .map(|&e| self.best_in(e, &draft.tails[e], id))
                    .collect()
            })
            .collect();
        while !waiting.is_empty() {
            let mut choice: Option<(i64, Time, usize, Option<Spot>)> = None;
            for (index, &id) in waiting.iter().enumerate() {
                let mut best: Option<Spot> = None;
                let mut next = self.leaving(id);
                for &spot in spots[index].iter().flatten() {
                    if best.is_none_or(|b| spot.added < b.added) {
                        next = next.min(best.map_or(next, |b| b.added));
                        best = Some(spot);
                    } else {
                        next = next.min(spot.added);
                    }
                }
                let best = best.filter(|b| b.added < self.leaving(id));
                let regret = best.map_or(0, |b| next - b.added);
                let to = self.day.jobs[&id].to;
                if choice.is_none_or(|(r, t, ..)| {
                    (regret, std::cmp::Reverse(to)) > (r, std::cmp::Reverse(t))
                }) {
                    choice = Some((regret, to, index, best));
                }
            }
            let Some((_, _, index, spot)) = choice else {
                break;
            };
            let id = waiting.swap_remove(index);
            spots.swap_remove(index);
            let Some(spot) = spot else {
                draft.missed.push(id);
                continue;
            };
            draft.tails[spot.engineer].insert(spot.at, id);
            // Only the route that grew has new best places.
            if let Some(column) = self.can.iter().position(|&e| e == spot.engineer) {
                for (row, &waiting) in spots.iter_mut().zip(&waiting) {
                    row[column] = self.best_in(spot.engineer, &draft.tails[spot.engineer], waiting);
                }
            }
        }
    }

    /// Move or swap one job at a time while that lowers the cost.
    fn polish(&self, draft: &mut Draft) {
        let mut costs: Vec<i64> = (0..draft.tails.len())
            .map(|e| self.route_cost(e, &draft.tails[e]))
            .collect();
        let mut improved = true;
        while improved {
            improved = false;
            for &a in &self.can {
                for &b in &self.can {
                    improved |= self.move_one(draft, &mut costs, a, b);
                    if a < b {
                        improved |= self.swap_one(draft, &mut costs, a, b);
                    }
                }
            }
        }
    }

    /// Make the first move of one job from `a` to `b` that lowers the cost.
    fn move_one(&self, draft: &mut Draft, costs: &mut [i64], a: usize, b: usize) -> bool {
        for from in 0..draft.tails[a].len() {
            let id = draft.tails[a][from];
            let mut without = draft.tails[a].clone();
            without.remove(from);
            let target = if a == b { &without } else { &draft.tails[b] };
            let Some(spot) = self.best_in(b, target, id) else {
                continue;
            };
            let mut with = target.clone();
            with.insert(spot.at, id);
            let new_b = self.route_cost(b, &with);
            if a == b {
                if new_b < costs[a] {
                    draft.tails[a] = with;
                    costs[a] = new_b;
                    return true;
                }
                continue;
            }
            let new_a = self.route_cost(a, &without);
            if new_a + new_b < costs[a] + costs[b] {
                draft.tails[a] = without;
                draft.tails[b] = with;
                costs[a] = new_a;
                costs[b] = new_b;
                return true;
            }
        }
        false
    }

    /// Make the first exchange of a job between `a` and `b` that lowers the cost.
    fn swap_one(&self, draft: &mut Draft, costs: &mut [i64], a: usize, b: usize) -> bool {
        for i in 0..draft.tails[a].len() {
            for j in 0..draft.tails[b].len() {
                let mut x = draft.tails[a].clone();
                let mut y = draft.tails[b].clone();
                std::mem::swap(&mut x[i], &mut y[j]);
                let (new_a, new_b) = (self.route_cost(a, &x), self.route_cost(b, &y));
                if new_a + new_b < costs[a] + costs[b] {
                    draft.tails[a] = x;
                    draft.tails[b] = y;
                    costs[a] = new_a;
                    costs[b] = new_b;
                    return true;
                }
            }
        }
        false
    }

    /// Take out a handful of jobs that are near each other in place and time.
    fn ruin(&self, draft: &mut Draft, random: &mut Random) -> Vec<JobId> {
        let mut placed: Vec<JobId> = draft.tails.iter().flatten().copied().collect();
        let mut waiting = std::mem::take(&mut draft.missed);
        if placed.is_empty() {
            return waiting;
        }
        let seed = self.day.jobs[&placed[random.below(placed.len())]];
        placed.sort_by_cached_key(|id| {
            let job = self.day.jobs[id];
            u64::from(self.day.travel.drive(seed.site, job.site))
                + u64::from(seed.from.abs_diff(job.from)) / 10
        });
        let most = placed.len().min(3 + placed.len() / 8).min(12);
        let take = 2 + random.below(most.saturating_sub(1).max(1));
        placed.truncate(take);
        for tail in &mut draft.tails {
            tail.retain(|id| !placed.contains(id));
        }
        waiting.extend(placed);
        waiting
    }

    fn solve(&self, tails: Vec<Vec<JobId>>, waiting: Vec<JobId>, search: Search) -> Draft {
        let mut best = Draft {
            tails,
            missed: Vec::new(),
        };
        self.insert(&mut best, waiting);
        self.polish(&mut best);
        let mut cost = self.total(&best);
        let mut random = Random(search.seed.max(1));
        for _ in 0..search.rounds {
            let mut draft = best.clone();
            let waiting = self.ruin(&mut draft, &mut random);
            self.insert(&mut draft, waiting);
            let new = self.total(&draft);
            if new < cost {
                best = draft;
                cost = new;
            }
        }
        self.polish(&mut best);
        best
    }
}

impl Day {
    /// Solve for one weighting of calls against driving.
    fn repair_with(&self, call_weight: i64, balance: i64, search: Search, yardstick: Time) -> Plan {
        let starts: Vec<Start> = (0..self.team.len()).map(|e| self.start(e)).collect();
        let can: Vec<usize> = (0..self.team.len())
            .filter(|&e| starts[e].time.is_some())
            .collect();
        // A van that cannot work gives up everything it has not begun.
        let tails: Vec<Vec<JobId>> = (0..self.team.len())
            .map(|e| {
                if starts[e].time.is_some() {
                    self.tail(e)
                } else {
                    Vec::new()
                }
            })
            .collect();
        let kept: Vec<JobId> = starts
            .iter()
            .flat_map(|s| &s.fixed)
            .chain(tails.iter().flatten())
            .copied()
            .collect();
        let waiting: Vec<JobId> = self
            .jobs
            .keys()
            .copied()
            .filter(|id| !kept.contains(id))
            .collect();

        let solver = Solver {
            day: self,
            starts,
            can,
            call_weight,
            balance,
        };
        let draft = solver.solve(tails, waiting, search);
        self.finish(&solver.starts, draft, yardstick)
    }

    fn finish(&self, starts: &[Start], draft: Draft, yardstick: Time) -> Plan {
        let mut stops = BTreeMap::new();
        let mut routes = Vec::with_capacity(self.team.len());
        let mut driving = 0;
        for (engineer, (start, tail)) in starts.iter().zip(draft.tails).enumerate() {
            for id in &start.fixed {
                stops.insert(*id, self.stops[id]);
            }
            if start.time.is_some() {
                let (left, _) = self.run(engineer, start, tail.iter().copied(), |id, stop| {
                    stops.insert(id, stop);
                });
                driving += left;
            }
            let mut route = start.fixed.clone();
            route.extend(tail);
            routes.push(route);
        }
        let mut told: Vec<JobId> = stops
            .iter()
            .filter(|&(&id, &stop)| {
                // A new job's customer is told when it is first given a time.
                self.changed(id, stop) || (!self.stops.is_empty() && !self.stops.contains_key(&id))
            })
            .map(|(&id, _)| id)
            .collect();
        told.sort_by_key(|id| (stops[id].start, *id));
        let late = stops
            .iter()
            .filter(|&(id, stop)| stop.start > self.jobs[id].to)
            .count();
        let mut missed = draft.missed;
        missed.sort_unstable();
        Plan {
            routes,
            stops,
            missed,
            told,
            driving,
            extra_driving: i64::from(driving) - i64::from(yardstick),
            late,
        }
    }

    /// Driving left if nothing had gone wrong: what extra driving is measured from.
    fn yardstick(&self) -> Time {
        let mut calm = self.clone();
        calm.away.fill(Vec::new());
        (0..calm.team.len())
            .map(|e| {
                let start = calm.start(e);
                calm.run(e, &start, calm.tail(e).into_iter(), |_, _| {}).0
            })
            .sum()
    }

    /// The plan for a day that has none yet.
    #[must_use]
    pub fn plan(&self, search: Search) -> Plan {
        self.repair_with(0, BALANCE, search, self.yardstick())
    }

    /// Ways to repair the day. None of them is beaten by another on jobs missed,
    /// late visits, customers to call and extra driving at once; the gentlest on
    /// customers comes first among equals.
    ///
    /// # Panics
    ///
    /// Only if the search itself has a bug.
    #[must_use]
    pub fn repairs(&self, search: Search) -> Vec<Plan> {
        let yardstick = self.yardstick();
        // Each weighting is independent, so they are solved side by side. The
        // answer is the same as one after another.
        let plans = std::thread::scope(|scope| {
            CALL_WEIGHTS
                .map(|weight| scope.spawn(move || self.repair_with(weight, 0, search, yardstick)))
                .map(|solving| solving.join().expect("a repair does not panic"))
        });
        let mut kept: Vec<Plan> = Vec::new();
        for plan in plans {
            let score = plan.score();
            let beats = |a: [i64; 4], b: [i64; 4]| a.iter().zip(b).all(|(&x, y)| x <= y);
            if kept.iter().any(|other| beats(other.score(), score)) {
                continue;
            }
            kept.retain(|other| !beats(score, other.score()));
            kept.push(plan);
        }
        kept.sort_by_key(Plan::score);
        kept
    }
}
