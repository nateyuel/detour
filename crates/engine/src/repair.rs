//! Repairing a [`Day`]: what a route is worth here, and which repairs to offer.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    day::{Day, Job, JobId, SHIFT_END, Stop, Time},
    schedule::{Start, TOLD_AFTER, changed},
    search::{Draft, Problem, improve},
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// The day as the search sees it. Jobs are numbered from 0 in a flat table, since
/// the search reads them millions of times.
struct Dispatch<'a> {
    day: &'a Day,
    starts: Vec<Start>,
    slots: Vec<Slot>,
    call_weight: i64,
    balance: i64,
}

struct Slot {
    id: JobId,
    job: Job,
    /// The visit the customer was last told about.
    old: Option<Stop>,
    pin: Option<Time>,
}

impl Dispatch<'_> {
    fn slot(&self, index: u32) -> &Slot {
        &self.slots[index as usize]
    }
}

impl Problem for Dispatch<'_> {
    /// What one engineer's remaining visits cost.
    fn cost(&self, engineer: usize, tail: impl Iterator<Item = u32>) -> i64 {
        let mut cost = 0;
        let mut visits = 0;
        let heat_pumps = self.day.team[engineer].heat_pumps;
        let tail = tail.map(|index| (index, self.slot(index).job));
        let start = &self.starts[engineer];
        let (driving, home) = self.day.run(engineer, start, tail, |index, stop| {
            visits += 1;
            let Slot { job, old, pin, .. } = self.slot(index);
            if job.heat_pump && !heat_pumps {
                cost += 100 * MISSED;
            }
            let late = stop.start.saturating_sub(job.to);
            if late > 0 {
                cost += i64::from(late) * LATE_SECOND + LATE_VISIT;
            }
            if old.is_some_and(|old| changed(old, stop)) {
                cost += self.call_weight;
            }
            if pin.is_some_and(|pin| pin.abs_diff(stop.start) > TOLD_AFTER) {
                cost += PIN_BROKEN;
            }
        });
        let overtime = i64::from(home.saturating_sub(SHIFT_END));
        cost + i64::from(driving) + overtime * 3 / 2 + self.balance * visits * visits
    }

    fn serves(&self, engineer: usize, index: u32) -> bool {
        !self.slot(index).job.heat_pump || self.day.team[engineer].heat_pumps
    }

    /// Dropping a pinned job breaks the promise as well.
    fn unplaced(&self, index: u32) -> i64 {
        if self.slot(index).pin.is_some() {
            MISSED + PIN_BROKEN
        } else {
            MISSED
        }
    }

    fn deadline(&self, index: u32) -> u32 {
        self.slot(index).job.to
    }

    fn apart(&self, a: u32, b: u32) -> u64 {
        let (a, b) = (self.slot(a).job, self.slot(b).job);
        u64::from(self.day.travel.drive(a.site, b.site)) + u64::from(a.from.abs_diff(b.from)) / 10
    }
}

impl Day {
    /// Solve for one weighting of calls against driving, from the plan as it is or,
    /// if `fresh`, with every visit not yet begun back in the pile.
    fn repair_with(
        &self,
        call_weight: i64,
        balance: i64,
        search: Search,
        yardstick: Time,
        fresh: bool,
    ) -> Plan {
        let starts: Vec<Start> = (0..self.team.len()).map(|e| self.start(e)).collect();
        let can: Vec<usize> = (0..self.team.len())
            .filter(|&e| starts[e].time.is_some())
            .collect();
        // A van that cannot work gives up everything it has not begun.
        let tails: Vec<Vec<JobId>> = (0..self.team.len())
            .map(|e| {
                if starts[e].time.is_some() && !fresh {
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

        let slots: Vec<Slot> = self
            .jobs
            .iter()
            .map(|(&id, &job)| Slot {
                id,
                job,
                old: self.stops.get(&id).copied(),
                pin: self.pins.get(&id).copied(),
            })
            .collect();
        let numbers: BTreeMap<JobId, u32> =
            (0..).zip(&slots).map(|(n, slot)| (slot.id, n)).collect();
        let number = |ids: &[JobId]| ids.iter().map(|id| numbers[id]).collect::<Vec<u32>>();
        let (tails, waiting) = (
            tails.iter().map(|tail| number(tail)).collect(),
            number(&waiting),
        );

        let problem = Dispatch {
            day: self,
            starts,
            slots,
            call_weight,
            balance,
        };
        let mut rounds = 0;
        let draft = improve(&problem, &can, tails, waiting, search.seed, || {
            rounds += 1;
            rounds <= search.rounds
        });
        let name = |jobs: Vec<u32>| jobs.into_iter().map(|n| problem.slot(n).id).collect();
        let draft = Draft {
            tails: draft.tails.into_iter().map(name).collect(),
            missed: name(draft.missed),
        };
        self.finish(&problem.starts, draft, yardstick)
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
                let (left, _) = self.run(
                    engineer,
                    start,
                    self.with_jobs(tail.iter().copied()),
                    |id, stop| {
                        stops.insert(id, stop);
                    },
                );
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
                self.stops.get(&id).is_some_and(|&old| changed(old, stop))
                    || (!self.stops.is_empty() && !self.stops.contains_key(&id))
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
                calm.run(e, &start, calm.with_jobs(calm.tail(e)), |_, _| {})
                    .0
            })
            .sum()
    }

    /// The plan for a day that has none yet.
    #[must_use]
    pub fn plan(&self, search: Search) -> Plan {
        self.repair_with(0, BALANCE, search, self.yardstick(), false)
    }

    /// The rest of the day planned again from scratch for the least driving, with no
    /// regard for what customers were told. Detour never offers this: it is what
    /// repairs are measured against.
    #[must_use]
    pub fn replan(&self, search: Search) -> Plan {
        self.repair_with(0, 0, search, self.yardstick(), true)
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
                .map(|weight| {
                    scope.spawn(move || self.repair_with(weight, 0, search, yardstick, false))
                })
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
