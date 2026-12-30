"use client";

import { useMemo } from "react";

import type { Day } from "@/live/protocol";
import { around } from "@/map/bounds";
import { MapView, type Dot, type Line } from "@/map/MapView";
import { useShapes } from "@/map/roads";
import { useGlide } from "@/map/useGlide";
import { driven, legs, van } from "@/map/vans";

import { look, offRoad, type Shown } from "./model";

type Props = {
  day: Day;
  plan: Shown;
  engineer: number;
  job: string | null;
  onJob: (job: string) => void;
};

/** Today on the streets: one engineer's round, what a repair changes, the vans. */
export function DeskMap({ day, plan, engineer, job, onJob }: Props) {
  const focus = job && plan.told.has(job) ? plan.stops[job].engineer : engineer;
  const planned = day.team.map((_, e) => legs(day, plan.routes, plan.stops, e));
  const shapes = useShapes([...planned.flat().map((leg) => leg.name), ...driven(day)]);
  const time = useGlide(day.now);

  const lines = useMemo(() => {
    const route: Line[] = planned[focus]
      .filter((leg) => leg.stop.end > day.now && shapes[leg.name])
      .map((leg) => ({ shape: shapes[leg.name], kind: "route" }));
    const changed: Line[] = planned
      .flat()
      .filter((leg) => plan.told.has(leg.job) && shapes[leg.name])
      .map((leg) => ({ shape: shapes[leg.name], kind: "changed" }));
    return [...route, ...changed];
    // `planned` is worked out from the day and the plan.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [day, plan.option, focus, shapes]);

  const dots = useMemo(
    () =>
      Object.entries(day.jobs).flatMap(([id, visit]): Dot[] => {
        const stop = plan.stops[id];
        const kind = stop ? look(day, plan, id, stop) : "missed";
        if (!stop && !plan.missed.includes(id)) return [];
        return [
          {
            id,
            at: [visit.position.lon, visit.position.lat],
            kind,
            picked: id === job,
          },
        ];
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [day, plan.option, job],
  );

  const vans = day.team.map((member, e) => ({
    initial: member.name[0],
    name: member.name,
    at: van(day, shapes, e, time),
    off: !!offRoad(day, e),
  }));
  const bounds = around(dots.map((d) => d.at));

  return (
    <div className="mapbox">
      <MapView
        label="Map of Bristol with today's visits and vans"
        lines={lines}
        dots={dots}
        vans={vans}
        bounds={bounds}
        onPick={onJob}
      />
      {/* A sample of the line, as its colour differs between light and dark. */}
      <p className="legend">
        <i className={plan.told.size ? "changed" : undefined} aria-hidden="true" />
        {plan.told.size ? "Driving that changes" : `${day.team[focus].name}'s route`}
      </p>
    </div>
  );
}
