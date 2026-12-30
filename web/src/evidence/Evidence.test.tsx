import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";

import { Evidence } from "./Evidence";

it("keeps what the numbers do not show beside each of them", () => {
  render(<Evidence />);

  expect(screen.getAllByRole("heading", { level: 2 })).toHaveLength(4);
  expect(screen.getAllByText("What this does not show")).toHaveLength(4);
});
