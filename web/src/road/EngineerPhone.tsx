import type { Command, Day } from "@/live/protocol";

import { offRoad } from "@/desk/model";
import { address, clock } from "@/desk/words";

export const LATE_BY = 30;

type Props = {
  day: Day;
  engineer: number;
  disabled: boolean;
  send: (command: Command) => void;
};

/** What an engineer carries: the plan that has been applied, and nothing else. */
export function EngineerPhone({ day, engineer, disabled, send }: Props) {
  const member = day.team[engineer];
  const off = offRoad(day, engineer);
  const round = day.routes[engineer].map(String).filter((id) => id in day.stops);
  const next = round.find((id) => day.stops[id].end > day.now);
  const stop = next ? day.stops[next] : null;
  const visit = next ? day.jobs[next] : null;
  const there = !!stop && stop.start <= day.now;
  const waiting = !!day.proposal;

  return (
    <div className="phone">
      <header className={next && next in day.told ? "vis" : undefined}>
        {off ? (
          <>
            <p>{member.name}</p>
            <b>Off the road</b>
            <p>{waiting ? "Dispatch is working out your jobs." : "Dispatch has your jobs."}</p>
          </>
        ) : stop && visit ? (
          <>
            <p>{there ? "You are here until" : "Next stop at"}</p>
            <b className="num">{clock(there ? stop.end : stop.start)}</b>
            <p>
              {address(visit)}
              <br />
              {visit.name}, {visit.kind.toLowerCase()}
            </p>
          </>
        ) : (
          <>
            <p>{member.name}</p>
            <b>All done</b>
            <p>Head back to the depot.</p>
          </>
        )}
      </header>

      <div className="body">
        <ol aria-label={`${member.name}'s day`}>
          {round.map((id) => {
            const at = day.stops[id];
            const done = at.end <= day.now;
            const was = day.told[id];
            return (
              <li key={id} className={done ? "gone" : undefined}>
                <b className="num">{clock(at.start)}</b>
                <span>
                  <b>{day.jobs[id].name}</b>
                  {id in day.told && !done ? (
                    <span className="mark">
                      {was?.engineer === engineer ? "New time" : "New for you"}
                    </span>
                  ) : null}
                  <br />
                  {address(day.jobs[id])}, {done ? "done" : day.jobs[id].kind.toLowerCase()}
                </span>
              </li>
            );
          })}
        </ol>
      </div>

      <div className="foot">
        {waiting ? (
          <p role="status">
            <b>Dispatch has a repair to look at.</b> Your jobs change only if it is applied.
          </p>
        ) : null}
        {next && !off ? (
          <button
            className="big"
            disabled={disabled}
            onClick={() => send({ type: "running_late", engineer, minutes: LATE_BY })}
          >
            I&apos;m running {LATE_BY} min late
          </button>
        ) : null}
      </div>
    </div>
  );
}
