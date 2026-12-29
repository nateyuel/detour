//! Random days, and the six rules checked without any help from the engine.

use std::collections::BTreeSet;

use detour_engine::{Day, Engineer, Job, JobId, Plan, Reason, Stop, Time, Travel, at};

pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u32::try_from(self.0 % u64::from(n)).unwrap()
    }
}

pub fn job(random: &mut Random, sites: u32) -> Job {
    let from = at(8, 0) + random.below(15) * 30 * 60;
    Job {
        site: random.below(sites) as usize,
        duration: (20 + random.below(60)) * 60,
        from,
        to: from + (1 + random.below(4)) * 30 * 60,
        heat_pump: random.below(6) == 0,
    }
}

/// A town of points on a plane, with a little one-way asymmetry in its drives.
pub fn travel(random: &mut Random, sites: u32) -> Travel {
    let points: Vec<(u32, u32)> = (0..sites)
        .map(|_| (random.below(900), random.below(900)))
        .collect();
    let table: Vec<Vec<Time>> = points
        .iter()
        .map(|a| {
            points
                .iter()
                .map(|b| a.0.abs_diff(b.0) + a.1.abs_diff(b.1) + random.below(60))
                .collect()
        })
        .collect();
    Travel::new(&table)
}

pub fn day(random: &mut Random) -> Day {
    let sites = 12 + random.below(20);
    let travel = travel(random, sites);
    let team = (0..2 + random.below(5))
        .map(|e| Engineer {
            name: format!("Engineer {e}"),
            heat_pumps: e == 0 || random.below(3) == 0,
        })
        .collect();
    let jobs = (1..=4 + random.below(20))
        .map(|id| (id, job(random, sites)))
        .collect();
    Day::new(travel, 0, team, jobs)
}

/// What really happened to each engineer, kept by the test and not read from the
/// engine.
#[derive(Clone, Default)]
pub struct Truth {
    /// For each engineer: whether the van was off (or only late), since, until.
    away: Vec<Vec<(bool, Time, Time)>>,
}

const FOREVER: Time = Time::MAX;

/// Whether an absence stops a planned visit. Someone who had arrived when the van
/// broke down stays.
fn blocks((van, since, until): (bool, Time, Time), stop: Stop) -> bool {
    let arrived = if van {
        stop.start <= since
    } else {
        stop.start < since
    };
    !arrived && stop.depart < until
}

impl Truth {
    pub fn new(team: usize) -> Self {
        Self {
            away: vec![Vec::new(); team],
        }
    }

    /// Whether the visit has begun, given everything that happened to the engineer.
    fn begun(&self, now: Time, stop: Stop) -> bool {
        stop.depart < now
            && self.away[stop.engineer]
                .iter()
                .all(|&away| !blocks(away, stop))
    }

    fn report(&mut self, now: Time, engineer: usize, van: bool, since: Time, until: Time) {
        let list = &mut self.away[engineer];
        match list.iter_mut().find(|a| a.0 == van && a.2 > now) {
            Some(open) => open.2 = until,
            None => list.push((van, since, until)),
        }
    }

    pub fn van_off(&mut self, day: &Day, engineer: usize, until: Option<Time>) {
        let until = until.unwrap_or(FOREVER);
        self.report(day.now(), engineer, true, day.now(), until);
    }

    pub fn late(&mut self, day: &Day, engineer: usize, by: Time) {
        let now = day.now();
        let visits = day.routes()[engineer].iter().map(|id| day.stops()[id]);
        for stop in visits {
            let begun = self.begun(now, stop);
            if !begun || stop.end > now {
                let since = if begun { stop.end } else { now };
                self.report(now, engineer, false, since, since + by);
                return;
            }
        }
    }

    /// Whether an absence of this kind stopped the visit or one before it.
    fn blamed(&self, day: &Day, van: bool, old: Stop) -> bool {
        let round = day.stops().values();
        round
            .filter(|s| s.engineer == old.engineer && s.start <= old.start)
            .any(|&s| {
                self.away[old.engineer]
                    .iter()
                    .any(|&a| a.0 == van && blocks(a, s))
            })
    }

    /// When the engineer can next do something new.
    fn free(&self, engineer: usize) -> Time {
        self.away[engineer].iter().map(|a| a.2).max().unwrap_or(0)
    }
}

