//! The sample day every visitor starts with: made-up customers at real places in
//! Bristol. Building it once takes the road network and a morning's planning, so
//! each new day is a copy.

use std::{collections::BTreeMap, sync::Arc};

use anyhow::Result;
use detour_engine::{Day, Engineer, Job, JobId, Search, Travel, at};
use detour_roads::{Junction, Network, Position};
use serde::{Deserialize, Serialize};

const DATA: &str = include_str!("../data/sample-day.json");
/// When the demo is picked up: late enough for work to be under way.
const OPENS_AT: u32 = at(11, 4);

/// What is known about a customer's visit beyond what the engine needs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Customer {
    pub name: String,
    pub kind: String,
    pub street: String,
    pub number: u32,
    pub position: Position,
}

/// An address an urgent call can come from.
#[derive(Debug)]
pub struct Spare {
    pub site: usize,
    pub street: String,
    pub position: Position,
}

#[derive(Debug)]
pub struct Sample {
    roads: Arc<Network>,
    /// The junction of each site, by its number in the travel table.
    junctions: Vec<Junction>,
    pub depot: Position,
    pub day: Day,
    pub customers: BTreeMap<JobId, Customer>,
    pub spares: Vec<Spare>,
}

#[derive(Deserialize)]
struct File {
    depot: Position,
    team: Vec<Member>,
    jobs: Vec<Visit>,
    spare: Vec<Address>,
}

#[derive(Deserialize)]
struct Member {
    name: String,
    heat_pumps: bool,
}

#[derive(Deserialize)]
struct Visit {
    customer: String,
    kind: String,
    street: String,
    number: u32,
    position: Position,
    from: u32,
    to: u32,
    minutes: u32,
    heat_pump: bool,
}

#[derive(Deserialize)]
struct Address {
    street: String,
    position: Position,
}

/// Five decimals of a degree is about a metre. More would only be sent, not seen.
fn metre(degrees: f64) -> f64 {
    (degrees * 1e5).round() / 1e5
}

impl Sample {
    /// The lines to draw for drives between pairs of sites, each point as
    /// longitude then latitude. `None` if a site does not exist.
    #[must_use]
    pub fn shapes(&self, pairs: &[(usize, usize)]) -> Option<Vec<Vec<[f64; 2]>>> {
        let mut router = self.roads.router();
        pairs
            .iter()
            .map(|&(from, to)| {
                let (from, to) = (self.junctions.get(from)?, self.junctions.get(to)?);
                let shape = router.route(*from, *to).shape;
                Some(shape.iter().map(|p| [metre(p.lon), metre(p.lat)]).collect())
            })
            .collect()
    }

    /// Build the day from the data in the binary.
    ///
    /// # Errors
    ///
    /// If the built-in data cannot be read, which the tests rule out.
    pub fn load() -> Result<Self> {
        let file: File = serde_json::from_str(DATA)?;
        let network = Network::bristol()?;

        // Site 0 is the depot, then each job, then each spare address.
        let places: Vec<Position> = std::iter::once(file.depot)
            .chain(file.jobs.iter().map(|j| j.position))
            .chain(file.spare.iter().map(|a| a.position))
            .collect();
        let junctions: Vec<_> = places.iter().map(|&p| network.nearest(p)).collect();
        let travel = Travel::new(&network.router().table(&junctions));

        let mut jobs = BTreeMap::new();
        let mut customers = BTreeMap::new();
        for ((id, site), visit) in (1..).zip(1..).zip(file.jobs) {
            jobs.insert(
                id,
                Job {
                    site,
                    duration: visit.minutes * 60,
                    from: visit.from * 60,
                    to: visit.to * 60,
                    heat_pump: visit.heat_pump,
                },
            );
            customers.insert(
                id,
                Customer {
                    name: visit.customer,
                    kind: visit.kind,
                    street: visit.street,
                    number: visit.number,
                    position: visit.position,
                },
            );
        }
        let first_spare = jobs.len() + 1;
        let spares = (first_spare..)
            .zip(file.spare)
            .map(|(site, a)| Spare {
                site,
                street: a.street,
                position: a.position,
            })
            .collect();

        let team = file
            .team
            .into_iter()
            .map(|m| Engineer {
                name: m.name,
                heat_pumps: m.heat_pumps,
            })
            .collect();
        let mut day = Day::new(travel, 0, team, jobs);
        let morning = day.plan(Search::default());
        day.apply(&morning);
        day.advance(OPENS_AT);
        Ok(Self {
            roads: Arc::new(network),
            junctions,
            depot: file.depot,
            day,
            customers,
            spares,
        })
    }
}
