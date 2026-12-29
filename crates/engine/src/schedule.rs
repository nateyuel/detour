//! What a route means in time, and what it costs.

use crate::day::{Day, Job, JobId, SHIFT_END, SHIFT_START, Stop, Time};

/// A customer is told when their start moves by more than this.
pub(crate) const TOLD_AFTER: Time = 15 * 60;

/// Where and when a van is free for new work, and what it can no longer change.
#[derive(Debug, Clone)]
pub(crate) struct Start {
    pub fixed: Vec<JobId>,
    /// `None` when the van is off for the rest of the day.
    pub time: Option<Time>,
    pub site: usize,
}

impl Day {
    pub(crate) fn start(&self, engineer: usize) -> Start {
        let fixed: Vec<JobId> = self.routes[engineer]
            .iter()
            .copied()
            .filter(|id| self.under_way(engineer, self.stops[id]))
            .collect();
        let last = fixed.last();
        let free = last.map_or(SHIFT_START, |id| self.stops[id].end);
        let site = last.map_or(self.depot, |id| self.jobs[id].site);
        // Back once every absence is over, or not at all today.
        let time = self.away[engineer]
            .iter()
            .try_fold(free.max(self.now), |time, away| {
                away.until.map(|until| time.max(until))
            });
        Start { fixed, time, site }
    }

    /// The visits an engineer has not set off for, in order.
    pub(crate) fn tail(&self, engineer: usize) -> Vec<JobId> {
        self.routes[engineer]
            .iter()
            .copied()
            .filter(|id| !self.under_way(engineer, self.stops[id]))
            .collect()
    }

    /// Visit `tail` in order from `start`, telling `visit` when each one happens,
    /// and return the driving left and when the van gets home.
    pub(crate) fn run(
        &self,
        engineer: usize,
        start: &Start,
        tail: impl Iterator<Item = (JobId, Job)>,
        mut visit: impl FnMut(JobId, Stop),
    ) -> (Time, Time) {
        let mut time = start.time.unwrap_or(SHIFT_END);
        let mut site = start.site;
        let mut driving = 0;
        let mut any = !start.fixed.is_empty();
        for (id, job) in tail {
            let drive = self.travel.drive(site, job.site);
            // Leave late rather than wait outside before the window opens.
            let depart = time.max(job.from.saturating_sub(drive));
            let begin = depart + drive;
            let end = begin + job.duration;
            visit(
                id,
                Stop {
                    engineer,
                    depart,
                    start: begin,
                    end,
                    drive,
                },
            );
            driving += drive;
            time = end;
            site = job.site;
            any = true;
        }
        let home = if any {
            self.travel.drive(site, self.depot)
        } else {
            0
        };
        (driving + home, time + home)
    }

    /// Each of `ids` with its job, for [`Day::run`].
    pub(crate) fn with_jobs(
        &self,
        ids: impl IntoIterator<Item = JobId>,
    ) -> impl Iterator<Item = (JobId, Job)> {
        ids.into_iter().map(|id| (id, self.jobs[&id]))
    }
}

/// Whether a customer who was promised `old` would have to hear about `new`.
pub(crate) fn changed(old: Stop, new: Stop) -> bool {
    old.engineer != new.engineer || old.start.abs_diff(new.start) > TOLD_AFTER
}
