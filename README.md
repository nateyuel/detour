# Detour

Repairs a day of field visits when a van breaks down or a job runs late, and shows which customers need to hear about it.

> Work in progress. So far: the road network, the repair engine, the live server, the dispatch desk, the map, the phone screens, typed messages and the evidence page.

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
swapping jobs, then repeatedly takes some out and places them again: a
neighbourhood, a run of visits from nearby rounds, or a whole round. A worse
answer is sometimes kept for a while so that a better one can be reached.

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

| After a van breaks down, 15 times each | Typical time for all repairs, four-core laptop | Slowest |
|---|---|---|
| 46 jobs, 8 engineers | 0.01 s | 0.02 s |
| 200 jobs, 32 engineers | 0.15 s | 0.26 s |
| 500 jobs, 80 engineers | 0.81 s | 1.2 s |

The target was under 1 s at 200 jobs. Over 40 sample breakdowns, the rebuilding
rounds saved 9% of extra driving compared with moving and swapping alone, for 163
customer calls instead of 162.

A repair is gentler than planning again. Over 100 breakdowns at 46 jobs, against the
same search starting from scratch for the least driving, with five times the effort.
A call means a visit that moves by more than 15 minutes or goes to another engineer:

| | Customer calls, typical | Calls, most | Driving added, average |
|---|---|---|---|
| Detour, fewest calls | 4 | 9 | 23 min |
| Detour, least driving | 14 | 27 | 5 min less |
| Planned again from scratch | 20 | 36 | 7 min less |

No plan left a job undone, and each had 2 late visits in all.

```bash
cargo run --release -p detour-engine --example evidence
```

## Live days

Each day is a room: one task owns it, takes changes one at a time, saves each
accepted one and sends the whole day to every screen watching. A screen that
drops out reconnects and is up to date from the first message. The server speaks
every 10 s, so one that hears nothing for 25 s knows its connection is dead.

- A day is its starting point plus its events, so it is rebuilt exactly after a
  restart. Events are only ever added.
- A repair is a proposal until someone applies it. If the day has moved past it,
  it is refused and a new one is offered.
- Undo puts the previous plan back, unless a van has already left on the new one.
- Every visitor gets a day of their own, deleted after 24 hours. Customers are
  made-up samples at real places.

| Request | Does |
|---|---|
| `POST /days` | Makes a day and returns its id |
| `GET /days/{id}/live` | A `WebSocket`: the day after every change, and commands back |
| `POST /days/{id}/read` | Reads a typed message into a form. Changes nothing |
| `GET /legs?pairs=0-5,5-12` | The roads that drives between two places follow |

A web page on another address must be listed in `WEB_ORIGINS` to create a day.

A test runs two screens through 200 random actions and dropped connections,
compares them after every one, then restarts the server and compares again.

## Dispatch desk

The day as a timeline, one row for each engineer. Report what happened, compare
the repairs, read why each customer has a new time, then apply or discard.

- Yellow means a repair changed it, and nothing else. Red means late, off the
  road or impossible.
- Every sentence on screen is filled from what the engine computed. Customer
  messages are shown, never sent.
- The board is one tab stop: arrow keys move between visits, Escape closes one.
- The address holds the day, so sending the link puts a second person on it.

## Map and phones

Vans move along the real roads as the clock runs. "On the road" shows the same
day on an engineer's phone and a customer's: an engineer can report running late,
and a customer's answer appears on the desk.

