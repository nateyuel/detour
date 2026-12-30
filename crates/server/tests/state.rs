//! What each command does to a day, without a database or a network.

use std::sync::{Arc, LazyLock};

use detour_server::{
    sample::Sample,
    state::{Answer, Command, State},
};
use serde_json::Value;

static SAMPLE: LazyLock<Arc<Sample>> =
    LazyLock::new(|| Arc::new(Sample::load().expect("the built-in day")));

fn day() -> State {
    State::new(Arc::clone(&SAMPLE))
}

fn view(state: &State) -> Value {
    serde_json::to_value(state.view()).expect("a view")
}

fn run(state: &mut State, command: Command) {
    state
        .apply(command)
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}

/// The command is turned down, and nothing at all changes.
fn refused(state: &mut State, command: Command) -> String {
    let before = view(state);
    let reason = state.apply(command).expect_err("should be refused");
    assert_eq!(view(state), before);
    reason
}

fn proposal(state: &State) -> u64 {
    state.view().proposal.expect("a proposal").id
}

fn breakdown(engineer: usize) -> Command {
    Command::VanOff {
        engineer,
        until: None,
    }
}

/// Someone who still has visits to make at 11:04.
fn busy(state: &State) -> usize {
    let view = state.view();
    view.routes
        .iter()
        .position(|r| r.iter().any(|id| view.stops[id].depart > view.now))
        .expect("someone is busy")
}

#[test]
fn the_sample_day_opens_mid_morning_with_everyone_served() {
    let view = day().view();

    assert_eq!(view.now, 11 * 3600 + 4 * 60);
    assert_eq!(
        (view.team.len(), view.jobs.len(), view.stops.len()),
        (8, 46, 46)
    );
    assert!(view.proposal.is_none() && !view.can_undo && view.told.is_empty());
}

#[test]
fn a_report_proposes_and_changes_nothing_until_applied() {
    let mut state = day();
    let before = view(&state);
    let engineer = busy(&state);

    run(&mut state, breakdown(engineer));

    let after = view(&state);
    assert_eq!(after["stops"], before["stops"]);
    assert_eq!(after["told"], before["told"]);
    let waiting = state.view().proposal.unwrap();
    assert!(!waiting.options.is_empty());
    assert!(waiting.causes[0].ends_with("van broke down"));
    for option in &waiting.options {
        for id in &option.plan.told {
            assert!(!option.reasons[id].is_empty(), "no reason for {id}");
        }
    }
}

#[test]
fn applying_tells_customers_and_undo_takes_it_back() {
    let mut state = day();
    let before = view(&state);
    let engineer = busy(&state);
    run(&mut state, breakdown(engineer));
    let id = proposal(&state);

    run(
        &mut state,
        Command::Apply {
            proposal: id,
            option: 0,
        },
    );

    let applied = state.view();
    assert!(applied.proposal.is_none() && applied.can_undo);
    assert!(!applied.told.is_empty());

    run(&mut state, Command::Undo);
    let undone = view(&state);
    for field in ["stops", "routes", "told", "team", "jobs"] {
        assert_eq!(undone[field], before[field], "{field}");
    }
    refused(&mut state, Command::Undo);
}

#[test]
fn a_repair_that_the_day_has_left_behind_is_refused_and_replaced() {
    let mut state = day();
    let engineer = busy(&state);
    run(&mut state, breakdown(engineer));
    let first = proposal(&state);

    for _ in 0..3 {
        run(&mut state, Command::Advance { minutes: 60 });
    }

    assert_ne!(proposal(&state), first, "worked out again");
    let reason = refused(
        &mut state,
        Command::Apply {
            proposal: first,
            option: 0,
        },
    );
    assert!(reason.starts_with("The day moved on"), "{reason}");
}

#[test]
fn a_pinned_time_can_be_let_go_again() {
    let mut state = day();
    let engineer = busy(&state);
    run(&mut state, breakdown(engineer));
    let view = state.view();
    let job = *view.routes[engineer]
        .iter()
        .find(|id| view.stops[id].depart > view.now)
        .unwrap();

    run(&mut state, Command::Pin { job });
    assert_eq!(state.view().proposal.unwrap().pins, [job]);
    refused(&mut state, Command::Pin { job });

    run(&mut state, Command::Unpin { job });
    assert!(state.view().proposal.unwrap().pins.is_empty());
    refused(&mut state, Command::Unpin { job });
}

