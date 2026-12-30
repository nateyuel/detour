import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import applied from "@/desk/fixtures/applied.json";
import replied from "@/desk/fixtures/replied.json";
import type { Day } from "@/live/protocol";

import { customers } from "./customers";
import { Road } from "./Road";

vi.mock("@/map/MapView", () => ({ MapView: () => null }));
vi.mock("@/map/roads", () => ({ useShapes: () => ({}) }));

const done = applied as unknown as Day;
const answered = replied as unknown as Day;

function road(day: Day, engineer = 0) {
  const send = vi.fn();
  render(
    <Road
      day={day}
      engineer={engineer}
      job={null}
      disabled={false}
      onEngineer={vi.fn()}
      onJob={vi.fn()}
      send={send}
    />,
  );
  return send;
}

const phone = (name: RegExp) => screen.getByRole("region", { name });

describe("on the road", () => {
  it("puts customers whose visit changed first", () => {
    const changed = Object.keys(done.told);

    expect(customers(done).slice(0, changed.length).sort()).toEqual(changed.sort());
  });

  it("lets a customer answer their new time", () => {
    const send = road(done);
    const job = customers(done)[0];

    fireEvent.click(screen.getByRole("button", { name: "That works" }));

    expect(send).toHaveBeenCalledWith({ type: "reply", job: Number(job), answer: "works" });
  });

  it("thanks a customer who has answered", () => {
    road(answered);
    fireEvent.change(screen.getByRole("combobox", { name: "Customer" }), {
      target: { value: Object.keys(answered.replies)[0] },
    });

    expect(screen.getByText("Thank you.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "That works" })).not.toBeInTheDocument();
  });

  it("lets an engineer report running late", () => {
    const send = road(done, 1);

    fireEvent.click(
      within(phone(/Sam's phone/)).getByRole("button", { name: /running 30 min late/ }),
    );

    expect(send).toHaveBeenCalledWith({ type: "running_late", engineer: 1, minutes: 30 });
  });

  it("shows a customer nobody else's visit", () => {
    road(done);
    const [mine, theirs] = customers(done);
    const device = phone(new RegExp(`^${done.jobs[mine].name}'s phone`)).querySelector(".phone")!;
    expect(device).toHaveTextContent(done.jobs[mine].kind);
    expect(device).not.toHaveTextContent(done.jobs[theirs].name);
  });
});
