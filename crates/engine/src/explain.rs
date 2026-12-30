//! Why a visit moved, worked out from the plan itself.

use serde::{Deserialize, Serialize};

use crate::{
    day::{Cause, Day, JobId, SHIFT_END, Stop, Time},
    repair::Plan,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum Reason {
    /// A job that was not on the day before.
    New,
    VanOff {
        engineer: usize,
    },
    NoRoom {
        engineer: usize,
    },
    /// The new engineer, and the driving the visit adds to their day.
    Takes {
        engineer: usize,
        extra_driving: Time,
    },
    /// The old engineer could have kept it. Someone else is better placed.
    BetterPlaced {
        than: usize,
    },
    ComesEarlier,
    /// Another visit now comes before this one.
    GoesFirst {
        job: JobId,
    },
    RunningLate,
    /// The round before this visit changed, and it moved along.
    RoundChanged,
    /// The only engineers who could take it.
    NeedsHeatPumps {
        engineers: Vec<usize>,
    },
    MissesWindow {
        by: Time,
    },
}

impl Day {
    /// Why `plan` gives job `id` the time it does. Empty if `plan` leaves it out.
    #[must_use]
    pub fn explain(&self, plan: &Plan, id: JobId) -> Vec<Reason> {
        let (Some(&stop), Some(job)) = (plan.stops.get(&id), self.jobs.get(&id)) else {
            return Vec::new();
        };
        let engineer = stop.engineer;
        let route = &plan.routes[engineer];
        let index = route.iter().position(|&other| other == id).unwrap_or(0);
        let site = |other: Option<&JobId>| other.map_or(self.depot, |id| self.jobs[id].site);
        let before = site(index.checked_sub(1).and_then(|i| route.get(i)));
        let after = site(route.get(index + 1));
        let drive = |a, b| self.travel.drive(a, b);
        let extra_driving =
            (drive(before, job.site) + drive(job.site, after)).saturating_sub(drive(before, after));
        let takes = Reason::Takes {
            engineer,
            extra_driving,
        };

        let mut reasons = Vec::new();
        match self.stops.get(&id) {
            None => reasons.extend([Reason::New, takes]),
            Some(old) if old.engineer != engineer => {
                let from = old.engineer;
                reasons.push(if self.kept_away(from, *old) == Some(Cause::VanOff) {
                    Reason::VanOff { engineer: from }
                } else if self.has_room(plan, from, id) {
                    Reason::BetterPlaced { than: from }
                } else {
                    Reason::NoRoom { engineer: from }
                });
                reasons.push(takes);
            }
            Some(old) if stop.start < old.start => reasons.push(Reason::ComesEarlier),
            Some(old) if stop.start > old.start => {
                let was_before = |other: &JobId| {
                    self.stops
                        .get(other)
                        .is_some_and(|was| was.engineer == engineer && was.start <= old.start)
                };
                let first = route[..index].iter().find(|other| !was_before(other));
                // What kept the engineer from this visit, or from one before it.
                let cause = route[..=index]
                    .iter()
                    .filter_map(|other| self.stops.get(other))
                    .filter(|was| was.engineer == engineer)
                    .find_map(|&was| self.kept_away(engineer, was));
                reasons.push(match (first, cause) {
                    (Some(&job), _) => Reason::GoesFirst { job },
                    (None, Some(Cause::VanOff)) => Reason::VanOff { engineer },
                    (None, Some(Cause::RunningLate)) => Reason::RunningLate,
                    (None, None) => Reason::RoundChanged,
                });
            }
            Some(_) => {}
        }
        if job.heat_pump {
            let engineers = (0..self.team.len())
                .filter(|&e| self.team[e].heat_pumps && self.start(e).time.is_some())
                .collect();
            reasons.push(Reason::NeedsHeatPumps { engineers });
        }
        if stop.start > job.to {
            reasons.push(Reason::MissesWindow {
                by: stop.start - job.to,
            });
        }
        reasons
    }

    /// What stopped an engineer from making a visit as planned.
    fn kept_away(&self, engineer: usize, stop: Stop) -> Option<Cause> {
        let mut away = self.away[engineer].iter();
        away.find(|away| away.prevents(stop)).map(|away| away.cause)
    }

    /// Whether an engineer's new round could still take `id` in its window, without
    /// making another visit late or finishing after hours.
    fn has_room(&self, plan: &Plan, engineer: usize, id: JobId) -> bool {
        let start = self.start(engineer);
        if start.time.is_none() {
            return false;
        }
        let tail = &plan.routes[engineer][start.fixed.len()..];
        (0..=tail.len()).any(|at| {
            let mut in_time = true;
            let with = tail[..at].iter().chain([&id]).chain(&tail[at..]).copied();
            let (_, home) = self.run(engineer, &start, self.with_jobs(with), |id, stop| {
                in_time &= stop.start <= self.jobs[&id].to;
            });
            in_time && home <= SHIFT_END
        })
    }
}
