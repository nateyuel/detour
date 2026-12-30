"use client";

import { useEffect, useRef, useState } from "react";

import type { Command, Day } from "@/live/protocol";
import { Road } from "@/road/Road";

import { Changes } from "./Changes";
import { DeskMap } from "./DeskMap";
import { calls, headline, offRoad, shown, LAST } from "./model";
import { Tell } from "./Tell";
import { Timeline } from "./Timeline";
import { useDay } from "./useDay";
import { Ways } from "./Ways";
import { clock, plural } from "./words";

/** While running, the clock moves this far this often. */
const TICK = { minutes: 5, every: 1000 };
const LATE_BY = 45;
type View = "desk" | "road";
/** Opened with a full page load, which drops everything about the ended day. */
const NEW_DAY = "/";

export function Desk() {
  const { day, status, refusal, busy, failed, send } = useDay();

  if (day) {
    return (
      <Board day={day} status={status} refusal={refusal} busy={busy} send={send} />
    );
  }
  return (
    <main className="notice">
      <h1>Detour</h1>
      <p role="status">
        {status === "gone"
          ? "This day has ended."
          : failed || status === "lost"
            ? "The server is not answering."
            : "Opening the day."}
      </p>
      {status === "gone" || failed ? <a href={NEW_DAY}>Start a new day</a> : null}
    </main>
  );
}

type Props = Pick<ReturnType<typeof useDay>, "status" | "refusal" | "busy" | "send"> & {
  day: Day;
};

