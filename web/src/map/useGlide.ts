"use client";

import { useEffect, useRef, useState } from "react";

/** How long the vans take to reach where the clock now says they are. */
const GLIDE = 900;

/** The time to draw vans at: it follows the clock smoothly instead of jumping. */
export function useGlide(now: number): number {
  const [shown, setShown] = useState(now);
  const from = useRef(now);

  useEffect(() => {
    const start = from.current;
    const still =
      now <= start || window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    let frame = 0;
    const began = performance.now();
    function draw(at: number) {
      const done = still ? 1 : Math.min(1, (at - began) / GLIDE);
      from.current = start + (now - start) * done;
      setShown(from.current);
      if (done < 1) frame = requestAnimationFrame(draw);
    }
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, [now]);

  return shown;
}
