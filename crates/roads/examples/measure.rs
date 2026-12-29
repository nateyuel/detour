//! What preparing and querying the built-in network costs:
//! `cargo run --release -p detour-roads --example measure`.

use std::{collections::HashMap, time::Instant};

use detour_roads::{Access, Network};
use flate2::read::GzDecoder;

fn main() -> anyhow::Result<()> {
    let started = Instant::now();
    let vans = Network::bristol()?;
    println!("prepared {vans:?} in {:?}", started.elapsed());

    let stops: Vec<_> = vans
        .junctions()
        .step_by(vans.junctions().len() / 200)
        .take(200)
        .collect();
    let mut router = vans.router();
    let started = Instant::now();
    let table = router.table(&stops);
    println!("{0} by {0} table in {1:?}", table.len(), started.elapsed());

    // How much the closed roads mattered.
    let extract = GzDecoder::new(&include_bytes!("../data/bristol.json.gz")[..]);
    let all = Network::from_overpass(extract, Access::Everything)?;
    let at: HashMap<_, _> = all
        .junctions()
        .map(|j| {
            (
                (all.position(j).lat.to_bits(), all.position(j).lon.to_bits()),
                j,
            )
        })
        .collect();
    let same: Vec<_> = stops
        .iter()
        .map(|&s| {
            at[&(
                vans.position(s).lat.to_bits(),
                vans.position(s).lon.to_bits(),
            )]
        })
        .collect();
    let open = all.router().table(&same);
    let pairs = table.iter().flatten().zip(open.iter().flatten());
    let longer: Vec<u32> = pairs
        .filter(|(legal, any)| legal > any)
        .map(|(legal, any)| legal - any)
        .collect();
    println!(
        "{} of {} drives are longer without closed roads, the worst by {} s",
        longer.len(),
        200 * 199,
        longer.iter().max().copied().unwrap_or_default()
    );
    Ok(())
}