#[test]
fn an_urgent_call_is_gone_again_if_discarded() {
    let mut state = day();

    run(&mut state, Command::UrgentCall);
    assert_eq!(state.view().jobs.len(), 47);
    assert_eq!(state.view().jobs[&101].customer.name, "Aldous");

    let waiting = proposal(&state);
    run(&mut state, Command::Discard { proposal: waiting });
    assert_eq!(state.view().jobs.len(), 46);
}

#[test]
fn impossible_requests_are_refused_without_changing_anything() {
    let mut state = day();
    let past = state.view().now - 60;

    for command in [
        breakdown(99),
        Command::VanOff {
            engineer: 0,
            until: Some(past),
        },
        Command::RunningLate {
            engineer: 0,
            minutes: 0,
        },
        Command::RunningLate {
            engineer: 99,
            minutes: 30,
        },
        Command::Pin { job: 1 },
        Command::Apply {
            proposal: 1,
            option: 0,
        },
        Command::Discard { proposal: 1 },
        Command::Undo,
        Command::Advance { minutes: 0 },
        Command::Advance { minutes: 600 },
    ] {
        refused(&mut state, command);
    }
    assert_eq!(state.version(), 0);
}

#[test]
fn a_customer_answers_the_change_and_the_answer_goes_with_the_time() {
    let mut state = day();
    let engineer = busy(&state);
    run(&mut state, breakdown(engineer));
    let id = proposal(&state);
    run(
        &mut state,
        Command::Apply {
            proposal: id,
            option: 0,
        },
    );
    let job = *state.view().told.keys().next().expect("someone was told");
    let works = Command::Reply {
        job,
        answer: Answer::Works,
    };

    run(&mut state, works);
    assert_eq!(state.view().replies[&job], Answer::Works);
    refused(&mut state, works);

    run(&mut state, Command::Undo);
    assert!(state.view().replies.is_empty(), "that time is gone");
    refused(&mut state, works);
}

#[test]
fn every_drive_of_the_day_has_a_road_to_follow() {
    let view = day().view();
    let pairs: Vec<(usize, usize)> = view
        .routes
        .iter()
        .flat_map(|route| {
            let sites = std::iter::once(0).chain(route.iter().map(|id| view.jobs[id].site));
            let sites: Vec<usize> = sites.collect();
            sites.windows(2).map(|p| (p[0], p[1])).collect::<Vec<_>>()
        })
        .collect();

    let shapes = SAMPLE.shapes(&pairs).expect("known sites");

    assert_eq!(shapes.len(), 46);
    for shape in shapes {
        assert!(!shape.is_empty());
        for [lon, lat] in shape {
            assert!((-2.66..=-2.53).contains(&lon) && (51.42..=51.50).contains(&lat));
        }
    }
    assert!(SAMPLE.shapes(&[(0, 999)]).is_none());
}

#[test]
fn a_repair_remembers_where_it_cut_a_drive_short() {
    let mut state = day();
    // Move on until some van is between two visits.
    let engineer = loop {
        let view = state.view();
        let driving = view
            .stops
            .values()
            .find(|s| s.depart < view.now && view.now < s.start);
        if let Some(stop) = driving {
            break stop.engineer;
        }
        run(&mut state, Command::Advance { minutes: 1 });
    };
    assert_eq!(view(&state)["halted"], serde_json::json!({}));
    run(&mut state, breakdown(engineer));
    let id = proposal(&state);
    run(
        &mut state,
        Command::Apply {
            proposal: id,
            option: 0,
        },
    );

    let halt = &view(&state)["halted"][engineer.to_string()];
    let (driven, drive) = (halt["driven"].as_u64(), halt["drive"].as_u64());
    assert!(driven > Some(0) && driven < drive, "{halt}");

    run(&mut state, Command::Undo);
    assert_eq!(view(&state)["halted"], serde_json::json!({}));
}
