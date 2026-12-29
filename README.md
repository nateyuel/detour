# Detour

Repairs a day of field visits when a van breaks down or a job runs late, and shows which customers need to hear about it.

> Work in progress. So far: the project skeleton, CI and the road network. The repair engine and the dispatch desk are not built yet.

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
