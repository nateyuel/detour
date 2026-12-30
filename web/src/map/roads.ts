"use client";

import { useEffect, useState } from "react";

import { apiUrl } from "@/live/api";

/** A line along the road, as longitude and latitude pairs. */
export type Shape = [number, number][];
/** Shapes by the drive they are for, such as "0-5". */
export type Shapes = Record<string, Shape>;

const MOST_AT_ONCE = 100;
const TRY_AGAIN = 5000;
// The roads do not change, so each drive is asked for once.
const known: Shapes = {};

/** The road shapes for these drives, filled in as they arrive. */
export function useShapes(legs: string[]): Shapes {
  const [shapes, setShapes] = useState<Shapes>({ ...known });
  const [tries, setTries] = useState(0);
  const wanted = [...new Set(legs)].sort().join();

  useEffect(() => {
    const missing = wanted.split(",").filter((leg) => leg && !(leg in known));
    if (!missing.length) return;
    let left = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const batches = [];
    for (let i = 0; i < missing.length; i += MOST_AT_ONCE) {
      batches.push(missing.slice(i, i + MOST_AT_ONCE));
    }
    Promise.all(
      batches.map(async (batch) => {
        const response = await fetch(`${apiUrl()}/legs?pairs=${batch.join()}`);
        if (!response.ok) throw new Error(`no roads (${response.status})`);
        Object.assign(known, await response.json());
      }),
    ).then(
      () => {
        if (!left) setShapes({ ...known });
      },
      // The board works without the lines in the meantime.
      () => {
        if (!left) timer = setTimeout(() => setTries((n) => n + 1), TRY_AGAIN);
      },
    );
    return () => {
      left = true;
      clearTimeout(timer);
    };
  }, [wanted, tries]);

  return shapes;
}
