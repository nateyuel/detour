import type { Command, Day, Gone, Refused } from "./protocol";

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

  function dial() {
    handlers.onStatus("connecting");
    const next = open(url);
    socket = next;
    next.onopen = () => {
      live = true;
      wait = FIRST_WAIT;
      handlers.onStatus("live");
    };
    next.onmessage = ({ data }) => {
      const message = JSON.parse(String(data)) as Day | Refused | Gone;
      if (message.type === "state") handlers.onDay(message);
      else if (message.type === "refused") handlers.onRefused(message.reason);
      else {
        // Asking again would get the same answer.
        closed = true;
        live = false;
        handlers.onStatus("gone");
        next.close();
      }
    };
    next.onclose = () => {
      live = false;
      if (closed) return;
      handlers.onStatus("lost");
      timer = setTimeout(dial, wait);
      wait = Math.min(wait * 2, LONGEST_WAIT);
    };
  }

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
      live = false;
      clearTimeout(timer);
      socket?.close();
    },
  };
}

/** Make a day of one's own on the server at `api`, and return its id. */
export async function createDay(api: string): Promise<string> {
  const response = await fetch(`${api}/days`, { method: "POST" });
  if (!response.ok) throw new Error(`The day could not be made (${response.status}).`);
  const { id } = (await response.json()) as { id: string };
  return id;
}

/** Where to watch a day. */
export const liveUrl = (api: string, id: string) =>
  `${api.replace(/^http/, "ws")}/days/${id}/live`;