/// Every rule a proposed plan must keep.
pub fn check(day: &Day, depot: usize, truth: &Truth, plan: &Plan) {
    let now = day.now();
    assert_eq!(plan.routes.len(), day.team().len());

    // 1 and 6: every job is done exactly once or reported as not done.
    let mut seen = BTreeSet::new();
    for id in plan.routes.iter().flatten().chain(&plan.missed) {
        assert!(seen.insert(*id), "job {id} appears twice");
    }
    assert!(
        seen.iter().eq(day.jobs().keys()),
        "a job was lost or invented"
    );
    let routed: BTreeSet<_> = plan.routes.iter().flatten().collect();
    assert!(plan.stops.keys().eq(routed), "stops and routes disagree");

    for (engineer, route) in plan.routes.iter().enumerate() {
        // 2: work begun and driving under way stay exactly as they were.
        let begun: Vec<JobId> = day.routes()[engineer]
            .iter()
            .copied()
            .filter(|id| truth.begun(now, day.stops()[id]))
            .collect();
        assert!(route.starts_with(&begun), "history moved");
        for id in &begun {
            assert_eq!(plan.stops[id], day.stops()[id], "work under way changed");
        }
        // 5: a van that is off gets nothing new.
        let back = truth.free(engineer);
        assert!(
            back < FOREVER || route.len() == begun.len(),
            "work for a van that is off"
        );

        let mut free = at(8, 0);
        let mut site = depot;
        for (index, id) in route.iter().enumerate() {
            let (stop, job) = (plan.stops[id], day.jobs()[id]);
            assert_eq!(stop.engineer, engineer);
            // 3: only trained engineers get heat pump jobs.
            assert!(
                !job.heat_pump || day.team()[engineer].heat_pumps,
                "untrained"
            );
            assert_eq!(stop.end, stop.start + job.duration);
            if index >= begun.len() {
                // 4: nothing starts in the past or before its window.
                assert!(
                    stop.depart >= now && stop.depart >= free,
                    "starts in the past"
                );
                assert!(stop.start >= job.from, "before the promised window");
                assert!(stop.depart >= back, "before the engineer is free");
                assert_eq!(stop.drive, day.travel().drive(site, job.site));
                assert_eq!(stop.start, stop.depart + stop.drive);
            }
            free = stop.end;
            site = job.site;
        }
    }

    // Exactly the customers whose visit moved are told.
    let told: BTreeSet<_> = plan.told.iter().copied().collect();
    let moved: BTreeSet<_> = plan
        .stops
        .iter()
        .filter(|&(id, stop)| match day.stops().get(id) {
            Some(old) => old.engineer != stop.engineer || old.start.abs_diff(stop.start) > 15 * 60,
            None => !day.stops().is_empty(),
        })
        .map(|(&id, _)| id)
        .collect();
    assert_eq!(told, moved);
    let late = plan
        .stops
        .iter()
        .filter(|&(id, s)| s.start > day.jobs()[id].to);
    assert_eq!(plan.late, late.count());

    for &id in &plan.told {
        check_reasons(day, truth, plan, id);
    }
}

/// What a customer or dispatcher is told must be true.
fn check_reasons(day: &Day, truth: &Truth, plan: &Plan, id: JobId) {
    let (stop, job) = (plan.stops[&id], day.jobs()[&id]);
    let old = day.stops().get(&id).copied();
    let reasons = day.explain(plan, id);
    assert!(!reasons.is_empty(), "no reason given for job {id}");
    for reason in reasons {
        match reason {
            Reason::New => assert!(old.is_none()),
            Reason::VanOff { engineer } => {
                let old = old.unwrap();
                assert_eq!(engineer, old.engineer);
                assert!(truth.blamed(day, true, old), "the van was fine");
            }
            Reason::NoRoom { engineer } | Reason::BetterPlaced { than: engineer } => {
                assert_eq!(engineer, old.unwrap().engineer);
                assert_ne!(engineer, stop.engineer);
            }
            Reason::Takes { engineer, .. } => assert_eq!(engineer, stop.engineer),
            Reason::ComesEarlier => assert!(stop.start < old.unwrap().start),
            Reason::GoesFirst { job } => assert!(plan.stops[&job].start < stop.start),
            Reason::RunningLate => {
                assert!(truth.blamed(day, false, old.unwrap()), "nobody is late");
            }
            Reason::RoundChanged => assert!(stop.start > old.unwrap().start),
            Reason::NeedsHeatPumps { engineers } => {
                assert!(job.heat_pump && engineers.contains(&stop.engineer));
                assert!(engineers.iter().all(|&e| day.team()[e].heat_pumps));
            }
            Reason::MissesWindow { by } => assert_eq!(stop.start, job.to + by),
        }
    }
}