The map is drawn by MapLibre from one file in the repository, so it needs no map
service or key. `npm run map` in `web` rebuilds it from OpenStreetMap, under the
[Open Database Licence](https://www.openstreetmap.org/copyright). It only draws:
driving times come from the main-road network above.

## Typed messages

Type "Owen is out until 2pm" and a language model fills in a small form: what
happened, who, how late, until when. That is all it does. It never plans, and
nothing is reported until a person confirms the form.

- Code checks each field against the message. A name that is not in the text, or a
  number that does not match its digits, is left blank for the person to fill in.
  Amounts in words ("half an hour") are taken from the model and shown.
- A question, two events at once or a time that has passed gets a reason, not a
  form.
- If the first model fails, the second is asked. If neither answers, the buttons
  do the same job.

It needs a key from [Groq](https://console.groq.com/keys),
[Google AI Studio](https://aistudio.google.com/apikey) or both. Copy
`.env.example` to `.env` and fill it in. Everything else works without one. What is
typed in the box, with the engineers' first names, is sent to that provider.

[`messages.tsv`](crates/server/data/messages.tsv) holds 80 messages with the form each
should give, written before any model saw them. After a first run on 60, which Groq's
`gpt-oss-120b` read 55 of exactly, the instructions were improved once and 20 new
messages added. One run of each model on 30 December 2026, free plans:

| | Groq, `gpt-oss-20b` | Gemini, `gemini-3.5-flash-lite` |
|---|---|---|
| Exactly right, of 80 | 75 | 68 |
| Exactly right, of the 20 new ones | 19 | 16 |
| Refused, or left blank, more than needed | 4 | 2 |
| Wrong | 1 | 0 |
| No answer | 0 | 10 |
| Typical time to answer | 0.46 s | 1.5 s |

The wrong one took "Dev is off tomorrow" for today. Code now refuses that, and the
table shows the run from before it did. With 80 messages these are a first check, not
an error rate. Groq counts a free plan's 100 requests a day by account and model.

To repeat it, in nine minutes or more to stay inside a free plan:

```bash
set -a; . ./.env; set +a
cargo run -p detour-server --example read -- groq 2026-12-30
```

## Evidence page

`/evidence` shows how fast repairs are, how few customers they disturb, how the search
compares and how well messages are read, each with what it does not prove. It holds
only numbers worked out from the results files in `crates`: `npm run evidence` in
`web` rebuilds them, and a test fails if they are out of date.

## Benchmarks

The same search, given the rules of two published sets of routing problems with
time windows and vehicle capacity, next to
[`vrp-core`](https://github.com/reinterpretcat/vrp) 1.25. Each solver had the
same time limit on the same laptop, and one thread unless the table says
otherwise. Every answer was checked by separate code. Fewer vehicles ranks first,
then less distance.

| Solomon, 56 instances of 100 customers, 10 s | Detour | `vrp-core` | `vrp-core`, all 4 cores |
|---|---|---|---|
| Vehicles used (best known: 405) | 429 | 436 | 435 |
| Instances with the best known vehicle count | 33 | 31 | 32 |
| Distance above best known, on those instances | 1.9% | 6.4% | 3.7% |

| Homberger, 60 instances of 200 customers, 30 s | Detour | `vrp-core` |
|---|---|---|
| Vehicles used (best known: 694) | 713 | 719 |
| Instances with the best known vehicle count | 42 | 35 |
| Distance above best known, on those instances | 3.2% | 12.6% |

What this does not show: that Detour's search is the better solver. `vrp-core`
handles many more kinds of problem and is built for longer runs than these, and
it gains a lot from using every core. That was only measured on the first set.
Detour still needs more vehicles than the best known results, mostly on
instances with random or mixed locations. One run per instance, so small
differences are noise.

The distance columns average over different instances for each solver. Where both
used the same number of vehicles on one thread, Detour's routes were shorter on 79
instances and longer on 4. Full results are in [`crates/bench/results`](crates/bench/results).

```bash
crates/bench/data/fetch.sh
cargo run --release -p detour-bench -- crates/bench/data/solomon 10 3 report.tsv
python3 crates/bench/summary.py report.tsv
```

Best known results are from [SINTEF](https://www.sintef.no/projectweb/top/vrptw/),
read on 29 December 2026.

## Public demo

With `DEMO_MODE=true` one visitor cannot use it up for the rest:

| What | Limit |
|---|---|
| New days | 30 an hour for each address |
| Typed messages | 6 a minute and 20 a day for each address, 90 a day in all |
| Open screens | 20 for each address, 400 in all |
| Changes on one screen | 10 at once, then 3 a second |
| Repairs worked out at the same time | One for each core. Others wait their turn |

The API answers its own web page and refuses other sites. The daily count of messages
is kept in the database, so a restart does not reset it.

100 visitors at once, each with a day on two screens, against the production setup on
a laptop with the server held to one core and 256 MB. The time is until both screens
show the change:

| | Typical | 95 in 100 under | Slowest |
|---|---|---|---|
| Report a breakdown and see the repairs | 49 ms | 167 ms | 243 ms |
| Apply | 22 ms | 142 ms | 257 ms |

None failed, and the server used 46 MB halfway through.

```bash
cargo run --release -p detour-server --example load -- ws://localhost:8200 100
```

CI builds the images and `deploy.sh` starts them on the server, for a commit that
passed. [`docker-compose.prod.yml`](docker-compose.prod.yml) publishes no port: the
proxy that serves the other sites on that machine reaches it over a shared network.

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

The server tests need that database. With the whole stack running, this also drives
two real screens against it, and checks every page in Chrome for accessibility, in
light and dark, from 320 pixels wide:

```bash
DETOUR_API=http://localhost:8200 DETOUR_WEB=http://localhost:3200 npm test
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
| `crates/bench` | The search on published benchmarks |
| `deploy` | What the public server needs |
| `web` | The web app |
