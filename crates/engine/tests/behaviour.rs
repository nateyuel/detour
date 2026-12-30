//! Small days where the right answer is known.

use std::collections::BTreeMap;

use detour_engine::{Day, Disruption, Engineer, Job, Reason, Search, Travel, at};

const MINUTE: u32 = 60;

/// Sites on a straight road, ten minutes apart, with the depot at site 0.
fn day(team: &[bool], jobs: &[(usize, u32, bool)]) -> Day {
    let table: Vec<Vec<u32>> = (0..10_u32)
        .map(|a| (0..10_u32).map(|b| a.abs_diff(b) * 10 * MINUTE).collect())
        .collect();
    let team = team
        .iter()
        .enumerate()
        .map(|(i, &heat_pumps)| Engineer {
            name: format!("Engineer {i}"),
            heat_pumps,
        })
        .collect();
    let jobs: BTreeMap<_, _> = (1..)
        .zip(jobs)
        .map(|(id, &(site, hour, heat_pump))| {
            let job = Job {
                site,
                duration: 45 * MINUTE,
                from: at(hour, 0),
                to: at(hour + 2, 0),
                heat_pump,
            };
            (id, job)
        })
        .collect();
    let mut day = Day::new(Travel::new(&table), 0, team, jobs);
    let morning = day.plan(Search::default());
    day.apply(&morning);
    day
}

#[test]
fn a_broken_vans_jobs_go_to_someone_else_and_say_why() {
    let mut day = day(
        &[true, true],
        &[(1, 9, false), (8, 9, false), (2, 13, false)],
    );
    let broken = day.stops()[&1].engineer;

    day.disrupt(Disruption::VanOff {
        engineer: broken,
        until: None,
    });
    let plan = &day.repairs(Search::default())[0];

    assert!(plan.missed.is_empty());
    assert!(plan.stops.values().all(|stop| stop.engineer != broken));
    assert!(plan.told.contains(&1));
    let reasons = day.explain(plan, 1);
    assert_eq!(reasons[0], Reason::VanOff { engineer: broken });
    assert!(matches!(reasons[1], Reason::Takes { engineer, .. } if engineer != broken));
}

#[test]
fn a_job_nobody_is_trained_for_is_reported() {
    let mut day = day(&[true, false], &[(3, 11, true), (4, 11, false)]);

    day.disrupt(Disruption::VanOff {
        engineer: 0,
        until: None,
    });
    let plan = &day.repairs(Search::default())[0];

    assert_eq!(plan.missed, [1]);
    assert_eq!(day.explain(plan, 1), []);
}

#[test]
fn an_engineer_who_is_back_later_keeps_the_afternoon_job() {
    let mut day = day(&[true], &[(2, 14, false)]);

    day.disrupt(Disruption::VanOff {
        engineer: 0,
        until: Some(at(12, 0)),
    });
    let plan = &day.repairs(Search::default())[0];

    assert!(plan.missed.is_empty() && plan.told.is_empty());
    assert!(plan.stops[&1].depart >= at(12, 0));
}

#[test]
fn running_late_moves_the_next_visit_and_says_so() {
    let mut day = day(&[false], &[(1, 8, false)]);

    day.disrupt(Disruption::RunningLate {
        engineer: 0,
        by: 40 * MINUTE,
    });
    let plan = &day.repairs(Search::default())[0];

    assert_eq!(plan.stops[&1].depart, at(8, 40));
    assert_eq!(plan.told, [1]);
    assert_eq!(day.explain(plan, 1), [Reason::RunningLate]);
}

#[test]
fn a_pinned_time_is_kept() {
    let mut day = day(
        &[false, false],
        &[(1, 9, false), (2, 9, false), (3, 9, false)],
    );
    let promised = day.stops()[&3];

    day.disrupt(Disruption::Pin {
        job: 3,
        start: promised.start,
    });
    day.disrupt(Disruption::VanOff {
        engineer: 1 - promised.engineer,
        until: None,
    });
    let repairs = day.repairs(Search::default());

    for plan in &repairs {
        assert!(plan.stops[&3].start.abs_diff(promised.start) <= 15 * MINUTE);
    }
}

#[test]
fn the_same_day_always_gets_the_same_answer() {
    let jobs: Vec<_> = (0..20)
        .map(|i| (1 + i % 9, 8 + u32::try_from(i % 7).unwrap(), false))
        .collect();
    let mut day = day(&[true, false, false], &jobs);
    day.disrupt(Disruption::VanOff {
        engineer: 2,
        until: None,
    });

    assert_eq!(
        day.repairs(Search::default()),
        day.repairs(Search::default())
    );
}

/// Ignoring a proposal must not turn visits nobody made into finished ones.
#[test]
fn a_visit_missed_while_the_van_was_off_is_not_counted_as_done() {
    let mut day = day(&[false], &[(1, 9, false), (2, 13, false)]);
    day.disrupt(Disruption::VanOff {
        engineer: 0,
        until: Some(at(12, 0)),
    });

    day.advance(at(13, 10));
    let plan = &day.repairs(Search::default())[0];

    assert_eq!(
        plan.stops[&2],
        day.stops()[&2],
        "the afternoon visit is under way"
    );
    assert_eq!(
        plan.missed,
        [1],
        "hours late by now, so it needs another day"
    );
}

#[test]
fn a_late_engineer_has_not_set_off_early() {
    let mut day = day(&[false], &[(1, 8, false)]);
    day.disrupt(Disruption::RunningLate {
        engineer: 0,
        by: 60 * MINUTE,
    });

    day.advance(at(8, 30));
    let plan = &day.repairs(Search::default())[0];

    assert_eq!(plan.stops[&1].depart, at(9, 0));
}

#[test]
fn reporting_a_broken_van_again_does_not_finish_its_work() {
    let mut day = day(&[false], &[(1, 9, false), (2, 14, false)]);
    let off = Disruption::VanOff {
        engineer: 0,
        until: None,
    };
    day.disrupt(off);

    day.advance(at(11, 0));
    day.disrupt(off);

    assert_eq!(day.repairs(Search::default())[0].missed, [1, 2]);
}

#[test]
fn a_proposal_goes_stale_when_a_changed_departure_passes() {
    let mut day = day(&[false, false], &[(1, 9, false), (5, 11, false)]);
    let broken = day.stops()[&2].engineer;
    day.disrupt(Disruption::VanOff {
        engineer: broken,
        until: None,
    });
    let plan = day.repairs(Search::default()).remove(0);
    assert!(day.still_holds(&plan));

    // Both visits change hands, so the earlier departure is the one that counts.
    let first = plan.stops[&1].depart;
    day.advance(first);
    assert!(
        day.still_holds(&plan),
        "leaving right now is still possible"
    );

    day.advance(first + 1);
    assert!(!day.still_holds(&plan));
}
