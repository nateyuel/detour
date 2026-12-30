// What the desk draws, worked out from the day and the option being looked at.

import type { Day, Option, Stop } from "@/live/protocol";

import { plural } from "./words";

/** The hours the timeline covers. */
export const FIRST = 8 * 3600;
export const LAST = 18 * 3600;

/** Where a time sits across the timeline, in percent. */
export const across = (time: number) =>
  ((Math.min(LAST, Math.max(FIRST, time)) - FIRST) / (LAST - FIRST)) * 100;

/** The plan on screen: the chosen repair while one is waiting, else what is live. */
export type Shown = {
  option: Option | null;
  stops: Day["stops"];
  routes: Day["routes"];
  /** Customers who would hear about this repair. */
  told: Set<string>;
  missed: string[];
};

export function shown(day: Day, choice: number): Shown {
  const option = day.proposal?.options[choice] ?? day.proposal?.options[0] ?? null;
  if (option) {
    return {
      option,
      stops: option.stops,
      routes: option.routes,
      told: new Set(option.told.map(String)),
      missed: option.missed.map(String),
    };
  }
  const missed = Object.keys(day.jobs).filter((id) => !(id in day.stops));
  return { option, stops: day.stops, routes: day.routes, told: new Set(), missed };
}

/** Visits this option gives up. Those given up by an earlier repair do not count. */
export const givenUp = (day: Day, option: Option): number[] =>
  option.missed.filter((id) => id in day.stops || !(id in day.told));

/** How many customers applying this option would tell. */
export const calls = (day: Day, option: Option): number =>
  option.told.length + givenUp(day, option).length;

export type Look = "done" | "late" | "changed" | "planned";

export function look(day: Day, plan: Shown, id: string, stop: Stop): Look {
  if (stop.end <= day.now) return "done";
  if (stop.start > day.jobs[id].to) return "late";
  // While a repair is waiting, yellow is what it would change and nothing older.
  const changed = plan.option ? plan.told.has(id) : id in day.told;
  return changed ? "changed" : "planned";
}

/** Jobs of one engineer in the order they are driven. */
export const lane = (plan: Shown, engineer: number): string[] =>
  plan.routes[engineer].map(String).filter((id) => id in plan.stops);

/** The job an arrow key leads to from `from`, or null at an edge. */
export function step(plan: Shown, from: string, key: string): string | null {
  const stop = plan.stops[from];
  if (key === "ArrowLeft" || key === "ArrowRight") {
    const jobs = lane(plan, stop.engineer);
    return jobs[jobs.indexOf(from) + (key === "ArrowLeft" ? -1 : 1)] ?? null;
  }
  if (key !== "ArrowUp" && key !== "ArrowDown") return null;
  const way = key === "ArrowUp" ? -1 : 1;
  for (let e = stop.engineer + way; e >= 0 && e < plan.routes.length; e += way) {
    const nearest = lane(plan, e).sort(
      (a, b) =>
        Math.abs(plan.stops[a].start - stop.start) - Math.abs(plan.stops[b].start - stop.start),
    )[0];
    if (nearest) return nearest;
  }
  return null;
}

/** When the engineer is off the road now, and until when. */
export function offRoad(day: Day, engineer: number): { until: number | null } | null {
  const away = day.team[engineer].away.filter(
    (a) => a.cause === "van_off" && (a.until === null || a.until > day.now),
  );
  if (!away.length) return null;
  const until = away.some((a) => a.until === null)
    ? null
    : Math.max(...away.map((a) => a.until ?? 0));
  return { until };
}

/** What customers have answered, changed times first to last. */
export const answers = (day: Day): [string, string][] =>
  Object.entries(day.replies).map(([id, answer]) => [
    id,
    answer === "works" ? "confirmed" : "asks for another time",
  ]);

export function headline(day: Day): string {
  if (day.proposal) {
    return `${day.proposal.causes.join(", ")}. This repair is a proposal, nobody has been told.`;
  }
  const told = Object.keys(day.told).length;
  return told
    ? `Repair applied. ${plural(told, "customer")} told.`
    : "Harbour Heating. The day is on plan.";
}

export function facts(day: Day) {
  const stops = Object.entries(day.stops);
  const done = stops.filter(([, s]) => s.end <= day.now).length;
  return {
    done,
    toGo: stops.length - done,
    late: stops.filter(([id, s]) => s.start > day.jobs[id].to).length,
  };
}
