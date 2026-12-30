/** Plays every kind of film in every kind of browser. Porchside and the films have to be there already. */
import { expect, test } from "@playwright/test";
import * as film from "./film";
import { env, signIn } from "./helpers";

for (const [title, converted] of [["Paper Lanterns", false], ["Night Garden", true], ["Old Reel", true]] as const) {
  test(`${title} plays and skips`, async ({ page }, { project }) => {
    const say = (text: string) => console.log(`      ${project.name}, ${title}: ${text}`);
    const streams: string[] = [];
    page.on("request", (request) => {
      const url = new URL(request.url());
      if (url.pathname.endsWith("/convert")) streams.push(Number(url.searchParams.get("start")).toFixed(1));
    });
    await page.addInitScript(() => {
      const counted = window as unknown as { skips: number };
      counted.skips = 0;
      document.addEventListener("seeking", () => counted.skips++, true);
    });
    await page.goto("/");
    await signIn(page, env("OWNER_PASSWORD"));

    // As if someone had stopped at 30 seconds, so that the part before isn't loaded.
    const all: { id: number; title: string }[] = await (await page.request.get("/api/media")).json();
    const { id } = all.find((media) => media.title === title)!;
    await page.request.put(`/api/media/${id}/progress`, { data: { position: 30, duration: 60 } });
    await page.goto("/movies");
    await page.getByRole("link", { name: title }).last().click();
    // Some browsers only start with sound after a tap on the page.
    await page.waitForFunction(() => (document.querySelector("video")?.readyState ?? 0) >= 3, undefined, { timeout: 40_000 });
    const start = page.getByRole("button", { name: "Play", exact: true });
    if (await start.isVisible()) await start.click();
    await film.playing(page);
    const first = await film.moment(page);
    const skips = await page.evaluate(() => (window as unknown as { skips: number }).skips);
    say(`carried on at ${first.toFixed(1)}, after ${skips} skips`);
    expect.soft(skips, "it doesn't skip again and again").toBeLessThan(5);
    expect.soft(Math.abs(first - 31), "it carries on where it stopped").toBeLessThan(2.5);

    for (const to of [41, 12, 47, 45, 3]) {
      await page.getByLabel("Position").fill(String(to));
      await page.waitForTimeout(100);
      await film.playing(page);
      await page.waitForTimeout(900);
      await page.locator("video").evaluate((video: HTMLVideoElement) => video.pause());
      await page.waitForTimeout(250);
      const [real, text] = [await film.moment(page), await film.subtitle(page)];
      say(`skipped to ${to}, screen ${real < 0 ? "has NO PICTURE" : real.toFixed(1)}, subtitle “${text}”, streams from ${streams.join(" ")}`);
      if (!text) say(await film.tracks(page));
      if (real < 0) await page.screenshot({ path: `screenshots/no-picture-${project.name}-${id}-${to}.png` });
      expect.soft(Math.abs(real - to - 0.9), "it skipped to the right moment").toBeLessThan(1.2);
      expect.soft(Math.abs(real - Number(/second ([\d.]+)/.exec(text)?.[1] ?? -100) - 0.25), "the subtitle is right").toBeLessThan(0.7);
      if (to === 41) await page.screenshot({ path: `screenshots/${project.name}-${title.toLowerCase().replace(" ", "-")}.png` });
      await page.keyboard.press("k");
      await film.playing(page);
    }
    if (converted) expect(streams.length, "skipping back needed a new stream").toBeGreaterThan(1);
  });
}
