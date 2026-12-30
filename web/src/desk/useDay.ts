"use client";

import { useCallback, useEffect, useRef, useState } from "react";

import { apiUrl } from "@/live/api";
import { connect, createDay, liveUrl, TooMany, type Status } from "@/live/connection";
import type { Command, Day } from "@/live/protocol";

const ID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

// One request per page, even when React runs an effect twice.
let making: Promise<string> | null = null;

/** The day named in the address, or a new one which is then put there. */
async function dayId(api: string): Promise<string> {
  const asked = new URLSearchParams(window.location.search).get("day");
  if (asked && ID.test(asked)) return asked;
  making ??= createDay(api).finally(() => (making = null));
  const id = await making;
  const url = new URL(window.location.href);
  url.searchParams.set("day", id);
  window.history.replaceState(null, "", url);
  return id;
}

/** A live day: what it looks like now, and a way to ask for changes. */
export function useDay() {
  const [day, setDay] = useState<Day | null>(null);
  const [status, setStatus] = useState<Status>("connecting");
  const [refusal, setRefusal] = useState<string | null>(null);
  /** A change has been asked for and not yet answered. */
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<string | null>(null);
  const connection = useRef<ReturnType<typeof connect> | null>(null);

  useEffect(() => {
    let left = false;
    const api = apiUrl();
    dayId(api).then(
      (id) => {
        if (left) return;
        connection.current = connect(liveUrl(api, id), {
          onDay: (next) => {
            setDay(next);
            setBusy(false);
          },
          onRefused: (reason) => {
            setRefusal(reason);
            setBusy(false);
          },
          onStatus: (next) => {
            setStatus(next);
            if (next !== "live") setBusy(false);
          },
        });
      },
      (error) =>
        setFailed(
          error instanceof TooMany
            ? "This demo has started many days from your network. Try again in an hour."
            : "The server is not answering.",
        ),
    );
    return () => {
      left = true;
      connection.current?.close();
      connection.current = null;
    };
  }, []);

  const send = useCallback((command: Command) => {
    setRefusal(null);
    const sent = connection.current?.send(command) ?? false;
    // The clock ticking should not make the buttons flicker.
    if (sent && command.type !== "advance") setBusy(true);
    return sent;
  }, []);

  return { day, status, refusal, busy, failed, send };
}
