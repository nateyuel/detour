import { apiUrl } from "./api";

/** What a typed message says, as far as it says it. Mirrors crates/server/src/intake.rs. */
export type Form = {
  event: "van_off" | "running_late" | "urgent_call";
  engineer: number | null;
  minutes: number | null;
  /** Seconds since midnight. Null is the rest of the day, unless it is missing. */
  until: number | null;
  missing: ("engineer" | "minutes" | "until")[];
};

const SILENT = "Typed messages cannot be read right now. The buttons do the same.";
/** Longer than the server gives two models to answer. */
const PATIENCE = 20_000;

/** Have a message read. It changes nothing on the day. Gives a sentence if it cannot be used. */
export async function readMessage(text: string, stop: AbortSignal): Promise<Form | string> {
  const day = new URLSearchParams(window.location.search).get("day");
  try {
    const response = await fetch(`${apiUrl()}/days/${day}/read`, {
      method: "POST",
      body: text,
      signal: AbortSignal.any([stop, AbortSignal.timeout(PATIENCE)]),
    });
    const body = await response.json();
    return response.ok ? body : (body.reason ?? SILENT);
  } catch {
    return SILENT;
  }
}
