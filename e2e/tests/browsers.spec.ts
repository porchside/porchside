/** Plays every kind of film in the other browsers, after standalone.spec.ts has set everything up. */
import { expect, test } from "@playwright/test";
import * as film from "./film";
import { env, signIn } from "./helpers";

for (const title of ["Paper Lanterns", "Night Garden", "Old Reel"]) {
  test(`${title} plays and skips`, async ({ page, browserName }) => {
    await page.goto("/");
    await signIn(page, env("OWNER_PASSWORD"));
    await page.goto("/movies");
    await page.getByRole("link", { name: title }).last().click();
    // Some browsers only start with sound after a tap on the page.
    await page.waitForFunction(() => (document.querySelector("video")?.readyState ?? 0) >= 3, undefined, { timeout: 40_000 });
    const start = page.getByRole("button", { name: "Play", exact: true });
    if (await start.isVisible()) await start.click();
    await film.playing(page);
    for (const to of [41, 12, 47, 45]) {
      await page.getByLabel("Position").fill(String(to));
      await page.waitForTimeout(100);
      await film.playing(page);
      await page.waitForTimeout(900);
      await page.locator("video").evaluate((video: HTMLVideoElement) => video.pause());
      await page.waitForTimeout(250);
      const [real, text] = [await film.moment(page), await film.subtitle(page)];
      console.log(`      ${browserName}, ${title}: skipped to ${to}, screen ${real.toFixed(1)}, subtitle “${text}”`);
      if (!text) console.log(`      ${browserName}, ${title}: ${await film.tracks(page)}`);
      expect.soft(Math.abs(real - to - 0.9), "it skipped to the right moment").toBeLessThan(1.2);
      expect.soft(Math.abs(real - Number(/second ([\d.]+)/.exec(text)?.[1] ?? -100) - 0.25), "the subtitle is right").toBeLessThan(0.7);
      if (to === 41) await page.screenshot({ path: `screenshots/${browserName}-${title.toLowerCase().replace(" ", "-")}.png` });
      await page.keyboard.press("k");
      await film.playing(page);
    }
  });
}
