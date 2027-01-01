/**
 * Uses Porchside on a phone: Safari in the iPhone simulator, or Chrome in the
 * Android emulator. Porchside, a device and the films have to be there already.
 */
import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import { _android, expect, test, type Page } from "@playwright/test";
import * as film from "./film";
import { env, note } from "./helpers";
import { Safari } from "./safari";

const kind = env("PHONE");
const isPhone = kind === "iphone";
const home = env("PORCHSIDE_ADDRESS");
let page: Page;

test.beforeAll(async () => {
  test.setTimeout(600_000);
  if (isPhone) {
    page = (await Safari.open(env("PHONE_NAME"))) as unknown as Page;
    return;
  }
  const [phone] = await _android.devices();
  phone.setDefaultTimeout(60_000);
  await phone.shell("am force-stop com.android.chrome");
  page = await (await phone.launchBrowser()).newPage();
});

test.afterAll(() => (isPhone && page ? (page as unknown as Safari).close() : page?.close()));

test.afterEach(async ({}, { status, title }) => {
  if (status !== "passed") await look(`failed-${title.toLowerCase().replaceAll(/[^a-z]+/g, "-")}`).catch(() => {});
});

const say = (text: string) => console.log(`      ${kind}: ${text}`);
const button = (name: string) =>
  page.locator(`xpath=//*[self::button or self::a][@aria-label=${JSON.stringify(name)} or normalize-space(.)=${JSON.stringify(name)}]`);
const field = (name: string) => page.locator(`xpath=//label[contains(normalize-space(.), ${JSON.stringify(name)})]//input`);
const shows = (text: string) =>
  expect.poll(() => page.evaluate(() => document.body.innerText), { timeout: 30_000 }).toContain(text);

async function look(name: string) {
  await page.waitForTimeout(1500);
  const file = `screenshots/${kind}-${name}.png`;
  // Playwright's picture only has the page. This one has everything on the screen.
  if (isPhone) await page.screenshot({ path: file });
  else execFileSync("sh", ["-c", `adb exec-out screencap -p > ${file}`]);
  const wider = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  if (wider > 0) note(`${kind} ${name}: scrolls sideways by ${wider}`);
}

/**
 * Goes to the start page, and signs in if that is needed. Not by hand, because
 * the browser would ask whether to save the password, on top of everything.
 */
async function enter() {
  await page.goto(home);
  const text = () => page.evaluate(() => document.body.innerText);
  await expect.poll(text, { timeout: 30_000 }).toMatch(/Welcome back|Garden shed/);
  if ((await text()).includes("Garden shed")) return;
  // Safari's first tip goes away with this.
  await page.locator("h1").click();
  const status = await page.evaluate(async (password) => {
    const body = JSON.stringify({ name: "Alex", password });
    return (await fetch("/api/login", { method: "POST", headers: { "Content-Type": "application/json" }, body })).status;
  }, env("OWNER_PASSWORD"));
  expect(status).toBe(200);
  await page.goto(home);
  await shows("Garden shed");
}

/** Controls hide while a film plays, and come back when the picture is tapped. */
async function control(name: string) {
  if (!isPhone) {
    await page.locator("video").click();
    return await button(name).click();
  }
  for (let tries = 1; ; tries++) {
    await (page as unknown as Safari).locator("video").touch();
    try {
      return await button(name).click();
    } catch (error) {
      // They stay for three seconds, and a busy Mac can need longer for the next tap.
      if (tries === 5) throw error;
    }
  }
}

test("someone looks around", async () => {
  test.setTimeout(240_000);
  await enter();
  say(await page.evaluate(() => `${navigator.userAgent}, ${innerWidth} x ${innerHeight}`));
  for (const [name, path, text] of [
    ["devices", "/", "Attic"], ["device", "/device/1", "Attic"], ["files", "/device/1/files", "porchtest"],
    ["movies", "/movies", "Paper Lanterns"], ["settings", "/settings", "Settings"], ["libraries", "/settings/libraries", "Films"],
  ]) {
    await page.goto(home + path);
    await shows(text);
    await look(name);
  }
});

