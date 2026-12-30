"use client";

import { useState } from "react";

import type { Command, Day } from "@/live/protocol";

import { customers } from "./customers";
import { CustomerPhone } from "./CustomerPhone";
import { EngineerPhone } from "./EngineerPhone";

type Props = {
  day: Day;
  engineer: number;
  job: string | null;
  disabled: boolean;
  onEngineer: (engineer: number) => void;
  onJob: (job: string) => void;
  send: (command: Command) => void;
};

/** The same day as the two people away from the desk see it. */
export function Road({ day, engineer, job, disabled, onEngineer, onJob, send }: Props) {
  const list = customers(day);
  const [chosen, setChosen] = useState<string | null>(job);
  const shown = chosen && list.includes(chosen) ? chosen : list[0];

  return (
    <>
      <section className="phonecol" aria-labelledby="engineer-phone">
        <div className="phonehead">
          <h2 id="engineer-phone">{day.team[engineer].name}&apos;s phone</h2>
          <select
            aria-label="Engineer"
            value={engineer}
            onChange={(e) => onEngineer(Number(e.target.value))}
          >
            {day.team.map((member, i) => (
              <option key={member.name} value={i}>
                {member.name}
              </option>
            ))}
          </select>
        </div>
        <EngineerPhone day={day} engineer={engineer} disabled={disabled} send={send} />
      </section>

      <section className="phonecol" aria-labelledby="customer-phone">
        <div className="phonehead">
          <h2 id="customer-phone">
            {shown ? `${day.jobs[shown].name}'s phone` : "Customer's phone"}
          </h2>
          {shown ? (
            <select
              aria-label="Customer"
              value={shown}
              onChange={(e) => {
                setChosen(e.target.value);
                onJob(e.target.value);
              }}
            >
              {list.map((id) => (
                <option key={id} value={id}>
                  {day.jobs[id].name}
                  {id in day.told ? " (changed)" : ""}
                </option>
              ))}
            </select>
          ) : null}
        </div>
        {shown ? (
          <CustomerPhone key={shown} day={day} job={shown} disabled={disabled} send={send} />
        ) : (
          <div className="phone">
            <header>
              <p>Harbour Heating</p>
              <b>All visits done</b>
            </header>
          </div>
        )}
      </section>
    </>
  );
}
