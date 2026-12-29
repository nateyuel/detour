# Detour

Repairs a day of field visits when a van breaks down or a job runs late, and shows which customers need to hear about it.

> Work in progress. So far: the road network and the repair engine. The server does not use them yet, and the dispatch desk is not built.

## Roads

Travel times come from Detour's own road network, not a paid map service: main
roads of central Bristol from OpenStreetMap, one-way streets and access
restrictions included, prepared once as a contraction hierarchy with
[`fast_paths`](https://github.com/easbar/fast_paths).

```bash
cargo run --release -p detour-roads --example measure
```

On a four-core laptop the network of 3,487 junctions is prepared in about 0.2 s,
and a table of 200 by 200 drives takes about 0.2 s.

The times are estimates from a fixed town speed per road class, with no traffic.
Turn restrictions and closures at certain hours are not read, and residential
streets are not in the extract yet.

Map data © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright),
ODbL.

## Repairs

The engine takes a day, hears what happened (a van off the road, an engineer
running late, an urgent call, a promise to keep) and proposes up to five repairs.
Each one trades customers to call against extra driving, and every moved visit
comes with a reason worked out from the plan. Nothing changes until one is
applied.

It places waiting jobs where they hurt least, improves the result by moving and
swapping jobs, then repeatedly takes out a few neighbouring ones and places them
again.

Six rules hold on 10,000 random disruptions, checked by code that shares nothing
with the engine: no job is lost or done twice, work under way never changes, only
trained engineers get heat pump jobs, nothing starts in the past or before its
window, a van that is off gets no new work, and a job nobody can do is reported.
The same run checks that no reason blames a breakdown or delay that did not
happen, and that visits planned while a van was off are never counted as done,
even if the repair was ignored.

```bash
cargo run --release -p detour-engine --example measure
```

| After a van breaks down | Time for all repairs, four-core laptop |
|---|---|
| 46 jobs, 8 engineers | 0.06 s |
| 200 jobs, 32 engineers | 0.8 s |
| 500 jobs, 80 engineers | 4 s |

Over 40 sample breakdowns, the rebuilding rounds saved 6% of extra driving and 3
of 175 customer calls compared with moving and swapping alone. Quality against
published benchmarks has not been measured yet.

## Run

Requirements: Docker with Compose.

```bash
docker compose up --build
```

- Web app: http://localhost:3200
- API health: http://localhost:8200/health

## Develop

The server is Rust 1.95 and the web app is Next.js on Node 24.

```bash
docker compose up -d db
DATABASE_URL=postgres://detour:detour@localhost:5433/detour cargo run -p detour-server
cargo test --workspace
```

```bash
cd web
npm install
npm run dev
npm test
```

## Layout

| Path | What it holds |
|---|---|
| `crates/engine` | The repair search. No input or output |
| `crates/roads` | Travel times and route shapes |
| `crates/server` | The API |
| `web` | The web app |
