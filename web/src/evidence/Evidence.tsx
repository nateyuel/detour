import type { ReactNode } from "react";

import { BackToDay } from "./BackToDay";
import results from "./evidence.json";

const REPO = "https://github.com/nateyuel/detour";

const seconds = (ms: number) => `${(ms / 1000).toFixed(ms < 1000 ? 2 : 1)} s`;
const day = (iso: string) =>
  new Date(iso).toLocaleDateString("en-GB", {
    day: "numeric",
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  });

/** What was measured, from the results files in the repository and nothing else. */
export function Evidence() {
  return (
    <div className="evidence">
      <header>
        <BackToDay />
      </header>
      <main>
        <h1>What Detour can show for itself</h1>
        <p className="lead">
          Four claims, how each was measured, and what the result does not prove. Every result
          here is worked out from files in the{" "}
          <a href={REPO}>repository</a>, where the programs that made them can be
          run again. &quot;Typical&quot; is the middle result: half were lower and half higher.
        </p>
        <Disturbance />
        <Speed />
        <Search />
        <Reading />
      </main>
      <footer>
        The customers and jobs are made up. Streets come from{" "}
        <a href="https://www.openstreetmap.org/copyright">OpenStreetMap contributors</a>.
      </footer>
    </div>
  );
}

function Section(props: { id: string; title: string; children: ReactNode }) {
  return (
    <section aria-labelledby={props.id}>
      <h2 id={props.id}>{props.title}</h2>
      {props.children}
    </section>
  );
}

/** What the numbers leave open, and how to get them again. */
function Limits({ children, command }: { children: ReactNode; command: string }) {
  return (
    <div className="limits">
      <h3>What this does not show</h3>
      <p>{children}</p>
      <pre tabIndex={0} aria-label="Command to repeat it">
        {command}
      </pre>
    </div>
  );
}

/** A wide table scrolls by itself, by keyboard too. */
function Table({ caption, children }: { caption: string; children: ReactNode }) {
  return (
    <div className="wide" role="region" aria-label={caption} tabIndex={0}>
      <table>
        <caption>{caption}</caption>
        {children}
      </table>
    </div>
  );
}

function Disturbance() {
  const { fewestCalls, leastDriving, fromScratch } = results.disturbance;
  const ways = [
    { name: "Detour, fewest calls", ...fewestCalls },
    { name: "Detour, least driving", ...leastDriving },
    { name: "Planned again from scratch", ...fromScratch },
  ];
  return (
    <Section
      id="calls"
      title={`A typical breakdown means ${fewestCalls.calls} customer calls, not ${fromScratch.calls}`}
    >
      <p>
        {fewestCalls.days} sample days of 46 jobs each lost a van for the day between 9:30
        and 11:30. Each was repaired by Detour, then planned again from scratch for the least
        driving. A customer needs a call when their visit moves by more than 15 minutes or goes
        to another engineer.
      </p>
      <div className="pair">
        {[ways[0], ways[2]].map((way) => (
          <div key={way.name}>
            <b className="big">{way.calls}</b>
            <p>{way.name}</p>
            <div className="pips" aria-hidden="true">
              {Array.from({ length: way.calls }, (_, i) => (
                <i key={i} />
              ))}
            </div>
          </div>
        ))}
      </div>
      <p>
        Fewer calls cost driving: {fewestCalls.extraMinutes - fromScratch.extraMinutes} minutes
        more per breakdown, shared by the whole team. The dispatcher sees both ends and chooses.
      </p>
      <Table caption={`${fewestCalls.days} breakdowns`}>
        <thead>
          <tr>
            <th scope="col">Plan</th>
            <th scope="col">Calls, typical</th>
            <th scope="col">Calls, most</th>
            <th scope="col">Driving added, average</th>
            <th scope="col">Late visits, all days</th>
          </tr>
        </thead>
        <tbody>
          {ways.map((way) => (
            <tr key={way.name}>
              <th scope="row">{way.name}</th>
              <td>{way.calls}</td>
              <td>{way.mostCalls}</td>
              <td>{way.extraMinutes} min</td>
              <td>{way.late}</td>
            </tr>
          ))}
        </tbody>
      </Table>
      <Limits command="cargo run --release -p detour-engine --example evidence">
        How a real firm&apos;s days would behave. The jobs are made up, at real junctions in
        Bristol, and driving times have no traffic in them. The day planned from scratch uses
        Detour&apos;s own search with five times the effort, not another product.
      </Limits>
    </Section>
  );
}

