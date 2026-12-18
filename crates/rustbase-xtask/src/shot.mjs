// Playwright screenshot runner. Reads its JSON job from stdin.

import { chromium } from "@playwright/test";
import { mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const spec = JSON.parse(readFileSync(0, "utf8"));
mkdirSync(spec.outDir, { recursive: true });

// A real desktop viewport so the screenshots match what a
// dev sees, not Playwright's 1280x720 default cropped
// page.
const browser = await chromium.launch();
const page = await browser.newPage({
  viewport: { width: 1366, height: 900 },
});

let shots = 0;
try {
  // `networkidle` waits out the initial data fetch (tags,
  // today view) so the first screenshot isn't a flash of
  // empty loading state.
  await page.goto(spec.url, { waitUntil: "networkidle" });

  for (const step of spec.steps) {
    if (step.kind === "type") {
      await page.locator(step.selector).first().fill(step.text);
    } else if (step.kind === "click") {
      await page.locator(step.selector).first().click();
    } else if (step.kind === "wait") {
      await page
        .locator(step.selector)
        .first()
        .waitFor({ state: "visible" });
    } else if (step.kind === "key") {
      // Press a single key/character. `?` and other shifted
      // characters are auto-shifted by Playwright when given
      // the character form, so a shortcut overlay opens the
      // same way a user would trigger it.
      await page.keyboard.press(step.key);
    } else if (step.kind === "sleep") {
      await page.waitForTimeout(step.ms);
    } else if (step.kind === "shot") {
      const file = step.label
        ? `${spec.baseName}-${step.label}.png`
        : `${spec.baseName}.png`;
      const path = join(spec.outDir, file);
      await page.screenshot({ path, fullPage: true });
      console.log(`shot: ${path}`);
      shots += 1;
    } else {
      throw new Error(`unknown step kind: ${step.kind}`);
    }
  }
} finally {
  await browser.close();
}

if (shots === 0) {
  console.error("no screenshots were captured");
  process.exit(1);
}
