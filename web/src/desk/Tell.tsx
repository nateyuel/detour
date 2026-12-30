"use client";

import { type FormEvent, useEffect, useRef, useState } from "react";

import type { Command, Day } from "@/live/protocol";
import { type Form, readMessage } from "@/live/read";

import { LAST } from "./model";
import { clock } from "./words";

const LONGEST = 200;

const HAPPENED = {
  van_off: "Off the road",
  running_late: "Running late",
  urgent_call: "Urgent call",
};

/** 50400 is "14:00", as a time field wants it. */
const field = (seconds: number) => clock(seconds).padStart(5, "0");

type Props = {
  day: Day;
  disabled: boolean;
  onStart: () => void;
  onReport: (command: Command) => void;
};

/** Say what happened in your own words, then check what was understood. */
export function Tell({ day, disabled, onStart, onReport }: Props) {
  const [text, setText] = useState("");
  const [reading, setReading] = useState(false);
  const [trouble, setTrouble] = useState<string | null>(null);
  const [form, setForm] = useState<Form | null>(null);
  const box = useRef<HTMLInputElement>(null);
  const stop = useRef<AbortController | null>(null);

  useEffect(() => () => stop.current?.abort(), []);

  async function read(event: FormEvent) {
    event.preventDefault();
    if (reading || disabled) return;
    if (!text.trim()) {
      setTrouble("Type what happened first.");
      return;
    }
    onStart();
    setTrouble(null);
    setReading(true);
    const mine = new AbortController();
    stop.current = mine;
    const answer = await readMessage(text, mine.signal);
    if (mine.signal.aborted) return;
    setReading(false);
    if (typeof answer === "string") setTrouble(answer);
    else setForm(answer);
  }

  if (form) {
    return (
      <Check
        day={day}
        form={form}
        text={text}
        disabled={disabled}
        onReport={(command) => {
          setForm(null);
          setText("");
          onReport(command);
        }}
        onCancel={() => {
          setForm(null);
          // The box is back on the page after this change is drawn.
          requestAnimationFrame(() => box.current?.focus());
        }}
      />
    );
  }
  return (
    <form className="tell" onSubmit={read} noValidate>
      <label htmlFor="happened">What happened?</label>
      <input
        id="happened"
        ref={box}
        value={text}
        maxLength={LONGEST}
        placeholder="Owen is out until 2pm"
        autoComplete="off"
        readOnly={reading}
        aria-describedby="heard"
        onChange={(e) => {
          setText(e.target.value);
          setTrouble(null);
        }}
      />
      <button disabled={disabled}>{reading ? "Reading" : "Read it"}</button>
      <p id="heard" role="status">
        {trouble}
      </p>
    </form>
  );
}

type CheckProps = Pick<Props, "day" | "disabled" | "onReport"> & {
  form: Form;
  text: string;
  onCancel: () => void;
};

/** The form as it was read, to correct and complete. Nothing has happened yet. */
function Check({ day, form, text, disabled, onReport, onCancel }: CheckProps) {
  const [engineer, setEngineer] = useState(form.engineer?.toString() ?? "");
  const [minutes, setMinutes] = useState(form.minutes?.toString() ?? "");
  const [back, setBack] = useState(
    form.missing.includes("until") ? "" : form.until === null ? "no" : "yes",
  );
  const [until, setUntil] = useState(form.until === null ? "" : field(form.until));
  const top = useRef<HTMLFormElement>(null);

  // Start at the first thing the message left out, or at the button when it said it all.
  // Reading takes a moment: someone who went elsewhere meanwhile is left there.
  useEffect(() => {
    if (document.activeElement && document.activeElement !== document.body) return;
    const fields = [...top.current!.querySelectorAll<HTMLElement>("select, input")];
    const blank = fields.find((f) => (f as HTMLInputElement).value === "");
    (blank ?? top.current!.querySelector<HTMLElement>("button"))?.focus();
  }, []);

  function report(event: FormEvent) {
    event.preventDefault();
    if (disabled) return;
    if (form.event === "urgent_call") return onReport({ type: "urgent_call" });
    const who = Number(engineer);
    if (form.event === "running_late") {
      return onReport({ type: "running_late", engineer: who, minutes: Number(minutes) });
    }
    const [h, m] = until.split(":").map(Number);
    onReport({
      type: "van_off",
      engineer: who,
      until: back === "yes" ? h * 3600 + m * 60 : null,
    });
  }

  const missing = form.missing.length > 0;
  return (
    <form
      ref={top}
      className="tell check"
      aria-label="Check what was read"
      onSubmit={report}
      onKeyDown={(e) => {
        if (e.key === "Escape") onCancel();
      }}
    >
      <p>
        <q>{text.trim()}</q>{" "}
        {missing ? "Fill in what the message did not say." : "Is this right?"}
      </p>
      <b>{HAPPENED[form.event]}</b>
      {form.event === "urgent_call" ? (
        <span>A sample customer without heating is added to the day.</span>
      ) : (
        <label>
          Engineer
          <select required value={engineer} onChange={(e) => setEngineer(e.target.value)}>
            <option value="" disabled>
              Choose
            </option>
            {day.team.map((member, e) => (
              <option key={member.name} value={e}>
                {member.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {form.event === "running_late" ? (
        <label>
          Minutes late
          <input
            type="number"
            required
            min={5}
            max={240}
            value={minutes}
            onChange={(e) => setMinutes(e.target.value)}
          />
        </label>
      ) : null}
      {form.event === "van_off" ? (
        <label>
          Back today
          <select required value={back} onChange={(e) => setBack(e.target.value)}>
            <option value="" disabled>
              Choose
            </option>
            <option value="no">No</option>
            <option value="yes">Yes, at</option>
          </select>
        </label>
      ) : null}
      {form.event === "van_off" && back === "yes" ? (
        <label>
          Time
          <input
            type="time"
            required
            min={field(day.now + 60)}
            max={field(LAST)}
            value={until}
            onChange={(e) => setUntil(e.target.value)}
          />
        </label>
      ) : null}
      <button className="main" disabled={disabled}>
        Find repairs
      </button>
      <button type="button" onClick={onCancel}>
        Cancel
      </button>
    </form>
  );
}
