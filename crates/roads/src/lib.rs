//! Travel times and route shapes over a road network from `OpenStreetMap`.
//!
//! The network is prepared once as a contraction hierarchy, after which a route
//! across the city takes microseconds.

mod connected;
mod osm;

use std::{collections::HashMap, io::Read};

use anyhow::{Result, ensure};
use fast_paths::{FastGraph, InputGraph, PathCalculator};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};

pub use osm::Access;

/// Main roads of central Bristol. Data © `OpenStreetMap` contributors, `ODbL`.
const BRISTOL: &[u8] = include_bytes!("../data/bristol.json.gz");

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub lat: f64,
    pub lon: f64,
}

/// A junction of one [`Network`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Junction(usize);

#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub seconds: u32,
    /// The line to draw, along the road.
    pub shape: Vec<Position>,
}

struct Leg {
    seconds: u32,
    shape: Vec<Position>,
}

pub struct Network {
    positions: Vec<Position>,
    /// The quickest road from one junction straight to the next.
    legs: HashMap<(usize, usize), Leg>,
    /// For each junction, where its roads lead and how long they take.
    roads: Vec<Vec<(usize, u32)>>,
    graph: FastGraph,
}

impl std::fmt::Debug for Network {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Network")
            .field("junctions", &self.positions.len())
            .field("legs", &self.legs.len())
            .finish_non_exhaustive()
    }
}

impl Network {
    /// The network built into the binary.
    ///
    /// # Errors
    ///
    /// If the built-in extract cannot be read, which the tests rule out.
    pub fn bristol() -> Result<Self> {
        Self::from_overpass(GzDecoder::new(BRISTOL), Access::Vans)
    }

    /// Build a network from the JSON of an Overpass `out geom` query.
    ///
    /// # Errors
    ///
    /// If the input is not such an extract or holds no connected roads.
    pub fn from_overpass(extract: impl Read, access: Access) -> Result<Self> {
        let (segments, junctions) = osm::segments(extract, access)?;
        let edges: Vec<(usize, usize)> = segments
            .iter()
            .flat_map(|s| {
                let back = (!s.one_way).then_some((s.to, s.from));
                std::iter::once((s.from, s.to)).chain(back)
            })
            .collect();
        let keep = connected::largest_component(junctions, &edges);

        // Number the junctions that are kept without gaps.
        let mut ids = vec![None; junctions];
        let mut positions = Vec::new();
        let mut legs: HashMap<(usize, usize), Leg> = HashMap::new();
        for segment in segments {
            if !(keep[segment.from] && keep[segment.to]) {
                continue;
            }
            let mut id = |old: usize, at: Position| {
                *ids[old].get_or_insert_with(|| {
                    positions.push(at);
                    positions.len() - 1
                })
            };
            let from = id(segment.from, segment.shape[0]);
            let to = id(segment.to, segment.shape[segment.shape.len() - 1]);
            let mut add = |from, to, shape: Vec<Position>| {
                let quicker = legs
                    .get(&(from, to))
                    .is_none_or(|leg| segment.seconds < leg.seconds);
                if quicker {
                    let seconds = segment.seconds;
                    legs.insert((from, to), Leg { seconds, shape });
                }
            };
            if !segment.one_way {
                add(to, from, segment.shape.iter().rev().copied().collect());
            }
            add(from, to, segment.shape);
        }
        ensure!(!positions.is_empty(), "the extract has no connected roads");

        let mut input = InputGraph::new();
        let mut roads = vec![Vec::new(); positions.len()];
        // Sorted, so the same extract always prepares the same graph.
        let mut ordered: Vec<_> = legs.iter().collect();
        ordered.sort_unstable_by_key(|&(&ends, _)| ends);
        for (&(from, to), leg) in ordered {
            input.add_edge(from, to, leg.seconds as usize);
            roads[from].push((to, leg.seconds));
        }
        input.freeze();
        let graph = fast_paths::prepare(&input);
        Ok(Self {
            positions,
            legs,
            roads,
            graph,
        })
    }

    /// Every junction of the network.
    pub fn junctions(&self) -> impl ExactSizeIterator<Item = Junction> {
        (0..self.positions.len()).map(Junction)
    }

    /// The roads leading straight on from `junction`, with their driving times.
    pub fn roads_from(&self, junction: Junction) -> impl Iterator<Item = (Junction, u32)> {
        let roads = self.roads[junction.0].iter();
        roads.map(|&(to, seconds)| (Junction(to), seconds))
    }

    #[must_use]
    pub fn position(&self, junction: Junction) -> Position {
        self.positions[junction.0]
    }

    /// The junction closest to `to`, which is where a van stops for an address.
    #[must_use]
    pub fn nearest(&self, to: Position) -> Junction {
        let east = to.lat.to_radians().cos();
        let distance = |at: &Position| (at.lat - to.lat).hypot((at.lon - to.lon) * east);
        let closest = (0..self.positions.len())
            .min_by(|&a, &b| distance(&self.positions[a]).total_cmp(&distance(&self.positions[b])));
        Junction(closest.unwrap_or_default())
    }

    /// Something to ask for many routes with. Reusing it avoids an allocation per
    /// route.
    #[must_use]
    pub fn router(&self) -> Router<'_> {
        Router {
            network: self,
            calculator: fast_paths::create_calculator(&self.graph),
        }
    }
}

pub struct Router<'a> {
    network: &'a Network,
    calculator: PathCalculator,
}

impl std::fmt::Debug for Router<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Router").finish_non_exhaustive()
    }
}

impl Router<'_> {
    /// Driving time in seconds. Every pair of junctions is connected.
    #[allow(clippy::missing_panics_doc)] // unreachable: one connected component
    pub fn seconds(&mut self, from: Junction, to: Junction) -> u32 {
        let path = self
            .calculator
            .calc_path(&self.network.graph, from.0, to.0)
            .expect("the network is strongly connected");
        u32::try_from(path.get_weight()).expect("a drive across a city fits in 32 bits")
    }

    /// The quickest route and the line it follows.
    #[allow(clippy::missing_panics_doc)] // unreachable: one connected component
    pub fn route(&mut self, from: Junction, to: Junction) -> Route {
        let path = self
            .calculator
            .calc_path(&self.network.graph, from.0, to.0)
            .expect("the network is strongly connected");
        let mut shape = vec![self.network.positions[from.0]];
        for pair in path.get_nodes().windows(2) {
            let leg = &self.network.legs[&(pair[0], pair[1])];
            shape.extend_from_slice(&leg.shape[1..]);
        }
        Route {
            seconds: u32::try_from(path.get_weight()).expect("fits in 32 bits"),
            shape,
        }
    }

    /// Driving times between every pair of `stops`, row by row from each stop.
    pub fn table(&mut self, stops: &[Junction]) -> Vec<Vec<u32>> {
        stops
            .iter()
            .map(|&from| stops.iter().map(|&to| self.seconds(from, to)).collect())
            .collect()
    }
}
