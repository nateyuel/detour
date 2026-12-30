//! The day as it stands: who does what, when, and what has happened to it.

use std::{collections::BTreeMap, sync::Arc};

use serde::{Deserialize, Serialize};

use crate::repair::Plan;

/// Seconds since midnight, or a length of time in seconds.
pub type Time = u32;

/// A clock time.
#[must_use]
pub const fn at(hours: u32, minutes: u32) -> Time {
    (hours * 60 + minutes) * 60
}

pub(crate) const SHIFT_START: Time = at(8, 0);
pub(crate) const SHIFT_END: Time = at(17, 30);
/// Added to every drive for parking and finding the door.
const PARKING: Time = 3 * 60;

pub type JobId = u32;

/// Driving times between the sites of a day, in seconds. The engine refers to a
/// place by its row in this table.
#[derive(Debug, Clone)]
pub struct Travel {
    sites: usize,
    /// Shared, as a day is copied for every proposal and undo.
    seconds: Arc<[Time]>,
}

impl Travel {
    /// # Panics
    ///
    /// If the table is not square.
    #[must_use]
    pub fn new(table: &[Vec<Time>]) -> Self {
        let sites = table.len();
        assert!(
            table.iter().all(|row| row.len() == sites),
            "the travel table must be square"
        );
        Self {
            sites,
            seconds: table.concat().into(),
        }
    }

    /// The drive from one site to another, parking included.
    #[must_use]
    pub fn drive(&self, from: usize, to: usize) -> Time {
        if from == to {
            0
        } else {
            self.seconds[from * self.sites + to] + PARKING
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Engineer {
    pub name: String,
    pub heat_pumps: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub site: usize,
    pub duration: Time,
    /// The promised window: arrive no earlier than `from` and no later than `to`.
    pub from: Time,
    pub to: Time,
    pub heat_pump: bool,
}

/// One visit in a schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    pub engineer: usize,
    pub depart: Time,
    pub start: Time,
    pub end: Time,
    pub drive: Time,
}

/// A time when an engineer cannot do what was planned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Away {
    pub cause: Cause,
    pub since: Time,
    /// `None` when nobody knows, which is treated as the rest of the day.
    pub until: Option<Time>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    VanOff,
    RunningLate,
}

impl Away {
    /// Whether it is still going on, or still to come, at `now`.
    #[must_use]
    pub fn lasts_past(&self, now: Time) -> bool {
        self.until.is_none_or(|until| until > now)
    }

    /// Whether it stops a visit from happening as planned.
    pub(crate) fn prevents(&self, stop: Stop) -> bool {
        let after = match self.cause {
            // An engineer who had just arrived is there to do the work.
            Cause::VanOff => stop.start > self.since,
            Cause::RunningLate => stop.start >= self.since,
        };
        after && self.until.is_none_or(|until| stop.depart < until)
    }
}

/// Something that happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Disruption {
    VanOff {
        engineer: usize,
        until: Option<Time>,
    },
    RunningLate {
        engineer: usize,
        by: Time,
    },
    NewJob {
        id: JobId,
        job: Job,
    },
    /// Keep the time a customer was last given.
    Pin {
        job: JobId,
        start: Time,
    },
}

#[derive(Debug, Clone)]
pub struct Day {
    pub(crate) travel: Travel,
    pub(crate) depot: usize,
    pub(crate) team: Vec<Engineer>,
    pub(crate) jobs: BTreeMap<JobId, Job>,
    pub(crate) now: Time,
    /// Each engineer's jobs in order. A job in no route is waiting for one.
    pub(crate) routes: Vec<Vec<JobId>>,
    pub(crate) stops: BTreeMap<JobId, Stop>,
    /// For each engineer, every time they were away today. Kept after it ends: a
    /// visit planned inside one did not happen, whether or not a repair was applied.
    pub(crate) away: Vec<Vec<Away>>,
    pub(crate) pins: BTreeMap<JobId, Time>,
}