test("the terminal fits above the keyboard", async () => {
  test.setTimeout(120_000);
  await enter();
  await page.goto(`${home}/device/1/terminal`);
  const rows = () => page.evaluate(() => document.querySelector<HTMLElement>(".xterm-rows")?.innerText ?? "");
  await expect.poll(rows, { timeout: 30_000 }).toMatch(/[$%#]/);
  await page.locator(".xterm").click();
  await page.waitForTimeout(3000);
  // What the keyboard does, to understand it when something goes wrong.
  await page.evaluate(() => {
    const seen: string[] = ((window as unknown as { seen: string[] }).seen = []);
    for (const name of ["keydown", "beforeinput", "input", "compositionstart", "compositionend"]) {
      addEventListener(name, (event) => {
        const { keyCode, inputType, data } = event as KeyboardEvent & InputEvent;
        seen.push(`${name} ${keyCode ?? inputType ?? ""} ${JSON.stringify(data ?? "")}`);
      }, true);
    }
  });
  try {
    if (isPhone) {
      await (page as unknown as Safari).type("seq 3 5");
      await (page as unknown as Safari).type("\n");
    } else {
      execFileSync("adb", ["shell", "input text seq%s3%s5; input keyevent 66"]);
    }
    await expect.poll(rows, { timeout: 20_000 }).toMatch(/^\s*4\s*$/m);
    if (!isPhone) {
      // The same with the keys on the screen: i, d and Enter.
      const [width, height] = execFileSync("adb", ["shell", "wm size"], { encoding: "utf8" }).match(/\d+/g)!.map(Number);
      for (const [x, y] of [[0.749, 0.714], [0.304, 0.782], [0.918, 0.908]]) {
        execFileSync("adb", ["shell", `input tap ${Math.round(x * width)} ${Math.round(y * height)}`]);
        await page.waitForTimeout(600);
      }
      await expect.poll(rows, { timeout: 20_000 }).toMatch(/uid=\d+/);
    }
  } finally {
    say(await page.evaluate(() => (window as unknown as { seen: string[] }).seen.join(", ")));
  }
  await look("terminal");
  const place = await page.evaluate(() => {
    const view = visualViewport!;
    const [bar, keys] = [".bar", ".keys"].map((name) => document.querySelector(name)!.getBoundingClientRect());
    return { above: view.offsetTop - bar.top, below: keys.bottom - view.offsetTop - view.height, covered: innerHeight - view.height };
  });
  say(JSON.stringify(place));
  expect(place.above, "the top is on the screen").toBeLessThan(2);
  expect(place.below, "the row of keys is above the keyboard").toBeLessThan(2);
  if (!isPhone) expect(place.covered, "the keyboard is there").toBeGreaterThan(150);
});

const skip = (to: number) =>
  page.locator('input[aria-label="Position"]').evaluate((slider, to) => {
    (slider as HTMLInputElement).value = String(to);
    slider.dispatchEvent(new Event("input", { bubbles: true }));
    slider.dispatchEvent(new Event("change", { bubbles: true }));
  }, to);

/** Whether the picture and the subtitle belong to the same moment. */
async function check(title: string, to: number, words: string) {
  const video = page.locator("video");
  let apart = 100;
  for (let tries = 1; tries <= 3 && apart >= 0.9; tries++) {
    if (tries > 1) {
      // A Mac that is much too busy shows them at different times, so it gets another chance.
      await video.evaluate((video: HTMLVideoElement) => video.play());
      await skip(to);
      await page.waitForTimeout(200);
      await film.playing(page);
    }
    await expect.poll(() => film.subtitle(page), { timeout: 30_000 }).toContain(words);
    await page.waitForTimeout(900);
    await video.evaluate((video: HTMLVideoElement) => video.pause());
    let [real, text] = [-1, ""];
    for (const end = Date.now() + 4000; apart >= 0.9 && Date.now() < end; ) {
      await page.waitForTimeout(400);
      [real, text] = [await film.moment(page), await film.subtitle(page)];
      apart = Math.abs(real - Number(/second ([\d.]+)/.exec(text)?.[1] ?? -100) - 0.25);
    }
    const clock = await video.evaluate((video: HTMLVideoElement) => video.currentTime);
    say(`${title}: went to ${to}, screen ${real.toFixed(1)}, clock ${clock.toFixed(1)}, subtitle “${text}”`);
    expect.soft(real, "it is a little after the right moment").toBeGreaterThan(to - 0.3);
    expect.soft(real, "it is not too far").toBeLessThan(to + 15);
  }
  expect.soft(apart, "the subtitle is right").toBeLessThan(0.9);
  await video.evaluate((video: HTMLVideoElement) => video.play());
  await film.playing(page);
}

/** Opens a film as if someone had stopped in the middle, and starts it. */
async function open(title: string) {
  await enter();
  const id = await page.evaluate(async (title) => {
    const all: { id: number; title: string }[] = await (await fetch("/api/media")).json();
    const { id } = all.find((media) => media.title === title)!;
    const body = JSON.stringify({ position: 30, duration: 60 });
    await fetch(`/api/media/${id}/progress`, { method: "PUT", headers: { "Content-Type": "application/json" }, body });
    return id;
  }, title);
  await page.goto(`${home}/watch/${id}`);
  await page.waitForFunction(() => (document.querySelector("video")?.readyState ?? 0) >= 2, undefined, { timeout: 60_000 }).catch(() => {});
  const state = await page.locator("video").evaluate((video: HTMLVideoElement) => ({
    ready: video.readyState, paused: video.paused, error: video.error?.message ?? "",
  }));
  say(`${title}: ${JSON.stringify(state)}`);
  if (state.paused) await button("Play").click();
  await film.playing(page);
}

for (const title of ["Paper Lanterns", "Night Garden", "Old Reel"]) {
  test(`${title} plays`, async () => {
    test.setTimeout(240_000);
    const name = title.toLowerCase().replace(" ", "-");
    await open(title);
    await check(title, 30, "This is second");
    for (const to of [45, 8]) {
      await skip(to);
      await page.waitForTimeout(200);
      await film.playing(page);
      await check(title, to, "This is second");
    }
    await look(name);
    if (title === "Old Reel") return;

    await control("Subtitles and sound");
    await look(`${name}-menu`);
    await button("German").click();
    await button("Subtitles and sound").click();
    await skip(20);
    await page.waitForTimeout(200);
    await film.playing(page);
    await check(title, 20, "Im Film");
  });
}

test("a tap that brings the controls back doesn't press them", async () => {
  test.skip(isPhone, "Safari's driver refuses to tap what is hidden");
  test.setTimeout(120_000);
  await open("Night Garden");
  const touch = await page.context().newCDPSession(page);
  const { x, y } = await page.locator('[aria-label="Pause"]').evaluate((element) => {
    const { left, top, width, height } = element.getBoundingClientRect();
    return { x: left + width / 2, y: top + height / 2 };
  });
  const isPaused = () => page.locator("video").evaluate((video: HTMLVideoElement) => video.paused);
  await page.waitForFunction(() => document.querySelector(".room.quiet"), undefined, { timeout: 15_000 });
  await touch.send("Input.synthesizeTapGesture", { x, y });
  await page.waitForTimeout(700);
  expect(await page.locator(".room.quiet").count(), "the controls are back").toBe(0);
  expect(await isPaused(), "the film goes on").toBe(false);
  await touch.send("Input.synthesizeTapGesture", { x, y });
  await expect.poll(isPaused).toBe(true);
});

test("a film fills the whole screen", async () => {
  test.setTimeout(120_000);
  type Native = HTMLVideoElement & { webkitDisplayingFullscreen?: boolean; webkitExitFullscreen?: () => void };
  const isFull = () =>
    page.locator("video").evaluate((video: Native) => !!document.fullscreenElement || !!video.webkitDisplayingFullscreen);
  await open("Night Garden");
  await control("Full screen");
  await expect.poll(isFull, { timeout: 15_000 }).toBe(true);
  await page.waitForTimeout(2500);
  await look("full-screen");
  if (!isPhone) expect.soft(await page.evaluate(() => innerWidth > innerHeight), "the film is turned").toBe(true);
  await page.locator("video").evaluate((video: Native) => {
    if (document.fullscreenElement) void document.exitFullscreen();
    else video.webkitExitFullscreen?.();
  });
  await expect.poll(isFull, { timeout: 15_000 }).toBe(false);
});

test("the screen of a device can be used", async () => {
  test.setTimeout(180_000);
  const file = `/tmp/typed-by-${kind}`;
  await enter();
  await page.goto(`${home}/device/1/screen`);
  await shows("Sign in to Attic");
  await look("screen-sign-in");
  if (isPhone) await field("Name on Attic").fill(env("SCREEN_NAME"));
  // The Mac shares the screen of the account that is signed in on it.
  await field("Password").fill(env(isPhone ? "DEVICE_PASSWORD" : "SCREEN_PASSWORD"));
  await button("Show the screen").click();
  const colours = () => page.evaluate(() => {
    const canvas = document.querySelector("canvas")!;
    if (!canvas.width || getComputedStyle(canvas).visibility === "hidden") return 0;
    const { data } = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
    return new Set(new Uint32Array(data.buffer)).size;
  });
  await expect.poll(colours, { timeout: 60_000 }).toBeGreaterThan(5);
  await look("screen");
  // The window there has to be in use before anyone can type into it.
  if (!isPhone) await page.locator("canvas").click();
  await button("Keyboard").click();
  await page.waitForTimeout(2500);
  if (isPhone) {
    await (page as unknown as Safari).type(`touch ${file}`);
    await (page as unknown as Safari).type("\n");
  } else {
    execFileSync("adb", ["shell", `input text 'touch%s${file}'; input keyevent 66`]);
  }
  await expect.poll(() => existsSync(file), { timeout: 20_000 }).toBe(true);
  await look("screen-keyboard");
});

// The last one, because the question about the password stays on the screen.
test("someone signs in by hand", async () => {
  test.setTimeout(120_000);
  await enter();
  await page.evaluate(() => fetch("/api/logout", { method: "POST" }).then(() => {}));
  await page.goto(home);
  await shows("Welcome back");
  await look("sign-in");
  await field("Name").fill("Alex");
  await field("Password").fill(env("OWNER_PASSWORD"));
  await button("Sign in").click();
  await shows("Garden shed");
});
