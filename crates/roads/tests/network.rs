use std::collections::{BinaryHeap, HashMap};

use detour_roads::{Access, Junction, Network, Position};
use flate2::read::GzDecoder;

const EXTRACT: &[u8] = include_bytes!("../data/bristol.json.gz");
/// Travel times computed by the design mockup's own Dijkstra search, which shares
/// no code with this crate.
const MOCKUP: &str = include_str!("fixtures/mockup-times.tsv");

/// The mockup's grid: whole metres east and south of the extract's corner.
fn grid(at: Position) -> (i64, i64) {
    let east = 111_320.0 * f64::midpoint(51.420, 51.500).to_radians().cos();
    #[allow(clippy::cast_possible_truncation)]
    let whole = |metres: f64| metres.round_ties_even() as i64;
    (
        whole((at.lon + 2.660) * east),
        whole((51.500 - at.lat) * 110_574.0),
    )
}

#[test]
fn matches_the_mockup_on_1000_random_pairs() {
    let network = Network::from_overpass(GzDecoder::new(EXTRACT), Access::Everything).unwrap();
    let by_place: HashMap<_, _> = network
        .junctions()
        .map(|j| (grid(network.position(j)), j))
        .collect();
    let mut router = network.router();

    let mut pairs = 0;
    let mut different = Vec::new();
    for line in MOCKUP.lines().filter(|line| !line.starts_with('#')) {
        let n: Vec<i64> = line
            .split('\t')
            .map(|field| field.parse().unwrap())
            .collect();
        let (from, to) = (by_place[&(n[0], n[1])], by_place[&(n[2], n[3])]);
        let seconds = i64::from(router.seconds(from, to));
        if seconds != n[4] {
            different.push((line, seconds));
        }
        pairs += 1;
    }

    assert_eq!(pairs, 1000);
    assert!(
        different.is_empty(),
        "{} differ: {:?}",
        different.len(),
        &different[..different.len().min(5)]
    );
}

/// Two places joined by a short road with the given tags and by a longer open one.
/// Returns whether a van takes the short road there, and back.
fn uses_short_road(tags: &str) -> (bool, bool) {
    let extract = format!(
        r#"{{"elements": [
            {{"tags": {{"highway": "tertiary"{tags}}},
              "geometry": [{{"lat": 51.45, "lon": -2.60}}, {{"lat": 51.45, "lon": -2.59}}]}},
            {{"tags": {{"highway": "tertiary"}},
              "geometry": [{{"lat": 51.45, "lon": -2.60}}, {{"lat": 51.46, "lon": -2.595}},
                           {{"lat": 51.45, "lon": -2.59}}]}}
        ]}}"#
    );
    let network = Network::from_overpass(extract.as_bytes(), Access::Vans).unwrap();
    let place = |lon| network.nearest(Position { lat: 51.45, lon });
    let (west, east) = (place(-2.60), place(-2.59));
    let mut router = network.router();
    let mut direct = |from, to| router.route(from, to).shape.len() == 2;
    (direct(west, east), direct(east, west))
}

#[test]
fn vans_keep_to_the_roads_and_directions_open_to_them() {
    for (tags, expected) in [
        ("", (true, true)),
        (r#", "oneway": "yes""#, (true, false)),
        (r#", "oneway": "-1""#, (false, true)),
        (r#", "junction": "roundabout""#, (true, false)),
        (r#", "access": "private""#, (false, false)),
        (r#", "vehicle": "no""#, (false, false)),
        (r#", "motor_vehicle": "permit""#, (false, false)),
        (r#", "goods": "no""#, (false, false)),
        (r#", "motor_vehicle": "destination""#, (true, true)),
        (r#", "access": "no", "motor_vehicle": "yes""#, (true, true)),
        (r#", "vehicle:forward": "no""#, (false, true)),
        (r#", "motor_vehicle:backward": "no""#, (true, false)),
        (
            r#", "oneway": "yes", "vehicle:forward": "no""#,
            (false, false),
        ),
    ] {
        assert_eq!(uses_short_road(tags), expected, "{tags}");
    }
}

#[test]
fn most_of_the_city_is_left_once_closed_roads_are_gone() {
    let network = Network::bristol().unwrap();

    assert!(network.junctions().len() > 3000);
}

#[test]
fn a_route_is_a_line_from_start_to_finish() {
    let network = Network::bristol().unwrap();
    let junctions: Vec<Junction> = network.junctions().collect();
    let mut router = network.router();

    for i in 0..200 {
        let from = junctions[(i * 7919) % junctions.len()];
        let to = junctions[(i * 104_729 + 13) % junctions.len()];

        let route = router.route(from, to);

        assert_eq!(route.seconds, router.seconds(from, to));
        assert_eq!(route.shape.first(), Some(&network.position(from)));
        assert_eq!(route.shape.last(), Some(&network.position(to)));
        assert!(route.shape.windows(2).all(|pair| pair[0] != pair[1]));
    }
}

/// The hierarchy is only a shortcut: it must agree with a plain search over its own
/// one-step routes.
#[test]
fn agrees_with_a_plain_search() {
    let network = Network::bristol().unwrap();
    let junctions: Vec<Junction> = network.junctions().collect();
    let mut router = network.router();
    let source = junctions[0];
    let table = router.table(&junctions[..40]);

    let mut best = HashMap::from([(source, 0)]);
    let mut queue = BinaryHeap::from([(std::cmp::Reverse(0), 0)]);
    while let Some((std::cmp::Reverse(so_far), index)) = queue.pop() {
        let node = junctions[index];
        if so_far > best[&node] {
            continue;
        }
        for (next, seconds) in network.roads_from(node) {
            let total = so_far + seconds;
            if best.get(&next).is_none_or(|&known| total < known) {
                best.insert(next, total);
                let at = junctions.iter().position(|&j| j == next).unwrap();
                queue.push((std::cmp::Reverse(total), at));
            }
        }
    }

    assert_eq!(best.len(), junctions.len(), "every junction is reachable");
    for (to, &junction) in junctions[..40].iter().enumerate() {
        assert_eq!(table[0][to], best[&junction]);
    }
}

#[test]
fn an_address_snaps_to_the_closest_junction() {
    let network = Network::bristol().unwrap();
    let junction = network.junctions().nth(100).unwrap();
    let at = network.position(junction);

    let nearby = Position {
        lat: at.lat + 0.000_01,
        lon: at.lon,
    };

    assert_eq!(network.nearest(nearby), junction);
}

#[test]
fn rejects_input_that_is_not_an_extract() {
    let error = Network::from_overpass(&b"{}"[..], Access::Vans).unwrap_err();

    assert_eq!(error.to_string(), "not an Overpass extract");
}
