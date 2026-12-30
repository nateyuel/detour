import type { Day } from "@/live/protocol";

import { calls, givenUp } from "./model";
import { driving, plural } from "./words";

type Props = { day: Day; choice: number; onChoose: (choice: number) => void };

/** The repairs to choose between, when there is one waiting. */
export function Ways({ day, choice, onChoose }: Props) {
  if (!day.proposal) return null;
  const { options } = day.proposal;
  return (
    <section className="ways" aria-labelledby="ways">
      <h2 id="ways">
        {options.length > 1 ? `${options.length} ways to fix it` : "One good way to fix it"}
      </h2>
      <ul>
        {options.map((option, i) => {
          const tell = calls(day, option);
          const off = givenUp(day, option);
          return (
            <li key={i}>
              <button data-way={i} aria-pressed={i === choice} onClick={() => onChoose(i)}>
                <span className="pips" aria-hidden="true">
                  {option.told.map((id) => (
                    <i key={id} />
                  ))}
                  {off.map((id) => (
                    <i key={id} className="x" />
                  ))}
                </span>
                <b>{tell ? `Tell ${plural(tell, "customer")}` : "Nobody needs a call"}</b>
                <span>
                  {driving(option.extra_driving)}
                  {option.late ? `, ${option.late} outside the promised time` : ""}
                  {off.length
                    ? `, ${plural(off.length, "job")} moved to another day`
                    : ""}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