impl Day {
    /// A day with no plan yet, at the start of the shift.
    ///
    /// # Panics
    ///
    /// If a job or the depot is at a site the travel table does not have.
    #[must_use]
    pub fn new(
        travel: Travel,
        depot: usize,
        team: Vec<Engineer>,
        jobs: BTreeMap<JobId, Job>,
    ) -> Self {
        assert!(
            depot < travel.sites && jobs.values().all(|j| j.site < travel.sites),
            "every site must be in the travel table"
        );
        let engineers = team.len();
        Self {
            travel,
            depot,
            team,
            jobs,
            now: SHIFT_START,
            routes: vec![Vec::new(); engineers],
            stops: BTreeMap::new(),
            away: vec![Vec::new(); engineers],
            pins: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn now(&self) -> Time {
        self.now
    }

    #[must_use]
    pub fn team(&self) -> &[Engineer] {
        &self.team
    }

    #[must_use]
    pub fn jobs(&self) -> &BTreeMap<JobId, Job> {
        &self.jobs
    }

    #[must_use]
    pub fn routes(&self) -> &[Vec<JobId>] {
        &self.routes
    }

    #[must_use]
    pub fn stops(&self) -> &BTreeMap<JobId, Stop> {
        &self.stops
    }

    /// Every time an engineer has been away today, in the order it was reported.
    #[must_use]
    pub fn away(&self, engineer: usize) -> &[Away] {
        &self.away[engineer]
    }

    #[must_use]
    pub fn travel(&self) -> &Travel {
        &self.travel
    }

    #[must_use]
    pub fn pins(&self) -> &BTreeMap<JobId, Time> {
        &self.pins
    }

    /// Stop insisting on a time.
    pub fn unpin(&mut self, job: JobId) {
        self.pins.remove(&job);
    }

    /// Whether a plan made earlier can still be applied: the clock has not passed
    /// any departure it would change.
    #[must_use]
    pub fn still_holds(&self, plan: &Plan) -> bool {
        let unchanged = |id, stop: &Stop| plan.stops.get(id) == Some(stop);
        let under_way = self
            .stops
            .iter()
            .filter(|&(_, &stop)| self.under_way(stop.engineer, stop))
            .all(|(id, stop)| unchanged(id, stop));
        under_way
            && plan
                .stops
                .iter()
                .all(|(id, stop)| self.stops.get(id) == Some(stop) || stop.depart >= self.now)
    }

    /// Move the clock forward. Time does not go back.
    pub fn advance(&mut self, now: Time) {
        self.now = self.now.max(now);
    }

    /// Record what happened. The schedule stays as it is until a repair is applied.
    ///
    /// # Panics
    ///
    /// If it names an engineer or a site that does not exist, or reuses a job id.
    pub fn disrupt(&mut self, disruption: Disruption) {
        match disruption {
            Disruption::VanOff { engineer, until } => {
                self.send_away(engineer, Cause::VanOff, self.now, until);
            }
            Disruption::RunningLate { engineer, by } => {
                let current = self.routes[engineer]
                    .iter()
                    .map(|id| self.stops[id])
                    .find(|&stop| stop.end > self.now || !self.under_way(engineer, stop));
                let Some(current) = current else { return };
                // Under way: the delay follows this visit. Not yet: it starts now.
                let since = if self.under_way(engineer, current) {
                    current.end
                } else {
                    self.now
                };
                self.send_away(engineer, Cause::RunningLate, since, Some(since + by));
            }
            Disruption::NewJob { id, job } => {
                assert!(job.site < self.travel.sites, "unknown site");
                assert!(self.jobs.insert(id, job).is_none(), "job id {id} is taken");
            }
            Disruption::Pin { job, start } => {
                self.pins.insert(job, start);
            }
        }
    }

    /// A newer report of the same thing replaces the end of the older one, not its
    /// beginning.
    fn send_away(&mut self, engineer: usize, cause: Cause, since: Time, until: Option<Time>) {
        let now = self.now;
        let current = self.away[engineer]
            .iter_mut()
            .find(|away| away.cause == cause && away.lasts_past(now));
        match current {
            Some(away) => away.until = until,
            None => self.away[engineer].push(Away {
                cause,
                since,
                until,
            }),
        }
    }

    /// Whether the van has set off for a visit, or been and gone.
    pub(crate) fn under_way(&self, engineer: usize, stop: Stop) -> bool {
        stop.depart < self.now && !self.away[engineer].iter().any(|away| away.prevents(stop))
    }

    /// Make a proposed plan the day's schedule. It must come from this day as it is
    /// now.
    pub fn apply(&mut self, plan: &Plan) {
        self.routes.clone_from(&plan.routes);
        self.stops.clone_from(&plan.stops);
        self.pins.clear();
    }
}
