// @vitest-environment node
//
// Two real screens on a running server:
//   DETOUR_API=http://localhost:8200 npm test

import { expect, it } from "vitest";

import { connect, createDay, liveUrl } from "./connection";
import type { Command, Day } from "./protocol";

const API = process.env.DETOUR_API;

async function until(condition: () => boolean, what: string) {
  for (let i = 0; i < 400; i++) {
    if (condition()) return;
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  throw new Error(`timed out waiting for ${what}`);
}

function screen(url: string) {
  const seen: { day?: Day; refused: string[] } = { refused: [] };
  const connection = connect(url, {
    onDay: (day) => (seen.day = day),
    onRefused: (reason) => seen.refused.push(reason),
    onStatus: () => {},
  });
  return { seen, connection };
}

it.skipIf(!API)("two screens see the same day through a repair and a reconnect", { timeout: 60_000 }, async () => {
  const url = liveUrl(API!, await createDay(API!));
  const desk = screen(url);
  let phone = screen(url);
  await until(() => !!desk.seen.day && !!phone.seen.day, "both screens");
  expect(phone.seen.day).toEqual(desk.seen.day);

  async function both(command: Command) {
    const version = desk.seen.day!.version;
    expect(desk.connection.send(command)).toBe(true);
    await until(() => desk.seen.day!.version > version, `the desk after ${command.type}`);
    await until(() => phone.seen.day!.version > version, `the phone after ${command.type}`);
    expect(phone.seen.day).toEqual(desk.seen.day);
  }

  const day = desk.seen.day!;
  const busy = day.routes.findIndex((r) => r.some((job) => day.stops[job].depart > day.now));
  await both({ type: "van_off", engineer: busy, until: null });
  const proposal = desk.seen.day!.proposal!;
  expect(proposal.options.length).toBeGreaterThan(0);

  phone.connection.close();
  phone = screen(url);
  await until(() => !!phone.seen.day, "the phone to come back");
  expect(phone.seen.day).toEqual(desk.seen.day);

  await both({ type: "apply", proposal: proposal.id, option: 0 });
  expect(Object.keys(desk.seen.day!.told).length).toBeGreaterThan(0);
  await both({ type: "undo" });
  expect(desk.seen.day!.stops).toEqual(day.stops);

  desk.connection.send({ type: "undo" });
  await until(() => desk.seen.refused.length === 1, "a refusal");

  desk.connection.close();
  phone.connection.close();
});
