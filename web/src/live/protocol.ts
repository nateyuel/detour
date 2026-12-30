// What travels between a screen and its room. It mirrors crates/server/src/state.rs.
// Times are seconds since midnight.

export type Position = { lat: number; lon: number };

export type Stop = {
  engineer: number;
  depart: number;
  start: number;
  end: number;
  drive: number;
};

export type Visit = {
  name: string;
  kind: string;
  street: string;
  number: number;
  position: Position;
  from: number;
  to: number;
  duration: number;
  heat_pump: boolean;
  /** Where it is on the road network. The depot is 0. */
  site: number;
};

export type Away = { cause: "van_off" | "running_late"; since: number; until: number | null };

export type Reason =
  | { why: "new" | "comes_earlier" | "running_late" | "round_changed" }
  | { why: "van_off" | "no_room"; engineer: number }
  | { why: "takes"; engineer: number; extra_driving: number }
  | { why: "better_placed"; than: number }
  | { why: "goes_first"; job: number }
  | { why: "needs_heat_pumps"; engineers: number[] }
  | { why: "misses_window"; by: number };

/** Jobs are keyed by their number. */
type ByJob<T> = Record<string, T>;

export type Option = {
  routes: number[][];
  stops: ByJob<Stop>;
  missed: number[];
  told: number[];
  driving: number;
  extra_driving: number;
  late: number;
  reasons: ByJob<Reason[]>;
};

/** Where a van stopped between two sites: `driven` seconds into the drive. */
export type Halt = { from: number; to: number; driven: number; drive: number; at: number };

export type Answer = "works" | "another_time";

export type Day = {
  type: "state";
  version: number;
  now: number;
  depot: Position;
  team: { name: string; heat_pumps: boolean; away: Away[] }[];
  jobs: ByJob<Visit>;
  routes: number[][];
  stops: ByJob<Stop>;
  told: ByJob<Stop | null>;
  replies: ByJob<Answer>;
  /** Drives a repair cut short, by engineer. */
  halted: Record<string, Halt>;
  can_undo: boolean;
  proposal: { id: number; causes: string[]; pins: number[]; options: Option[] } | null;
};

export type Refused = { type: "refused"; reason: string };

/** There is no such day: it was never made, or its time is up. */
export type Gone = { type: "gone" };

/** Nothing has happened, and the connection still works. */
export type Here = { type: "here" };

export type Command =
  | { type: "van_off"; engineer: number; until: number | null }
  | { type: "running_late"; engineer: number; minutes: number }
  | { type: "urgent_call" }
  | { type: "pin" | "unpin"; job: number }
  | { type: "apply"; proposal: number; option: number }
  | { type: "discard"; proposal: number }
  | { type: "undo" }
  | { type: "advance"; minutes: number }
  | { type: "reply"; job: number; answer: Answer };
