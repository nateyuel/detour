// Sums up the results in crates/*/results for the Evidence page:
//   npm run evidence
// The page shows nothing that is not worked out here.

import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const crates = new URL("../../crates/", import.meta.url);

/** The rows of a results file, by column name, and any lines starting with #. */
function table(path, columns) {
  const lines = readFileSync(new URL(path, crates), "utf8").trim().split("\n");
  const notes = lines.filter((line) => line.startsWith("#"));
  const rows = lines.filter((line) => !line.startsWith("#")).map((line) => line.split("\t"));
  const names = columns ?? rows.shift();
  return {
    notes,
    rows: rows.map((row) => Object.fromEntries(row.map((cell, i) => [names[i], cell]))),
  };
}

const sum = (list) => list.reduce((a, b) => a + b, 0);
const mean = (list) => sum(list) / list.length;
function middle(list) {
  const sorted = [...list].sort((a, b) => a - b);
  const half = sorted.length / 2;
  return sorted.length % 2 ? sorted[Math.floor(half)] : (sorted[half - 1] + sorted[half]) / 2;
}
const round = (n, places = 0) => Number(n.toFixed(places));

function disturbance() {
  const { rows } = table("engine/results/disturbance.tsv");
  const by = (plan) => {
    const mine = rows.filter((row) => row.plan === plan);
    const all = (column) => mine.map((row) => Number(row[column]));
    return {
      days: mine.length,
      calls: middle(all("calls")),
      mostCalls: Math.max(...all("calls")),
      extraMinutes: round(mean(all("extra_driving_seconds")) / 60),
      late: sum(all("late")),
      missed: sum(all("missed")),
    };
  };
  return {
    fewestCalls: by("fewest-calls"),
    leastDriving: by("least-driving"),
    fromScratch: by("from-scratch"),
  };
}

function timing() {
  const { rows } = table("engine/results/timing.tsv");
  return [...new Set(rows.map((row) => row.jobs))].map((jobs) => {
    const mine = rows.filter((row) => row.jobs === jobs);
    const took = mine.map((row) => Number(row.milliseconds));
    return {
      jobs: Number(jobs),
      engineers: Number(mine[0].engineers),
      runs: mine.length,
      middle: middle(took),
      slowest: Math.max(...took),
    };
  });
}

function solver(path) {
  const { rows } = table(path);
  const by = (name) => {
    const mine = rows.filter((row) => row.solver === name);
    // Distance only compares fairly when the number of vehicles is the same.
    const level = mine.filter((row) => row.vehicles === row.best_vehicles);
    return {
      vehicles: sum(mine.map((row) => Number(row.vehicles))),
      bestCount: level.length,
      gap: round(mean(level.map((row) => 100 * (row.distance / row.best_distance - 1))), 1),
    };
  };
  const detour = rows.filter((row) => row.solver === "detour");
  return {
    instances: detour.length,
    seconds: Number(detour[0].seconds),
    bestKnown: sum(detour.map((row) => Number(row.best_vehicles))),
    detour: by("detour"),
    yardstick: by("vrp-core"),
  };
}

function reading(name, provider) {
  const { notes, rows } = table(`server/results/${name}.tsv`, [
    "text",
    "outcome",
    "event",
    "engineer",
    "minutes",
    "until",
  ]);
  const [model, date, took] = notes[0].slice(2).split("\t");
  return {
    provider,
    model: model.split("/").at(-1),
    date,
    milliseconds: Number(took.split(" ")[0]),
    outcomes: rows.map(({ text, outcome }) => ({ text, outcome })),
  };
}

/** How many messages of each sort were labelled. */
function labels() {
  const { rows } = table("server/data/messages.tsv", [
    "text",
    "event",
    "engineer",
    "minutes",
    "until",
  ]);
  // Those after this line were written once the first ones had been learned from.
  const text = readFileSync(new URL("server/data/messages.tsv", crates), "utf8");
  const fresh = text
    .slice(text.indexOf("\n# new"))
    .trim()
    .split("\n")
    .filter((line) => !line.startsWith("#")).length;
  const refuse = rows.filter((row) => row.event === "refuse").length;
  const incomplete = rows.filter((row) => Object.values(row).includes("?")).length;
  return { complete: rows.length - refuse - incomplete, incomplete, refuse, fresh };
}

export const evidence = () => ({
  disturbance: disturbance(),
  timing: timing(),
  solver: [
    { name: "Solomon", customers: 100, ...solver("bench/results/solomon-100.tsv") },
    { name: "Homberger", customers: 200, ...solver("bench/results/homberger-200.tsv") },
  ],
  labels: labels(),
  reading: [reading("groq", "Groq"), reading("gemini", "Gemini")],
});

export const target = new URL("../src/evidence/evidence.json", import.meta.url);

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  writeFileSync(target, `${JSON.stringify(evidence(), null, 2)}\n`);
}
