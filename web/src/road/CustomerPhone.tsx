"use client";

import type { Command, Day } from "@/live/protocol";
import { around } from "@/map/bounds";
import { MapView } from "@/map/MapView";
import { useShapes } from "@/map/roads";
import { legs } from "@/map/vans";

import { clock, address, plural } from "@/desk/words";

type Props = {
  day: Day;
  job: string;
  disabled: boolean;
  send: (command: Command) => void;
};

/** What one customer sees. It shows their visit and nobody else's. */
export function CustomerPhone({ day, job, disabled, send }: Props) {
  const visit = day.jobs[job];
  const stop = day.stops[job];
  const changed = job in day.told;
  const round = stop ? legs(day, day.routes, day.stops, stop.engineer) : [];
  const index = round.findIndex((leg) => leg.job === job);
  const last = index >= 0 ? round[index] : null;
  const shapes = useShapes(last ? [last.name] : []);
  const shape = last ? shapes[last.name] : undefined;

  if (!stop) {
    return (
      <div className="phone">
        <header className="vis">
          <p>Your visit has changed</p>
          <b>Not today</b>
          <p>Harbour Heating cannot reach you today and will offer another day.</p>
        </header>
        <div className="body">
          <p>
            <b>{visit.kind}</b>, {address(visit)}
          </p>
        </div>
        <div className="foot" />
      </div>
    );
  }

  const who = day.team[stop.engineer].name;
  const was = day.told[job];
  const before = round.slice(0, index).filter((leg) => leg.stop.end > day.now).length;
  const answer = day.replies[job];
  const reply = (value: "works" | "another_time") =>
    send({ type: "reply", job: Number(job), answer: value });

  return (
    <div className="phone">
      <header className={changed ? "vis" : undefined}>
        <p>{changed ? "Your visit has changed" : "Your visit today"}</p>
        <b className="num">{clock(stop.start)}</b>
        <p>
          {who} is coming
          {was
            ? `, instead of ${was.engineer !== stop.engineer ? `${day.team[was.engineer].name} ` : ""}at ${clock(was.start)}`
            : ""}
          .
        </p>
      </header>
      <MapView
        label={`Map of the last part of ${who}'s drive to you`}
        lines={shape ? [{ shape, kind: "changed" }] : []}
        dots={[
          {
            id: job,
            at: [visit.position.lon, visit.position.lat],
            kind: "planned",
            picked: true,
          },
        ]}
        vans={[]}
        bounds={around([...(shape ?? []), [visit.position.lon, visit.position.lat]])}
      />
      <div className="body">
        <p>
          <b>{visit.kind}</b>, {address(visit)}
        </p>
        <p className="why">
          {before ? `${who} has ${plural(before, "visit")} before yours.` : `You are ${who}'s next visit.`}
        </p>
      </div>
      <div className="foot">
        {!changed ? null : answer === "works" ? (
          <p role="status">
            <b>Thank you.</b> See you at about {clock(stop.start)}.
          </p>
        ) : answer === "another_time" ? (
          <p role="status">
            <b>Dispatch has been told</b> you need another time.
          </p>
        ) : (
          <>
            <button className="big" disabled={disabled} onClick={() => reply("works")}>
              That works
            </button>
            <button disabled={disabled} onClick={() => reply("another_time")}>
              Choose another time
            </button>
          </>
        )}
      </div>
    </div>
  );
}
