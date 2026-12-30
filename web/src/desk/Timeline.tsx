import { useEffect, useRef, type CSSProperties, type KeyboardEvent } from "react";

import type { Day } from "@/live/protocol";

import { across, lane, look, offRoad, step, FIRST, LAST, type Shown } from "./model";
import { clock, plural } from "./words";

const HEAD = 26;
const LANE = 58;
const BLOCK = 38;
const HOURS = Array.from({ length: (LAST - FIRST) / 3600 }, (_, i) => FIRST + i * 3600);

const top = (engineer: number) => HEAD + engineer * LANE + 10;
const span = (from: number, to: number) => `${across(to) - across(from)}%`;

type Props = {
  day: Day;
  plan: Shown;
  engineer: number;
  job: string | null;
  onEngineer: (engineer: number) => void;
  onJob: (job: string | null) => void;
};

export function Timeline({ day, plan, engineer, job, onEngineer, onJob }: Props) {
  const grid = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);

  // A narrow screen opens on the present, not on eight in the morning.
  useEffect(() => {
    const el = scroller.current;
    if (el && el.scrollWidth > el.clientWidth) {
      el.scrollLeft = (across(day.now) / 100) * el.scrollWidth - el.clientWidth / 3;
    }
    // Only on opening: following the clock would fight whoever is scrolling.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // One stop in the tab order for the whole board; arrows move within it.
  const entry =
    job && job in plan.stops ? job : (lane(plan, engineer)[0] ?? Object.keys(plan.stops)[0]);

  function keys(event: KeyboardEvent<HTMLButtonElement>, id: string) {
    if (event.key === "Escape") return onJob(null);
    const next = step(plan, id, event.key);
    if (!next) return;
    event.preventDefault();
    onJob(next);
    grid.current?.querySelector<HTMLElement>(`[data-job="${next}"]`)?.focus();
  }

  const height = HEAD + day.team.length * LANE;

  return (
    <div className="scroll" ref={scroller}>
      <div className="sheet">
        <div className="grid" ref={grid} style={{ height }}>
          {HOURS.map((t) => (
            <div key={t} className="hr" style={{ left: `${across(t)}%` }} aria-hidden="true">
              {clock(t)}
            </div>
          ))}

          {day.team.map((member, e) => {
            const off = offRoad(day, e);
            const note = off
              ? off.until === null
                ? "Off the road"
                : `Out until ${clock(off.until)}`
              : member.heat_pumps
                ? "Heat pumps"
                : plural(lane(plan, e).length, "job");
            return (
              <div
                key={member.name}
                className={`lane${e === engineer ? " sel" : ""}${off ? " off" : ""}`}
                style={{ top: HEAD + e * LANE }}
              >
                <button aria-pressed={e === engineer} onClick={() => onEngineer(e)}>
                  {member.name}
                  <small>{note}</small>
                </button>
              </div>
            );
          })}

          {Object.entries(plan.stops).map(([id, stop]) =>
            stop.drive > 60 ? (
              <div
                key={id}
                className="go"
                style={{
                  left: `${across(stop.start - stop.drive)}%`,
                  width: span(stop.start - stop.drive, stop.start),
                  top: top(stop.engineer) + 18,
                }}
              />
            ) : null,
          )}

          {/* Where a moved visit was. */}
          {[...plan.told].map((id) => {
            const was = day.stops[id];
            return was ? (
              <div
                key={id}
                className="was"
                style={{
                  left: `${across(was.start)}%`,
                  width: span(was.start, was.end),
                  top: top(was.engineer),
                }}
              />
            ) : null;
          })}

          <svg
            className="links"
            viewBox={`0 0 100 ${height}`}
            preserveAspectRatio="none"
            aria-hidden="true"
          >
            {[...plan.told].map((id) => {
              const was = day.stops[id];
              const now = plan.stops[id];
              if (!was || !now || was.engineer === now.engineer) return null;
              const down = now.engineer > was.engineer;
              const [x0, x1] = [was, now].map((s) => across((s.start + s.end) / 2));
              const y0 = top(was.engineer) + (down ? BLOCK : 0);
              const y1 = top(now.engineer) + (down ? 0 : BLOCK);
              const middle = (y0 + y1) / 2;
              return (
                <path
                  key={id}
                  d={`M${x0} ${y0}C${x0} ${middle} ${x1} ${middle} ${x1} ${y1}`}
                  className={id === job ? "on" : undefined}
                  vectorEffect="non-scaling-stroke"
                />
              );
            })}
          </svg>

          <div className="now" style={{ left: `${across(day.now)}%` }}>
            <b>{clock(day.now)}</b>
          </div>

          {Object.entries(plan.stops)
            // Kept in one order, so that a moved block glides instead of being redrawn.
            .sort(([a], [b]) => Number(a) - Number(b))
            .map(([id, stop]) => {
              const visit = day.jobs[id];
              const kind = look(day, plan, id, stop);
              const state = { done: ", done", late: ", late", changed: ", changed", planned: "" };
              const style: CSSProperties = {
                left: `${across(stop.start)}%`,
                width: span(stop.start, stop.end),
                top: top(stop.engineer),
              };
              return (
                <button
                  key={id}
                  data-job={id}
                  className={`job ${kind}${id === job ? " on" : ""}`}
                  style={style}
                  tabIndex={id === entry ? 0 : -1}
                  aria-pressed={id === job}
                  aria-label={`${visit.name}, ${visit.kind}, ${day.team[stop.engineer].name} at ${clock(stop.start)}, promised ${clock(visit.from)} to ${clock(visit.to)}${state[kind]}`}
                  onClick={() => onJob(id)}
                  onKeyDown={(event) => keys(event, id)}
                >
                  {visit.name}
                </button>
              );
            })}
        </div>
      </div>
    </div>
  );
}
