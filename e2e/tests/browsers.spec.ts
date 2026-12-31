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
    // The first picture can come a moment after the sound.
    let first = await film.moment(page);
    for (let tries = 0; first < 0 && tries < 20; tries++) {
      await page.waitForTimeout(100);
      first = await film.moment(page);
    }
    const skips = await page.evaluate(() => (window as unknown as { skips: number }).skips);
    say(`carried on at ${first.toFixed(1)}, after ${skips} skips`);
    expect.soft(skips, "it goes straight there").toBe(1);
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

for (const title of ["Paper Lanterns", "Night Garden"]) {
  test(`${title} shows the subtitles that are inside the file`, async ({ page }, { project }) => {
    await page.goto("/");
    await signIn(page, env("OWNER_PASSWORD"));
    const all: { id: number; title: string }[] = await (await page.request.get("/api/media")).json();
    const { id } = all.find((media) => media.title === title)!;
    await page.request.put(`/api/media/${id}/progress`, { data: { position: 20, duration: 60 } });
    await page.goto(`/watch/${id}`);
    await page.waitForFunction(() => (document.querySelector("video")?.readyState ?? 0) >= 3, undefined, { timeout: 40_000 });
    const start = page.getByRole("button", { name: "Play", exact: true });
    if (await start.isVisible()) await start.click();
    await film.playing(page);

    /** How far the subtitle is from the picture, in seconds. */
    const check = async (words: string, late = 0) => {
      await expect.poll(() => film.subtitle(page), { timeout: 20_000 }).toContain(words);
      await page.waitForTimeout(500);
      await page.locator("video").evaluate((video: HTMLVideoElement) => video.pause());
      await page.waitForTimeout(250);
      const [real, text] = [await film.moment(page), await film.subtitle(page)];
      console.log(`      ${project.name}, ${title}: screen ${real.toFixed(1)}, subtitle “${text}”`);
      const said = Number(/second ([\d.]+)/.exec(text)?.[1] ?? -100);
      expect.soft(Math.abs(real - said - 0.25 - late), "the subtitle is right").toBeLessThan(0.7);
      await page.keyboard.press("k");
      await film.playing(page);
    };
    const choose = async (name: string) => {
      const menu = page.getByRole("button", { name: "Subtitles and sound" });
      await page.locator("video").hover();
      await menu.click();
      await page.getByRole("button", { name, exact: true }).click();
      await menu.click();
    };
    await choose("German");
    await check("Im Film");
    for (const to of [45, 8]) {
      await page.getByLabel("Position").fill(String(to));
      await page.waitForTimeout(100);
      await film.playing(page);
      await check("Im Film");
    }
    await page.locator("video").hover();
    await page.getByRole("button", { name: "Subtitles and sound" }).click();
    for (let step = 0; step < 4; step++) await page.getByRole("button", { name: "Show subtitles later" }).click();
    await page.getByRole("button", { name: "Subtitles and sound" }).click();
    await check("Im Film", 1);
    // There is a file with English ones next to the first film too.
    await choose(title === "Night Garden" ? "English (Full)" : "English, inside the film");
    await check("In the film", 1);
    await choose("Off");
    await page.waitForTimeout(500);
    expect(await film.subtitle(page)).toBe("");
  });
}
