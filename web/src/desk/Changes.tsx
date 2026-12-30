import type { Day, Stop } from "@/live/protocol";

import { answers, calls, facts, type Shown } from "./model";
import { clock, list, message, plural, promise, why } from "./words";

type Props = {
  day: Day;
  plan: Shown;
  job: string | null;
  disabled: boolean;
  onJob: (job: string | null) => void;
  onKeep: (job: string, keep: boolean) => void;
};

/** Who has to hear about the repair and why, or the job that was picked. */
export function Changes({ day, plan, job, disabled, onJob, onKeep }: Props) {
  const picked = job && job in plan.stops ? job : null;
  const missed = plan.missed.length ? (
    <p className="miss">
      Nobody can reach{" "}
      {list(
        plan.missed.map(
          (id) => `${day.jobs[id].name}${day.jobs[id].heat_pump ? " (heat pump)" : ""}`,
        ),
      )}{" "}
      today. Offer another day.
    </p>
  ) : null;

  if (!plan.option && !picked) {
    const { done, toGo, late } = facts(day);
    return (
      <div className="slip">
        <h2>{Object.keys(day.told).length ? "Changes are applied" : "The day is on plan"}</h2>
        <div className="facts num">
          <div>
            <b>{done}</b>
            <span>jobs done</span>
          </div>
          <div>
            <b>{toGo}</b>
            <span>to go</span>
          </div>
          <div>
            <b>{late}</b>
            <span>outside the promised time</span>
          </div>
        </div>
        <p className="why">Pick a job on the timeline or the map, or report what happened.</p>
        {answers(day).length ? (
          <ul className="replies" aria-label="Replies from customers">
            {answers(day).map(([id, answer]) => (
              <li key={id}>
                <button onClick={() => onJob(id)}>
                  {day.jobs[id].name} {answer}
                </button>
              </li>
            ))}
          </ul>
        ) : null}
        {missed}
      </div>
    );
  }

  const rows = plan.option
    ? [...plan.told].sort((a, b) => plan.stops[a].start - plan.stops[b].start)
    : [];
  if (picked && !rows.includes(picked)) rows.unshift(picked);
  const tell = plan.option ? calls(day, plan.option) : 0;

  return (
    <div className="slip">
      <h2>
        {plan.option
          ? tell
            ? `${plural(tell, "customer")} to tell`
            : "Nobody needs a call"
          : "Job details"}
      </h2>
      {missed}
      <ol>
        {rows.map((id) => (
          <Row
            key={id}
            day={day}
            plan={plan}
            id={id}
            stop={plan.stops[id]}
            open={id === picked}
            disabled={disabled}
            onJob={onJob}
            onKeep={onKeep}
          />
        ))}
      </ol>
    </div>
  );
}

type RowProps = Omit<Props, "job"> & { id: string; stop: Stop; open: boolean };

function Row({ day, plan, id, stop, open, disabled, onJob, onKeep }: RowProps) {
  const visit = day.jobs[id];
  const moved = plan.told.has(id);
  const before = moved ? day.stops[id] : undefined;
  const bad = stop.start > visit.to;
  const pinned = day.proposal?.pins.includes(Number(id)) ?? false;
  const promised = day.stops[id];
  // A visit already under way cannot be pinned or moved.
  const canPin = !!plan.option && !!promised && (pinned || promised.depart >= day.now);
  const told = !plan.option && id in day.told;

  return (
    <li className={open ? "on" : undefined}>
      <button className="head" aria-expanded={open} onClick={() => onJob(open ? null : id)}>
        <span>{visit.name}</span>
        <span className="num">{clock(stop.start)}</span>
      </button>
      <p className="move num">
        {before ? (
          <s>
            {clock(before.start)}
            {before.engineer !== stop.engineer ? ` ${day.team[before.engineer].name}` : ""}
          </s>
        ) : null}
        <span className={moved ? `mark${bad ? " bad" : ""}` : undefined}>
          {clock(stop.start)} {day.team[stop.engineer].name}
        </span>
      </p>
      {!plan.option && day.replies[id] ? (
        <p className="move">
          <span className="mark">
            {day.replies[id] === "works" ? "Customer confirmed" : "Asks for another time"}
          </span>
        </p>
      ) : null}
      <p className="why">
        {moved && plan.option
          ? why(day, stop, plan.option.reasons[id] ?? [], id)
          : promise(visit)}
      </p>
      {open ? (
        <div className="more">
          {moved ? <p className="why">{promise(visit)}</p> : null}
          {moved || told ? (
            <>
              <p className="sms">{message(day, stop, moved ? before : day.told[id])}</p>
              <p className="why">A sample message. Nothing is sent.</p>
            </>
          ) : null}
          {canPin ? (
            <button
              aria-pressed={pinned}
              disabled={disabled}
              onClick={() => onKeep(id, !pinned)}
            >
              {pinned
                ? `Keeping ${clock(promised.start)}`
                : `Keep ${clock(promised.start)} for ${visit.name}`}
            </button>
          ) : null}
        </div>
      ) : null}
    </li>
  );
}
