import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";

import Home from "./page";

it("names the product and says what is not built yet", () => {
  render(<Home />);

  expect(screen.getByRole("heading", { level: 1, name: "Detour" })).toBeInTheDocument();
  expect(screen.getByText("The dispatch desk is not built yet.")).toBeInTheDocument();
});
