// @vitest-environment node
//
// Every screen in a real Chrome, on a running stack:
//   DETOUR_WEB=http://localhost:3200 npm test

import { AxeBuilder } from "@axe-core/playwright";
import { chromium, type Browser, type Page } from "playwright-core";
import { afterAll, beforeAll, describe, expect, it } from "vitest";

const WEB = process.env.DETOUR_WEB;
const SCREENS = [
  { scheme: "light", width: 1440, height: 900 },
  { scheme: "dark", width: 1440, height: 900 },
  { scheme: "light", width: 390, height: 844 },
  { scheme: "dark", width: 320, height: 640 },
] as const;

/** Nothing an accessibility checker objects to, and nothing off the side. */
async function sound(page: Page, where: string) {
  const { violations } = await new AxeBuilder({ page }).analyze();
  const found = violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(", ")}`);
  expect(found, where).toEqual([]);
  const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  expect(over, `${where} is wider than the screen`).toBeLessThanOrEqual(0);
}

describe.skipIf(!WEB)("in a real browser", () => {
  let browser: Browser;
  beforeAll(async () => {
    browser = await chromium.launch({ channel: "chrome" });
  }, 30_000);
  afterAll(() => browser?.close());

  async function open(size: (typeof SCREENS)[number]) {
    const context = await browser.newContext({
      colorScheme: size.scheme,
      viewport: { width: size.width, height: size.height },
      reducedMotion: "reduce",
    });
    return context.newPage();
  }

  it.each(SCREENS)("$scheme at $width by $height", { timeout: 60_000 }, async (size) => {
    const page = await open(size);
    const button = (name: string | RegExp) => page.getByRole("button", { name });
    await page.goto(WEB!);
    await button("Van broke down").waitFor();
    await sound(page, "the day");
    const moving = await page.evaluate(() =>
      [...document.querySelectorAll("body *")]
        .filter((e) => !/^(0s(, )?)+$/.test(getComputedStyle(e).transitionDuration))
        .map((e) => e.className),
    );
    expect(moving, "asked for less motion").toEqual([]);

    await button("Van broke down").click();
    await button(/^Apply/).waitFor();
    await sound(page, "the repair");
    if (size.width < 600) {
      const bar = await page.locator(".bar").boundingBox();
      expect(bar!.height, "the top bar").toBeLessThan(200);
      await page.getByRole("button", { name: /^Tell \d/ }).last().scrollIntoViewIfNeeded();
      const apply = await button(/^Apply/).boundingBox();
      expect(apply!.y + apply!.height, "Apply is in reach").toBeLessThanOrEqual(size.height);
    }

    await button(/^Apply/).click();
    await button("Undo").waitFor();
    await button(/on the road|^road/i).click();
    await page.getByLabel("Customer", { exact: true }).waitFor();
    await sound(page, "the phones");

    await page.goto(`${WEB}/evidence`);
    await sound(page, "the evidence");
    await page.context().close();
  });

  it("comes back from the evidence to the same day", { timeout: 60_000 }, async () => {
    const page = await open(SCREENS[0]);
    await page.goto(WEB!);
    await page.getByRole("button", { name: "Van broke down" }).waitFor();
    const day = page.url();
    expect(day).toContain("?day=");

    await page.getByRole("link", { name: "How well it does" }).click();
    await page.getByRole("link", { name: "Detour", exact: true }).click();
    await page.getByRole("button", { name: "Van broke down" }).waitFor();

    expect(page.url()).toBe(day);
    await page.context().close();
  });

  it("says when the connection is gone, and carries on by itself", { timeout: 60_000 }, async () => {
    const page = await open(SCREENS[2]);
    await page.goto(WEB!);
    const report = page.getByRole("button", { name: "Van broke down" });
    await report.waitFor();

    await page.context().setOffline(true);
    await page.getByText("Connection lost. Reconnecting.").waitFor();
    expect(await report.isDisabled()).toBe(true);

    await page.context().setOffline(false);
    await report.click();
    await page.getByRole("button", { name: /^Apply/ }).waitFor();
    await page.context().close();
  });
});
