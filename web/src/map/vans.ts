// Where the vans are, and which drives to draw.

import type { Day, Stop } from "@/live/protocol";

import type { Shape, Shapes } from "./roads";

export const DEPOT = 0;

export type Leg = {
  /** The job the drive leads to. */
  job: string;
  stop: Stop;
  /** "from-to" in sites. */
  name: string;
};

/** The drives of one engineer's round, in order. */
export function legs(
  day: Day,
  routes: number[][],
  stops: Day["stops"],
  engineer: number,
): Leg[] {
  let from = DEPOT;
  return routes[engineer].map(String).flatMap((job) => {
    const stop = stops[job];
    if (!stop) return [];
    const to = day.jobs[job].site;
    const leg = { job, stop, name: `${from}-${to}` };
    from = to;
    return [leg];
  });
}

/** The first part of a line, up to a fraction of its length. */
function upTo(shape: Shape, fraction: number): Shape {
  // A degree of longitude is shorter than one of latitude this far north.
  const length = (a: number[], b: number[]) => Math.hypot((b[0] - a[0]) * 0.624, b[1] - a[1]);
  const parts = shape.slice(1).map((b, i) => length(shape[i], b));
  let left = parts.reduce((sum, d) => sum + d, 0) * Math.min(1, Math.max(0, fraction));
  for (let i = 0; i < parts.length; i++) {
    if (left <= parts[i] && parts[i] > 0) {
      const t = left / parts[i];
      const [a, b] = [shape[i], shape[i + 1]];
      return [...shape.slice(0, i + 1), [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]];
    }
    left -= parts[i];
  }
  return shape;
}

/** The point a fraction of the way along a line. */
export const along = (shape: Shape, fraction: number): [number, number] =>
  upTo(shape, fraction).at(-1)!;

const point = (p: { lon: number; lat: number }): [number, number] => [p.lon, p.lat];

/** Every drive needed to place the vans. */
export const driven = (day: Day): string[] => [
  ...day.team.flatMap((_, e) => legs(day, day.routes, day.stops, e).map((leg) => leg.name)),
  ...Object.values(day.halted).map((halt) => `${halt.from}-${halt.to}`),
];

/** Where an engineer's van is at `time`, following the plan that is live. */
export function van(day: Day, shapes: Shapes, engineer: number, time: number): [number, number] {
  // A broken van stays where it stopped.
  const broke = day.team[engineer].away.find(
    (a) => a.cause === "van_off" && (a.until === null || a.until > time) && a.since <= time,
  );
  const at = broke ? broke.since : time;

  // The part of a drive that was done before a repair cut it short.
  const halt = day.halted[engineer];
  const cut = halt && shapes[`${halt.from}-${halt.to}`];
  let before = cut ? upTo(cut, halt.drive ? halt.driven / halt.drive : 1) : null;

  let place = point(day.depot);
  for (const leg of legs(day, day.routes, day.stops, engineer)) {
    const { depart, drive } = leg.stop;
    if (at < depart) break;
    let shape: Shape | undefined = shapes[leg.name];
    if (shape && before && depart >= halt.at) {
      // On to the same place, or back the way it came and then somewhere else.
      shape =
        leg.name === `${halt.from}-${halt.to}`
          ? [before.at(-1)!, ...shape.slice(before.length - 1)]
          : [...before.toReversed(), ...shape];
      before = null;
    }
    if (at < depart + drive) return shape ? along(shape, (at - depart) / drive) : place;
    place = point(day.jobs[leg.job].position);
  }
  return before ? before.at(-1)! : place;
}