export function Board({ day, status, refusal, busy, send }: Props) {
  const [engineer, setEngineer] = useState(0);
  const [picked, setPicked] = useState<{ about: string; job: string | null }>({
    about: "",
    job: null,
  });
  const [chosen, setChosen] = useState({ proposal: 0, option: 0 });
  const [running, setRunning] = useState(false);
  const [waits, setWaits] = useState(false);
  const [view, setView] = useState<View>(() =>
    new URLSearchParams(window.location.search).get("view") === "road" ? "road" : "desk",
  );

  const proposal = day.proposal;
  const choice = proposal && chosen.proposal === proposal.id ? chosen.option : 0;
  const plan = shown(day, choice);
  // A new report opens on its first change. Pinning a time works the same repair
  // out again, so what was picked stays open.
  const about = proposal?.causes.join() ?? "";
  const first = plan.option?.told.length ? String(plan.option.told[0]) : null;
  const job = proposal && picked.about !== about ? first : picked.job;

  const live = status === "live";
  const disabled = !live || busy;
  const over = day.now >= LAST;
  const ticking = running && !disabled && !proposal && !over && !refusal;

  useEffect(() => {
    if (!ticking) return;
    const timer = setInterval(
      () => send({ type: "advance", minutes: TICK.minutes }),
      TICK.every,
    );
    return () => clearInterval(timer);
  }, [ticking, send]);

  // A repair stops the clock for good, whoever reported it.
  if (running && proposal) setRunning(false);

  // Most changes remove the button that asked for them. Carry on from the options,
  // or from the bar when there are none.
  const asked = useRef(false);
  useEffect(() => {
    if (!asked.current || busy) return;
    asked.current = false;
    if (document.activeElement && document.activeElement !== document.body) return;
    const next = proposal ? "[data-way][aria-pressed=true]" : ".acts button";
    document.querySelector<HTMLElement>(next)?.focus({ preventScroll: true });
  }, [busy, proposal]);

  /** Ask for a change. The clock stops until someone starts it again. */
  function ask(command: Command) {
    asked.current = true;
    setRunning(false);
    setWaits(false);
    send(command);
  }

  function pick(next: string | null) {
    setPicked({ about, job: next });
    if (next && next in plan.stops) setEngineer(plan.stops[next].engineer);
  }

  /** The view is kept in the address, so that one can be opened in its own window. */
  function show(next: View) {
    const url = new URL(window.location.href);
    if (next === "desk") url.searchParams.delete("view");
    else url.searchParams.set("view", next);
    window.history.replaceState(null, "", url);
    setView(next);
  }

  function run() {
    if (proposal) setWaits(true);
    else setRunning(!ticking);
  }

  const member = day.team[engineer];
  const off = offRoad(day, engineer);
  const tell = plan.option ? calls(day, plan.option) : 0;
  const warning =
    status === "gone"
      ? "This day has ended."
      : !live
        ? "Connection lost. Reconnecting."
        : (refusal ??
          (proposal && waits
            ? "The clock waits while a repair is open. Apply or discard it first."
            : null));

  return (
    <>
      <header className={`bar${proposal ? " open" : ""}`}>
        <h1>Detour</h1>
        <nav aria-label="Views">
          <button aria-pressed={view === "desk"} onClick={() => show("desk")}>
            <span className="long">Dispatch </span>desk
          </button>
          <button aria-pressed={view === "road"} onClick={() => show("road")}>
            <span className="long">On the </span>road
          </button>
        </nav>
        <p className="state" role="status">
          {headline(day)}
        </p>
        <div className="acts">
          {proposal ? (
            <div className="decide">
              <button
                className="apply"
                disabled={disabled}
                onClick={() =>
                  ask({ type: "apply", proposal: proposal.id, option: choice })
                }
              >
                {tell ? `Apply and tell ${plural(tell, "customer")}` : "Apply"}
              </button>
              <button
                disabled={disabled}
                onClick={() => ask({ type: "discard", proposal: proposal.id })}
              >
                Discard
              </button>
            </div>
          ) : day.can_undo ? (
            <button disabled={disabled} onClick={() => ask({ type: "undo" })}>
              Undo
            </button>
          ) : null}
          <CopyLink />
        </div>
        <div className="time">
          <button aria-pressed={ticking} disabled={!live || over} onClick={run}>
            {ticking ? "Pause" : "Run clock"}
          </button>
          <b className="num">{clock(day.now)}</b>
        </div>
      </header>

      {view === "road" ? (
        <main className="road">
          {warning ? (
            <p className="warning" role="alert">
              {warning} {status === "gone" ? <a href={NEW_DAY}>Start a new day</a> : null}
            </p>
          ) : null}
          <Road
            day={day}
            engineer={engineer}
            job={job}
            disabled={disabled}
            onEngineer={setEngineer}
            onJob={pick}
            // An answer changes no plan, so the clock can run on.
            send={(command) => (command.type === "reply" ? send(command) : ask(command))}
          />
        </main>
      ) : (
      <main className="desk">
        <section className="left" aria-label="Timeline">
          <Tell
            day={day}
            disabled={disabled}
            onStart={() => setRunning(false)}
            onReport={(command) => {
              if ("engineer" in command) setEngineer(command.engineer);
              ask(command);
            }}
          />
          <div className="quick">
            {off ? (
              <span>
                <b>{member.name}</b> is off the road
                {off.until === null ? " today" : ` until ${clock(off.until)}`}.
              </span>
            ) : (
              <>
                <span>
                  Selected: <b>{member.name}</b>
                </span>
                <button disabled={disabled} onClick={() => ask({ type: "van_off", engineer, until: null })}>
                  Van broke down
                </button>
                <button
                  disabled={disabled}
                  onClick={() => ask({ type: "running_late", engineer, minutes: LATE_BY })}
                >
                  Running {LATE_BY} min late
                </button>
              </>
            )}
            <button disabled={disabled} onClick={() => ask({ type: "urgent_call" })}>
              Urgent call comes in
            </button>
          </div>
          {warning ? (
            <p className="warning" role="alert">
              {warning} {status === "gone" ? <a href={NEW_DAY}>Start a new day</a> : null}
            </p>
          ) : null}
          <Timeline
            day={day}
            plan={plan}
            engineer={engineer}
            job={job}
            onEngineer={(e) => {
              setEngineer(e);
              if (!proposal) setPicked({ about, job: null });
            }}
            onJob={pick}
          />
          <Ways
            day={day}
            choice={choice}
            onChoose={(option) => {
              if (proposal) setChosen({ proposal: proposal.id, option });
            }}
          />
        </section>
        <aside className="right" aria-label="Map and changes">
          <DeskMap day={day} plan={plan} engineer={engineer} job={job} onJob={pick} />
          <Changes
            day={day}
            plan={plan}
            job={job}
            disabled={disabled}
            onJob={pick}
            onKeep={(id, keep) => {
              pick(id);
              ask({ type: keep ? "pin" : "unpin", job: Number(id) });
            }}
          />
        </aside>
      </main>
      )}

      <footer>
        Harbour Heating and its customers are made up. Streets and driving times come from{" "}
        <a href="https://www.openstreetmap.org/copyright">OpenStreetMap contributors</a>, and
        every plan is calculated by Detour&apos;s own engine.{" "}
        <a href="/evidence">How well it does</a>
      </footer>
    </>
  );
}

/** A second screen on the same day is the quickest way to see that it is shared. */
function CopyLink() {
  const [copied, setCopied] = useState(false);
  return (
    <button
      onClick={() =>
        navigator.clipboard?.writeText(window.location.href).then(() => {
          setCopied(true);
          setTimeout(() => setCopied(false), 2000);
        })
      }
    >
      {copied ? (
        "Link copied"
      ) : (
        <>
          Copy link<span className="long"> to this day</span>
        </>
      )}
    </button>
  );
}
