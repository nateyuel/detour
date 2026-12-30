import type { Day } from "@/live/protocol";

/** Visits whose customer has something to look at: changed ones first. */
export function customers(day: Day): string[] {
  const start = (id: string) => day.stops[id]?.start ?? 0;
  const upcoming = Object.keys(day.stops)
    .filter((id) => day.stops[id].start > day.now)
    .sort((a, b) => start(a) - start(b));
  const changed = Object.keys(day.told)
    .filter((id) => !(id in day.stops) || start(id) > day.now)
    .sort((a, b) => start(a) - start(b));
  return [...changed, ...upcoming.filter((id) => !(id in day.told))];
}
