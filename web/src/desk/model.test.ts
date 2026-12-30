import { describe, expect, it } from "vitest";

import type { Day } from "@/live/protocol";

import applied from "./fixtures/applied.json";
import onPlan from "./fixtures/on-plan.json";
import proposal from "./fixtures/proposal.json";
import { calls, facts, headline, lane, look, offRoad, shown, step } from "./model";
import { clock, driving, list, why } from "./words";

// Messages captured from a running server.
const quiet = onPlan as unknown as Day;
const waiting = proposal as unknown as Day;
const done = applied as unknown as Day;

describe("what the desk shows", () => {
  it("counts the morning as it stands", () => {
    expect(facts(quiet)).toEqual({ done: 12, toGo: 34, late: 0 });
    expect(headline(quiet)).toBe("Harbour Heating. The day is on plan.");
  });

  it("says a repair is only a proposal", () => {
    expect(headline(waiting)).toMatch(/van broke down\. This repair is a proposal/);
    expect(offRoad(waiting, 0)).toEqual({ until: null });
  });

  it("marks exactly the visits a repair moves", () => {
    const plan = shown(waiting, 0);
    const changed = Object.entries(plan.stops)
      .filter(([id, stop]) => look(waiting, plan, id, stop) === "changed")
      .map(([id]) => id);

    expect(changed.sort()).toEqual(plan.option!.told.map(String).sort());
    expect(calls(waiting, plan.option!)).toBe(changed.length);
  });

  it("keeps them marked once applied", () => {
    const plan = shown(done, 0);
    const moved = Object.keys(done.told);

    expect(moved.length).toBeGreaterThan(0);
    for (const id of moved) expect(look(done, plan, id, plan.stops[id])).toBe("changed");
    expect(headline(done)).toBe(`Repair applied. ${moved.length} customers told.`);
  });

  it("shows only the waiting repair in yellow, not an earlier one", () => {
    const earlier = Object.keys(waiting.stops).find(
      (id) =>
        waiting.stops[id].start > waiting.now && !shown(waiting, 0).told.has(id),
    )!;
    const day = { ...waiting, told: { [earlier]: null } };
    const plan = shown(day, 0);

    expect(look(day, plan, earlier, plan.stops[earlier])).toBe("planned");
  });

  it("does not count a visit given up earlier as another call", () => {
    const stops = { ...waiting.stops };
    delete stops[32];
    const day = { ...waiting, stops, told: { 32: null } };
    const option = { ...waiting.proposal!.options[0], told: [], missed: [32, 33] };

    expect(calls(day, option)).toBe(1);
  });

  it("gives a reason in words for every change in every option", () => {
    for (const option of waiting.proposal!.options) {
      for (const id of option.told.map(String)) {
        const text = why(waiting, option.stops[id], option.reasons[id], id);
        expect(text).toMatch(/\.$/);
        expect(text).not.toMatch(/undefined|NaN/);
      }
    }
  });

  it("moves through the board with arrow keys", () => {
    const plan = shown(quiet, 0);
    const [first, second] = lane(plan, 0);

    expect(step(plan, first, "ArrowRight")).toBe(second);
    expect(step(plan, second, "ArrowLeft")).toBe(first);
    expect(step(plan, first, "ArrowLeft")).toBeNull();
    expect(step(plan, first, "ArrowUp")).toBeNull();
    expect(plan.stops[step(plan, first, "ArrowDown")!].engineer).toBe(1);
  });

  it("writes times and amounts", () => {
    expect([clock(39840), clock(8 * 3600)]).toEqual(["11:04", "8:00"]);
    expect([driving(0), driving(120), driving(-60)]).toEqual([
      "Same driving",
      "2 min more driving",
      "1 min less driving",
    ]);
    expect(list(["Priya", "Grace", "Sam"])).toBe("Priya, Grace and Sam");
  });
});
