//! 10,000 random disruptions, each repair checked against the six rules.

mod support;

use detour_engine::{Disruption, Search};
use support::{Random, Truth, check, day, job};

const DAYS_PER_BATCH: u64 = 250;
const EVENTS_PER_DAY: u32 = 10;

/// Returns how many disruptions were checked.
fn batch(first: u64) -> u32 {
    let search = Search { rounds: 8, seed: 5 };
    let mut checked = 0;
    for seed in first..first + DAYS_PER_BATCH {
        let random = &mut Random::new(seed);
        let mut day = day(random);
        let team = day.team().len();
        let mut truth = Truth::new(team);

        let morning = day.plan(search);
        check(&day, 0, &truth, &morning);
        day.apply(&morning);

        for event in 0..EVENTS_PER_DAY {
            day.advance(day.now() + random.below(70) * 60);
            let engineer = random.below(u32::try_from(team).unwrap()) as usize;
            let disruption = match random.below(5) {
                0 => Disruption::VanOff {
                    engineer,
                    until: None,
                },
                1 => Disruption::VanOff {
                    engineer,
                    until: Some(day.now() + (15 + random.below(200)) * 60),
                },
                2 => {
                    let by = (5 + random.below(90)) * 60;
                    Disruption::RunningLate { engineer, by }
                }
                3 => {
                    let mut urgent = job(random, 12);
                    urgent.from = urgent.from.max(day.now());
                    urgent.to = urgent.from + 2 * 3600;
                    Disruption::NewJob {
                        id: 1000 + event,
                        job: urgent,
                    }
                }
                _ => match day.stops().iter().find(|(_, s)| s.depart >= day.now()) {
                    Some((&job, stop)) => Disruption::Pin {
                        job,
                        start: stop.start,
                    },
                    // With nothing left to pin, the van goes off instead.
                    None => Disruption::VanOff {
                        engineer,
                        until: None,
                    },
                },
            };
            match disruption {
                Disruption::VanOff { engineer, until } => truth.van_off(&day, engineer, until),
                Disruption::RunningLate { engineer, by } => truth.late(&day, engineer, by),
                _ => {}
            }
            day.disrupt(disruption);

            let repairs = day.repairs(search);
            assert!(!repairs.is_empty());
            for plan in &repairs {
                check(&day, 0, &truth, plan);
            }
            for (i, a) in repairs.iter().enumerate() {
                for (j, b) in repairs.iter().enumerate() {
                    let beats = a.score().iter().zip(b.score()).all(|(&x, y)| x <= y);
                    assert!(i == j || !beats, "a beaten repair is offered");
                }
            }
            // Leave some disruptions unapplied so that they stack up.
            if random.below(4) != 0 {
                let chosen = random.below(u32::try_from(repairs.len()).unwrap()) as usize;
                day.apply(&repairs[chosen]);
            }
            checked += 1;
        }
    }
    checked
}

// Four batches so the test runner spreads them over the cores.
#[test]
fn rules_hold_first_quarter() {
    assert_eq!(batch(0), 2500);
}

#[test]
fn rules_hold_second_quarter() {
    assert_eq!(batch(1_000), 2500);
}

#[test]
fn rules_hold_third_quarter() {
    assert_eq!(batch(2_000), 2500);
}

#[test]
fn rules_hold_last_quarter() {
    assert_eq!(batch(3_000), 2500);
}
