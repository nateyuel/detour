# Detour

Repairs a day of field visits when a van breaks down or a job runs late, and shows which customers need to hear about it.

> Work in progress. So far: the project skeleton, a health check and CI. The repair engine, the road network and the dispatch desk are not built yet.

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
