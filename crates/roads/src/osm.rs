//! Reads an Overpass extract and cuts its roads into segments between junctions.

use std::{collections::HashMap, io::Read};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::Position;

/// Seconds added to every segment for slowing down and turning.
const JUNCTION_SECONDS: u32 = 4;

#[derive(Deserialize)]
struct Extract {
    elements: Vec<Way>,
}

#[derive(Deserialize)]
struct Way {
    geometry: Vec<Position>,
    tags: HashMap<String, String>,
}

impl Way {
    fn tag(&self, key: &str) -> Option<&str> {
        self.tags.get(key).map(String::as_str)
    }

    /// Whether vans are banned from the road, or from one direction of it when
    /// `direction` is `:forward` or `:backward`. The most specific tag wins.
    ///
    /// Bans that only apply at certain hours are not read.
    fn bans_vans(&self, direction: &str) -> bool {
        let access = ["goods", "motor_vehicle", "vehicle", "access"]
            .iter()
            .find_map(|key| self.tag(&format!("{key}{direction}")));
        matches!(access, Some("no" | "private" | "permit"))
    }

    /// Whether the road can be driven in the order it was drawn, and against it.
    fn directions(&self, access: Access) -> (bool, bool) {
        let one_way = matches!(self.tag("oneway"), Some("yes" | "1" | "true"))
            || self.tag("junction") == Some("roundabout")
            || self
                .tag("highway")
                .is_some_and(|h| h.starts_with("motorway"));
        let (forward, backward) = match self.tag("oneway") {
            Some("-1") => (false, true),
            _ => (true, !one_way),
        };
        if access == Access::Everything {
            return (forward, backward);
        }
        let open = !self.bans_vans("");
        (
            open && forward && !self.bans_vans(":forward"),
            open && backward && !self.bans_vans(":backward"),
        )
    }
}

/// Town average speed for a road class, in km/h. Links drive like their road.
fn speed(highway: &str) -> Option<f64> {
    Some(match highway.trim_end_matches("_link") {
        "motorway" => 85.0,
        "trunk" => 42.0,
        "primary" => 32.0,
        "secondary" => 28.0,
        "tertiary" => 26.0,
        "unclassified" => 20.0,
        _ => return None,
    })
}

/// A stretch of road between two junctions.
pub(crate) struct Segment {
    pub from: usize,
    pub to: usize,
    pub seconds: u32,
    pub one_way: bool,
    /// From `from` to `to`, both ends included.
    pub shape: Vec<Position>,
}

/// Which roads to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Only roads a van may legally use.
    Vans,
    /// Every road in the extract, closed or not. The design mockup routed this
    /// way, so the test that compares against it does too.
    Everything,
}

/// Whole metres east and south of the extract's corner.
///
/// The mockup measured on this grid, and matching it exactly keeps the two sets of
/// travel times comparable.
fn metres(position: Position) -> (f64, f64) {
    const SOUTH: f64 = 51.420;
    const NORTH: f64 = 51.500;
    const WEST: f64 = -2.660;
    let per_degree_east = 111_320.0 * f64::midpoint(SOUTH, NORTH).to_radians().cos();
    (
        ((position.lon - WEST) * per_degree_east).round_ties_even(),
        ((NORTH - position.lat) * 110_574.0).round_ties_even(),
    )
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a short, positive time
fn seconds(shape: &[Position], kmh: f64) -> u32 {
    let length: f64 = shape
        .windows(2)
        .map(|pair| {
            let (a, b) = (metres(pair[0]), metres(pair[1]));
            (a.0 - b.0).hypot(a.1 - b.1)
        })
        .sum();
    (length / (kmh / 3.6)).round_ties_even() as u32 + JUNCTION_SECONDS
}

/// Ways that cross share the exact coordinates of the shared node.
fn key(position: Position) -> (u64, u64) {
    (position.lat.to_bits(), position.lon.to_bits())
}

/// The segments of an extract, and how many junction ids they use.
pub(crate) fn segments(extract: impl Read, access: Access) -> Result<(Vec<Segment>, usize)> {
    let extract: Extract = serde_json::from_reader(extract).context("not an Overpass extract")?;
    let ways: Vec<Way> = extract
        .elements
        .into_iter()
        .filter(|way| way.directions(access) != (false, false))
        .collect();

    let mut uses: HashMap<(u64, u64), u32> = HashMap::new();
    for &point in ways.iter().flat_map(|way| &way.geometry) {
        *uses.entry(key(point)).or_default() += 1;
    }

    let mut ids: HashMap<(u64, u64), usize> = HashMap::new();
    let mut id = |point: Position| {
        let next = ids.len();
        *ids.entry(key(point)).or_insert(next)
    };
    let mut segments = Vec::new();
    for way in ways {
        let Some(highway) = way.tag("highway") else {
            continue;
        };
        let Some(kmh) = speed(highway) else {
            continue;
        };
        let (forward, backward) = way.directions(access);
        let one_way = !(forward && backward);
        let mut points = way.geometry;
        if !forward {
            points.reverse();
        }

        let mut start = 0;
        for end in 1..points.len() {
            if uses[&key(points[end])] > 1 || end == points.len() - 1 {
                let shape = points[start..=end].to_vec();
                start = end;
                if key(shape[0]) != key(points[end]) {
                    segments.push(Segment {
                        from: id(shape[0]),
                        to: id(points[end]),
                        seconds: seconds(&shape, kmh),
                        one_way,
                        shape,
                    });
                }
            }
        }
    }
    let junctions = ids.len();
    Ok((segments, junctions))
}