function Speed() {
  const { timing } = results;
  const target = timing.find((row) => row.jobs === 200)!;
  const longest = Math.max(1000, ...timing.map((row) => row.slowest)) * 1.05;
  const across = (ms: number) => `${(100 * ms) / longest}%`;
  return (
    <Section
      id="speed"
      title={`Repairs for ${target.jobs} jobs are ready in ${seconds(target.middle)}`}
    >
      <p>
        The goal was under a second at {target.jobs} jobs. Each time covers every choice the
        dispatcher is offered, not only the first.
      </p>
      <div className="bars" aria-hidden="true">
        {timing.map((row) => (
          <div key={row.jobs}>
            <span>{row.jobs} jobs</span>
            <div className="track">
              <i style={{ width: across(row.middle) }} />
              <u style={{ left: across(row.slowest) }} />
              <s style={{ left: across(1000) }} />
            </div>
          </div>
        ))}
        <p className="key">
          <span>
            <i /> typical
          </span>
          <span>
            <u /> slowest
          </span>
          <span>
            <s /> one second
          </span>
        </p>
      </div>
      <Table caption={`${target.runs} breakdowns of each size, on a four-core laptop`}>
        <thead>
          <tr>
            <th scope="col">Day</th>
            <th scope="col">Typical</th>
            <th scope="col">Slowest</th>
          </tr>
        </thead>
        <tbody>
          {timing.map((row) => (
            <tr key={row.jobs}>
              <th scope="row">
                {row.jobs} jobs, {row.engineers} engineers
              </th>
              <td>{seconds(row.middle)}</td>
              <td>{seconds(row.slowest)}</td>
            </tr>
          ))}
        </tbody>
      </Table>
      <Limits command="cargo run --release -p detour-engine --example evidence">
        How it does on a small shared server, or with many people repairing at once. These times
        are from a laptop doing little else.
      </Limits>
    </Section>
  );
}

function Search() {
  return (
    <Section id="search" title="The search holds up on published problems">
      <p>
        Two standard sets of routing problems have best known answers to compare with. The
        open-source solver <a href="https://github.com/reinterpretcat/vrp">vrp-core</a> was given
        the same time on the same laptop, one thread each. Fewer vehicles ranks first, then less
        distance.
      </p>
      {results.solver.map((set) => {
        const rows = [
          { name: "Detour", ...set.detour },
          { name: "vrp-core", ...set.yardstick },
        ];
        return (
          <Table
            key={set.name}
            caption={`${set.name}: ${set.instances} problems of ${set.customers} customers, ${set.seconds} s each`}
          >
            <thead>
              <tr>
                <th scope="col">Solver</th>
                <th scope="col">Vehicles, best known {set.bestKnown}</th>
                <th scope="col">Problems at the best known count</th>
                <th scope="col">Extra distance on those</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => (
                <tr key={row.name}>
                  <th scope="row">{row.name}</th>
                  <td>{row.vehicles}</td>
                  <td>{row.bestCount}</td>
                  <td>{row.gap}%</td>
                </tr>
              ))}
            </tbody>
          </Table>
        );
      })}
      <Limits command="cargo run --release -p detour-bench -- crates/bench/data/solomon 10 3 report.tsv">
        That Detour&apos;s search is the better solver. vrp-core handles many more kinds of
        problem, is built for longer runs and gains from using every core. Detour still needs more
        vehicles than the best known answers. Each problem was run once, so small differences are
        noise.
      </Limits>
    </Section>
  );
}

const OUTCOMES = {
  right: "exactly right",
  "asked-more": "asked for more than needed, or refused",
  wrong: "wrong",
  "no-answer": "no answer",
} as const;
type Outcome = keyof typeof OUTCOMES;

function Reading() {
  const { labels } = results;
  const [first] = results.reading;
  const count = (list: { outcome: string }[], outcome: Outcome) =>
    list.filter((o) => o.outcome === outcome).length;
  const unseen = first.outcomes.slice(-labels.fresh);
  return (
    <Section
      id="reading"
      title={`Typed messages: ${count(first.outcomes, "right")} of ${first.outcomes.length} read exactly`}
    >
      <p>
        The right form for {first.outcomes.length} messages was written down before any model saw
        them: {labels.complete} say everything, {labels.incomplete} leave something out and{" "}
        {labels.refuse} must be refused. The instructions to the model were improved once after
        the first {first.outcomes.length - labels.fresh}. The other {labels.fresh} were new to
        it, and {first.provider} read {count(unseen, "right")} of those exactly. A form is always
        shown to a person before it is used.
      </p>
      {results.reading.map((run) => {
        const missed = run.outcomes.filter((o) => o.outcome !== "right");
        return (
          <div key={run.provider} className="run">
            <h3>
              {run.provider}, {run.model}
            </h3>
            <div className="squares" aria-hidden="true">
              {run.outcomes.map((o) => (
                <i key={o.text} className={o.outcome} />
              ))}
            </div>
            <ul className="counts">
              {(Object.keys(OUTCOMES) as Outcome[]).map((outcome) => (
                <li key={outcome}>
                  <i className={outcome} aria-hidden="true" />
                  <b>{count(run.outcomes, outcome)}</b> {OUTCOMES[outcome]}
                </li>
              ))}
            </ul>
            <p>
              Half the answers took under {seconds(run.milliseconds)}. One run on a free plan,{" "}
              {day(run.date)}.
            </p>
            <details>
              <summary>The {missed.length} that were not right</summary>
              <ul>
                {missed.map((o) => (
                  <li key={o.text}>
                    <q>{o.text}</q> {OUTCOMES[o.outcome as Outcome]}
                  </li>
                ))}
              </ul>
            </details>
          </div>
        );
      })}
      <Limits command={`cargo run -p detour-server --example read -- groq ${first.date}`}>
        An error rate: {first.outcomes.length} messages are a first check. Gemini did not
        always answer in time, which is why it is only the spare.
      </Limits>
    </Section>
  );
}
