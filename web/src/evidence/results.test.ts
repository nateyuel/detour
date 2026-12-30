// @vitest-environment node
import { expect, it } from "vitest";

import { evidence } from "../../scripts/evidence.mjs";
import shown from "./evidence.json";

it("shows what the results in the repository say", () => {
  expect(shown, "run: npm run evidence").toEqual(evidence());
});
