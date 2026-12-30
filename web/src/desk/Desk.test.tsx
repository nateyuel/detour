import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import type { Day } from "@/live/protocol";

import { Board } from "./Desk";
import onPlan from "./fixtures/on-plan.json";
import proposal from "./fixtures/proposal.json";

// The map needs WebGL, which the test page lacks. Its data is tested in src/map.
vi.mock("@/map/MapView", () => ({ MapView: () => null }));
vi.mock("@/map/roads", () => ({ useShapes: () => ({}) }));

const quiet = onPlan as unknown as Day;
const waiting = proposal as unknown as Day;

function board(day: Day, status: "live" | "lost" = "live") {
  const send = vi.fn(() => true);
  render(<Board day={day} status={status} refusal={null} busy={false} send={send} />);
  return send;
}

const press = (name: string | RegExp) => fireEvent.click(screen.getByRole("button", { name }));

describe("the dispatch desk", () => {
  it("reports what happened to the selected engineer", () => {
    const send = board(quiet);

    press(/^Sam/);
    press("Van broke down");

    expect(send).toHaveBeenCalledWith({ type: "van_off", engineer: 1, until: null });
  });

  it("applies the repair that was chosen", () => {
    const send = board(waiting);
    const ways = screen.getByRole("region", { name: /ways to fix it/ });

    fireEvent.click(within(ways).getAllByRole("button")[1]);
    press(/^Apply and tell/);

    expect(send).toHaveBeenCalledWith({
      type: "apply",
      proposal: waiting.proposal!.id,
      option: 1,
    });
  });

  it("keeps a promised time on request", () => {
    const send = board(waiting);

    press(/^Keep \d/);

    expect(send).toHaveBeenCalledWith({
      type: "pin",
      job: waiting.proposal!.options[0].told[0],
    });
  });

  it("has one tab stop on the board and follows the arrows", () => {
    board(quiet);
    const jobs = () => [...document.querySelectorAll<HTMLButtonElement>(".job")];
    const entry = () => jobs().filter((b) => b.tabIndex === 0);
    expect(entry()).toHaveLength(1);
    const start = entry()[0];

    start.focus();
    fireEvent.keyDown(start, { key: "ArrowRight" });

    expect(document.activeElement).not.toBe(start);
    expect(entry()).toEqual([document.activeElement]);
  });

  it("will not move the clock while a repair is waiting", () => {
    const send = board(waiting);

    press("Run clock");

    expect(screen.getByRole("alert")).toHaveTextContent("The clock waits");
    expect(send).not.toHaveBeenCalled();
  });

  it("takes no changes while disconnected", () => {
    board(quiet, "lost");

    expect(screen.getByRole("alert")).toHaveTextContent("Reconnecting");
    expect(screen.getByRole("button", { name: "Urgent call comes in" })).toBeDisabled();
  });

  it("does not start the clock again after a repair", () => {
    vi.useFakeTimers();
    const send = vi.fn(() => true);
    const props = { status: "live", refusal: null, busy: false, send } as const;
    const { rerender } = render(<Board day={quiet} {...props} />);
    press("Run clock");
    vi.advanceTimersByTime(1000);
    expect(send).toHaveBeenCalledTimes(1);

    rerender(<Board day={waiting} {...props} />);
    rerender(<Board day={quiet} {...props} />);
    vi.advanceTimersByTime(5000);

    expect(send).toHaveBeenCalledTimes(1);
    vi.useRealTimers();
  });

  it("keeps a pinned visit open when the repair is worked out again", () => {
    const send = vi.fn(() => true);
    const props = { status: "live", refusal: null, busy: false, send } as const;
    const { rerender } = render(<Board day={waiting} {...props} />);
    const last = String(waiting.proposal!.options[0].told.at(-1));
    const name = waiting.jobs[last].name;
    const row = () => screen.getByRole("button", { name: new RegExp(`^${name}\\d`) });
    fireEvent.click(row());
    press(new RegExp(`^Keep .* for ${name}`));

    const again = { ...waiting.proposal!, id: 99, pins: [Number(last)] };
    rerender(<Board day={{ ...waiting, proposal: again }} {...props} />);

    expect(row()).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("button", { name: /^Keeping/ })).toBeInTheDocument();
  });
});
