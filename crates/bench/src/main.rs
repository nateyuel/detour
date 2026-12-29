//! Runs Detour's search and `vrp-core` on published instances, with the same time
//! limit and one thread each, and compares both with the best known results.
//!
//! `cargo run --release -p detour-bench -- <directory> <seconds> <at once> <report> <report>`

mod detour;
mod instance;
mod yardstick;

use std::{
    collections::BTreeMap,
    fmt::Write as _,
    path::PathBuf,
    sync::Mutex,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use instance::Instance;

/// Vehicles and distance of the best results known, from SINTEF.
const BEST_KNOWN: &str = include_str!("../best-known.tsv");
const SOLVERS: [&str; 3] = ["detour", "vrp-core", "vrp-core-all"];

struct Outcome {
    name: String,
    solver: usize,
    vehicles: usize,
    distance: f64,
    seconds: f64,
}

fn best_known() -> Result<BTreeMap<String, (usize, f64)>> {
    BEST_KNOWN
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let mut fields = line.split('\t');
            let mut field = || fields.next().context("a short line");
            Ok((field()?.to_string(), (field()?.parse()?, field()?.parse()?)))
        })
        .collect()
}

fn run(path: &PathBuf, solver: usize, limit: Duration) -> Result<Outcome> {
    let text = std::fs::read_to_string(path)?;
    let instance = Instance::parse(&text)?;
    let started = Instant::now();
    let routes = if solver == 0 {
        detour::solve(&instance, limit)
    } else {
        yardstick::solve(&text, limit, solver == 2)?
    };
    let seconds = started.elapsed().as_secs_f64();
    let (vehicles, distance) = instance.check(&routes)?;
    let name = path.file_stem().context("no file name")?;
    Ok(Outcome {
        name: name.to_string_lossy().to_lowercase(),
        solver,
        vehicles,
        distance,
        seconds,
    })
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut next = || {
        args.next()
            .context("usage: <directory> <seconds> <at once> <report>")
    };
    let directory = next()?;
    let limit = Duration::from_secs(next()?.parse()?);
    let at_once: usize = next()?.parse()?;
    let report = next()?;
    let solvers = if args.next().as_deref() == Some("every-core") {
        2..3
    } else {
        0..2
    };

    let mut paths: Vec<PathBuf> = std::fs::read_dir(&directory)?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<_>>()?;
    paths.retain(|path| {
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
    });
    paths.sort();

    let jobs: Vec<(&PathBuf, usize)> = paths
        .iter()
        .flat_map(|path| solvers.clone().map(move |solver| (path, solver)))
        .collect();
    let next_job = AtomicUsize::new(0);
    let outcomes = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..at_once {
            scope.spawn(|| {
                while let Some(&(path, solver)) = jobs.get(next_job.fetch_add(1, Ordering::Relaxed))
                {
                    match run(path, solver, limit) {
                        Ok(outcome) => outcomes.lock().expect("not poisoned").push(outcome),
                        Err(error) => {
                            eprintln!("{} {}: {error:#}", path.display(), SOLVERS[solver]);
                        }
                    }
                }
            });
        }
    });

    let mut outcomes = outcomes.into_inner()?;
    outcomes.sort_by(|a, b| (&a.name, a.solver).cmp(&(&b.name, b.solver)));
    let best = best_known()?;
    let mut table = String::from(
        "instance\tsolver\tvehicles\tdistance\tbest_vehicles\tbest_distance\tseconds\n",
    );
    for o in &outcomes {
        let (vehicles, distance) = best.get(&o.name).context("no best known result")?;
        writeln!(
            table,
            "{}\t{}\t{}\t{:.2}\t{vehicles}\t{distance:.2}\t{:.1}",
            o.name, SOLVERS[o.solver], o.vehicles, o.distance, o.seconds
        )?;
    }
    // A file, because the other solver prints its own notes to the terminal.
    std::fs::write(&report, table)?;
    Ok(())
}
