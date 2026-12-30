import { describe, expect, it } from "vitest";

import onPlan from "@/desk/fixtures/on-plan.json";
import type { Day } from "@/live/protocol";

import type { Shapes } from "./roads";
import { along, legs, van } from "./vans";

const day = onPlan as unknown as Day;
const [first, second] = legs(day, day.routes, day.stops, 0);

// Straight lines stand in for roads, so the expected points can be worked out.
const at = (job: string): [number, number] => [
  day.jobs[job].position.lon,
  day.jobs[job].position.lat,
];
const depot: [number, number] = [day.depot.lon, day.depot.lat];
const shapes: Shapes = {
  [first.name]: [depot, at(first.job)],
  [second.name]: [at(first.job), at(second.job)],
};

describe("where a van is", () => {
  it("names each drive by the sites it joins", () => {
    expect(first.name).toBe(`0-${day.jobs[first.job].site}`);
    expect(second.name).toBe(`${day.jobs[first.job].site}-${day.jobs[second.job].site}`);
  });

  it("waits at the depot, drives along the road, then stays at the visit", () => {
    const { depart, drive } = first.stop;

    expect(van(day, shapes, 0, depart - 1)).toEqual(depot);
    const [lon, lat] = van(day, shapes, 0, depart + drive / 2);
    expect(lon).toBeCloseTo((depot[0] + at(first.job)[0]) / 2, 6);
    expect(lat).toBeCloseTo((depot[1] + at(first.job)[1]) / 2, 6);
    expect(van(day, shapes, 0, depart + drive + 60)).toEqual(at(first.job));
  });

  it("leaves a broken van where it stopped", () => {
    const since = first.stop.depart + first.stop.drive + 60;
    const team = day.team.map((m, i) =>
      i === 0 ? { ...m, away: [{ cause: "van_off" as const, since, until: null }] } : m,
    );

    expect(van({ ...day, team }, shapes, 0, since + 4 * 3600)).toEqual(at(first.job));
  });

  it("goes on from where a repair cut its drive short", () => {
    const { depart, drive } = first.stop;
    const site = day.jobs[first.job].site;
    const later = { ...first.stop, depart: depart + 3600, start: first.stop.start + 3600 };
    const halted = { 0: { from: 0, to: site, driven: drive / 2, drive, at: depart + drive / 2 } };
    const cut = { ...day, halted, stops: { ...day.stops, [first.job]: later } };
    const half = along(shapes[first.name], 0.5);

    // Waiting where it stopped, not back at the depot.
    expect(van(cut, shapes, 0, later.depart - 1)).toEqual(half);
    expect(van(cut, shapes, 0, later.depart)).toEqual(half);
    const [lon] = van(cut, shapes, 0, later.depart + drive / 2);
    expect(lon).toBeCloseTo((half[0] + at(first.job)[0]) / 2, 6);
  });

  it("measures a fraction along every part of a line", () => {
    const line: [number, number][] = [[0, 0], [0, 1], [0, 3]];

    expect(along(line, 0)).toEqual([0, 0]);
    expect(along(line, 0.5)).toEqual([0, 1.5]);
    expect(along(line, 2)).toEqual([0, 3]);
  });
});
