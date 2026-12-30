import type { Command, Day, Gone, Here, Refused } from "./protocol";

export type Status = "connecting" | "live" | "lost" | "gone";

type Handlers = {
  onDay: (day: Day) => void;
  onRefused: (reason: string) => void;
  onStatus: (status: Status) => void;
};

/** The parts of a WebSocket that are used, so tests can stand in for one. */
export type Socket = {
  onopen: (() => void) | null;
  onmessage: ((event: { data: unknown }) => void) | null;
  onclose: (() => void) | null;
  send: (data: string) => void;
  close: () => void;
};

const FIRST_WAIT = 500;
const LONGEST_WAIT = 8000;
/** The server speaks every 10 s. After this much silence the connection is dead, even
 * if the browser has not noticed, as when a phone walks out of range. */
const SILENCE = 25_000;
/** Longer than a slow connection needs. */
const PATIENCE = 20_000;

/**
 * Watch one day, and come back by itself when the connection drops. Every message
 * carries the whole day, so nothing needs replaying after a gap.
 */
export function connect(
  url: string,
  handlers: Handlers,
  open: (url: string) => Socket = (to) => new WebSocket(to) as unknown as Socket,
) {
  let socket: Socket | null = null;
  let live = false;
  let closed = false;
  let wait = FIRST_WAIT;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let silence: ReturnType<typeof setTimeout> | undefined;

  /** Let go of the socket without waiting for it: a dead one may never say goodbye. */
  function hangUp() {
    live = false;
    clearTimeout(silence);
    const old = socket;
    socket = null;
    if (!old) return;
    old.onopen = old.onmessage = old.onclose = null;
    old.close();
  }

  function lost() {
    hangUp();
    if (closed) return;
    handlers.onStatus("lost");
    clearTimeout(timer);
    timer = setTimeout(dial, wait);
    wait = Math.min(wait * 2, LONGEST_WAIT);
  }

  function heard() {
    clearTimeout(silence);
    silence = setTimeout(lost, SILENCE);
  }

  function dial() {
    handlers.onStatus("connecting");
    const next = open(url);
    socket = next;
    heard();
    next.onopen = () => {
      live = true;
      wait = FIRST_WAIT;
      heard();
      handlers.onStatus("live");
    };
    next.onmessage = ({ data }) => {
      heard();
      const message = JSON.parse(String(data)) as Day | Refused | Gone | Here;
      if (message.type === "state") handlers.onDay(message);
      else if (message.type === "refused") handlers.onRefused(message.reason);
      else if (message.type === "gone") {
        // Asking again would get the same answer.
        closed = true;
        hangUp();
        handlers.onStatus("gone");
      }
    };
    next.onclose = lost;
  }

  /** The network is back, so there is no reason to sit out the wait. */
  function online() {
    if (closed || socket) return;
    clearTimeout(timer);
    wait = FIRST_WAIT;
    dial();
  }

  globalThis.addEventListener?.("offline", lost);
  globalThis.addEventListener?.("online", online);
  dial();

  return {
    /** False if there is no connection: a change is never queued to happen later. */
    send(command: Command): boolean {
      if (!live) return false;
      socket?.send(JSON.stringify(command));
      return true;
    },
    close() {
      closed = true;
      clearTimeout(timer);
      hangUp();
      globalThis.removeEventListener?.("offline", lost);
      globalThis.removeEventListener?.("online", online);
    },
  };
}

/** The demo has made many days for this address already. */
export class TooMany extends Error {}

/** Make a day of one's own on the server at `api`, and return its id. */
export async function createDay(api: string): Promise<string> {
  const response = await fetch(`${api}/days`, {
    method: "POST",
    signal: AbortSignal.timeout(PATIENCE),
  });
  if (response.status === 429) throw new TooMany();
  if (!response.ok) throw new Error(`The day could not be made (${response.status}).`);
  const { id } = (await response.json()) as { id: string };
  return id;
}

/** Where to watch a day. */
export const liveUrl = (api: string, id: string) =>
  `${api.replace(/^http/, "ws")}/days/${id}/live`;
