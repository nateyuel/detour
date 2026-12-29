//! `vrp-core`, an established open source solver, on one thread or on every core.

use std::{sync::Arc, time::Duration};

use anyhow::{Context, Result, anyhow};
use vrp_core::{
    models::{problem::JobIdDimension, solution::Activity},
    prelude::{Solver, VrpConfigBuilder},
    rosomaxa::utils::{Environment, Parallelism},
};
use vrp_scientific::solomon::SolomonProblem;

pub fn solve(text: &str, limit: Duration, every_core: bool) -> Result<Vec<Vec<usize>>> {
    let problem = Arc::new(
        text.to_string()
            .read_solomon(false)
            .map_err(|e| anyhow!("{e}"))?,
    );
    let environment = Arc::new(Environment {
        parallelism: if every_core {
            Parallelism::default()
        } else {
            Parallelism::new(1, 1)
        },
        logger: Arc::new(|_| {}),
        ..Environment::default()
    });
    let config = VrpConfigBuilder::new(problem.clone())
        .set_environment(environment)
        .prebuild()
        .map_err(|e| anyhow!("{e}"))?
        .with_max_time(Some(usize::try_from(limit.as_secs())?))
        .build()
        .map_err(|e| anyhow!("{e}"))?;
    let solution = Solver::new(problem, config)
        .solve()
        .map_err(|e| anyhow!("{e}"))?;
    solution
        .routes
        .iter()
        .map(|route| {
            route
                .tour
                .all_activities()
                .filter_map(Activity::retrieve_job)
                .map(|job| {
                    let id = job
                        .dimens()
                        .get_job_id()
                        .context("a job without a number")?;
                    Ok(id.parse()?)
                })
                .collect()
        })
        .collect()
}
