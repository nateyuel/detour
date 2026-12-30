// Every sentence the desk says about a plan. They are filled from what the engine
// computed; nothing here is written by a model or guessed.

import type { Day, Reason, Stop, Visit } from "@/live/protocol";

/** 39840 is "11:04". */
export function clock(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}`;
}

export const minutes = (seconds: number) => Math.round(seconds / 60);

export const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

export const list = (names: string[]) =>
  names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`;

export function driving(extra: number): string {
  const n = minutes(extra);
  if (n === 0) return "Same driving";
  return n > 0 ? `${n} min more driving` : `${-n} min less driving`;
}

export const address = (visit: Visit) => `${visit.number} ${visit.street}`;

export const promise = (visit: Visit) =>
  `${visit.kind} at ${address(visit)}. Promised ${clock(visit.from)} to ${clock(visit.to)}.`;

/** Why a visit has its new time and engineer. */
export function why(day: Day, stop: Stop, reasons: Reason[], job: string): string {
  const name = (engineer: number) => day.team[engineer].name;
  const me = name(stop.engineer);
  // Someone who was already told their visit was off is not a new job.
  const putBack = job in day.told && !(job in day.stops);

  const sentence = (reason: Reason): string => {
    switch (reason.why) {
      case "new":
        return putBack ? "This visit was off today's plan and now fits." : "New job.";
      case "takes": {
        const extra = minutes(reason.extra_driving);
        const cost = extra ? `${extra} min of extra driving` : "no extra driving";
        return `${name(reason.engineer)} can fit it in with ${cost}.`;
      }
      case "van_off":
        return reason.engineer === stop.engineer
          ? `${me} cannot get there as planned.`
          : `${name(reason.engineer)} is off the road.`;
      case "no_room":
        return `${name(reason.engineer)} no longer has room.`;
      case "better_placed":
        return `${me} is better placed than ${name(reason.than)}.`;
      case "comes_earlier":
        return `${me} can come earlier.`;
      case "goes_first":
        return `${me} now stops at ${day.jobs[reason.job].street} first.`;
      case "running_late":
        return `${me} is running late.`;
      case "round_changed":
        return `${me}'s round changed before this visit.`;
      case "needs_heat_pumps":
        return reason.engineers.length
          ? `Only ${list(reason.engineers.map(name))} can work on heat pumps.`
          : "Nobody left today can work on heat pumps.";
      case "misses_window":
        return `This misses the promised window by ${minutes(reason.by)} min.`;
    }
  };
  return reasons.map(sentence).join(" ");
}

/** The message a customer would get. It is shown, never sent. */
export function message(day: Day, stop: Stop, was: Stop | null | undefined): string {
  const instead = was && was.start !== stop.start ? `, instead of ${clock(was.start)}` : "";
  return (
    `Harbour Heating: ${day.team[stop.engineer].name} will be with you at about ` +
    `${clock(stop.start)}${instead}. Reply 1 if that works or 2 to choose another time.`
  );
}
