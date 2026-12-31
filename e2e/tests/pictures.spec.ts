/**
 * Takes the pictures and records the demo for the README. demo-server.sh has to
 * have run. This isn't a test: someone has to look at what comes out.
 */
import { type ChildProcess, spawn } from "node:child_process";
import { mkdirSync, readFileSync } from "node:fs";
import { chromium, expect, test, type Browser, type BrowserContext, type BrowserContextOptions, type Locator, type Page } from "@playwright/test";
import * as film from "./film";
import { env } from "./helpers";

const home = env("PORCHSIDE_ADDRESS");
const size = { width: 1280, height: 800 };
mkdirSync("pictures", { recursive: true });
test.setTimeout(180_000);

const opened: BrowserContext[] = [];
async function visit(browser: Browser, options: BrowserContextOptions) {
  const context = await browser.newContext(options);
  opened.push(context);
  await context.request.post(`${home}/api/login`, { data: { name: "Maya", password: env("OWNER_PASSWORD") } });
  // The film has been watched since the last time.
  const all: { id: number; title: string }[] = await (await context.request.get(`${home}/api/media`)).json();
  const { id } = all.find((media) => media.title === "Sintel")!;
  await context.request.put(`${home}/api/media/${id}/progress`, { data: { position: Number(env("SINTEL_START")), duration: 52 } });
  return await context.newPage();
}
// A film would go on playing in a page that stays open.
test.afterEach(async () => {
  for (const context of opened.splice(0)) await context.close().catch(() => {});
});

const card = (page: Page, name: string) => page.getByRole("listitem").filter({ hasText: name });
const entry = (page: Page, name: string) => page.getByRole("button", { name: new RegExp(`^${name}`) });
const watch = (page: Page, title: string) => page.getByRole("link", { name: title }).first();

async function still(page: Page, name: string, { mouse = false } = {}) {
  // So that nothing looks chosen.
  if (!mouse) await page.mouse.move(2, 300);
  await page.evaluate(() => document.fonts.ready);
  await page.waitForFunction(() => [...document.images].every((image) => image.complete || image.loading === "lazy"));
  await page.waitForTimeout(800);
  await page.screenshot({ path: `pictures/${name}.png` });
}

async function terminal(page: Page, commands: string[]) {
  await page.goto(`${home}/device/1/terminal`);
  await expect(page.locator(".xterm-rows")).toContainText("$");
  for (const command of commands) {
    await page.keyboard.type(`${command}\n`);
    await page.waitForTimeout(700);
  }
}

/** The desktop from desktop.sh. */
async function openScreen(page: Page) {
  await page.getByLabel("Password").fill(env("DEVICE_PASSWORD"));
  await page.getByRole("button", { name: "Show the screen" }).click();
  await expect(page.getByLabel("The screen of Attic server")).toBeVisible();
}

async function play(page: Page) {
  await page.goto(`${home}/movies`);
  await watch(page, "Sintel").click();
  await film.playing(page);
  await page.waitForTimeout(1500);
}

for (const colorScheme of ["light", "dark"] as const) {
  test(`pictures of a computer, ${colorScheme}`, async ({ browser }) => {
    const page = await visit(browser, { viewport: size, deviceScaleFactor: 2, colorScheme });
    await page.goto(home);
    await expect(page.getByText("5 of 6 on")).toBeVisible();
    await still(page, `devices-${colorScheme}`);
    await page.goto(`${home}/device/1/files`);
    await entry(page, "Photos").click();
    await entry(page, "Summer").click();
    await expect(entry(page, "IMG_2041")).toBeVisible();
    await page.waitForTimeout(3000);
    await still(page, `files-${colorScheme}`);
    await page.goto(`${home}/movies`);
    await expect(watch(page, "Big Buck Bunny")).toBeVisible();
    await page.waitForTimeout(1500);
    await still(page, `movies-${colorScheme}`);
    await page.goto(`${home}/device/1`);
    await page.getByRole("button", { name: "Who can use it" }).click();
    await expect(page.getByRole("heading", { name: "Sam" })).toBeVisible();
    await still(page, `people-${colorScheme}`);
    if (colorScheme === "dark") return;
    await terminal(page, ["ls Photos/Summer", "htop -u maya"]);
    await page.waitForTimeout(3000);
    await still(page, "terminal");
    await page.goto(`${home}/device/1/screen`);
    await openScreen(page);
    await page.waitForTimeout(3000);
    await still(page, "screen");
    await play(page);
    await page.mouse.move(640, 500);
    await page.mouse.move(640, 520);
    await still(page, "player", { mouse: true });
  });
}

test("pictures of a phone", async ({ browser }) => {
  const page = await visit(browser, { viewport: { width: 390, height: 844 }, deviceScaleFactor: 3, isMobile: true, hasTouch: true, colorScheme: "light" });
  await page.goto(home);
  await expect(page.getByText("5 of 6 on")).toBeVisible();
  await still(page, "phone-devices");
  await page.goto(`${home}/device/1/files`);
  await entry(page, "Photos").click();
  await entry(page, "Summer").click();
  await page.waitForTimeout(3000);
  await still(page, "phone-files");
  await page.goto(`${home}/movies`);
  await page.waitForTimeout(1500);
  await still(page, "phone-movies");
  await terminal(page, ["ls", "du -sh Photos Movies", "df -h /", "uptime -p"]);
  await still(page, "phone-terminal");
  await page.goto(`${home}/device/1/screen`);
  await openScreen(page);
  await page.waitForTimeout(3000);
  await still(page, "phone-screen");
});

test("the pictures get round corners, and the phones stand side by side", async ({ browser }) => {
  const image = (name: string) => `data:image/png;base64,${readFileSync(`pictures/${name}.png`).toString("base64")}`;
  const page = await (await browser.newContext({ viewport: { width: 1640, height: 1100 }, deviceScaleFactor: 1 })).newPage();
  for (const name of ["devices-light", "devices-dark", "files-light", "files-dark", "movies-light", "movies-dark", "people-light", "people-dark", "terminal", "player", "screen"]) {
    await page.setContent(`<body style="margin:0;background:none"><img id="all" src="${image(name)}"
      style="display:block;width:1600px;box-sizing:border-box;border-radius:22px;border:2px solid rgb(128 128 128 / 0.35)">`);
    await page.locator("#all").screenshot({ path: `pictures/done-${name}.png`, omitBackground: true });
  }
  const phones = ["phone-devices", "phone-files", "phone-movies", "phone-terminal"];
  await page.setContent(`<body style="margin:0;background:none"><div id="all" style="display:flex;gap:36px;width:max-content">${phones.map((name) => `
    <img src="${image(name)}" style="display:block;width:370px;box-sizing:border-box;border-radius:44px;border:9px solid #1c2623">`).join("")}</div>`);
  await page.locator("#all").screenshot({ path: "pictures/done-phones.png", omitBackground: true });
});

/** An arrow that shows where the mouse is, because the real one isn't recorded. */
function arrow() {
  addEventListener("DOMContentLoaded", () => {
    const pointer = document.createElement("div");
    pointer.popover = "manual";
    pointer.style.cssText = "position:fixed;inset:0 auto auto 0;margin:0;padding:0;border:0;background:none;overflow:visible;pointer-events:none;width:26px;height:26px;translate:-99px -99px";
    pointer.innerHTML = `<svg viewBox="0 0 26 26" width="26" height="26"><path d="M3 2v19l5-4.6 3.3 7.3 3.6-1.6-3.2-7.1H19z" fill="#111" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/></svg>`;
    document.documentElement.append(pointer);
    // Whatever opened last is on top, so it opens again after dialogs did.
    const top = () => {
      if (pointer.matches(":popover-open")) pointer.hidePopover();
      pointer.showPopover();
    };
    top();
    // The browser's own little labels would show in the wrong place.
    addEventListener("mouseover", ({ target }) => (target as Element).closest?.("[title]")?.removeAttribute("title"), true);
    addEventListener("mousemove", ({ clientX, clientY }) => (pointer.style.translate = `${clientX - 3}px ${clientY - 2}px`), true);
    addEventListener("mousedown", () => {
      pointer.animate([{ scale: "1" }, { scale: "0.75" }, { scale: "1" }], 220);
      for (const wait of [30, 150, 400]) setTimeout(top, wait);
    }, true);
  });
}

test("the demo", async () => {
  const browser = await chromium.launch({
    channel: "chrome", headless: false, ignoreDefaultArgs: ["--enable-automation"],
    args: ["--window-position=0,0", "--window-size=1280,920", "--hide-scrollbars", "--autoplay-policy=no-user-gesture-required", "--mute-audio"],
  });
  const page = await visit(browser, { viewport: null, colorScheme: "light" });
  await page.addInitScript(arrow);
  let at = { x: 640, y: 560 };
  const glide = async (to: Locator, milliseconds = 650) => {
    await to.scrollIntoViewIfNeeded();
    const box = (await to.boundingBox())!;
    const [from, goal] = [at, { x: box.x + box.width / 2, y: box.y + box.height / 2 }];
    for (let start = Date.now(), part = 0; part < 1; ) {
      part = Math.min(1, (Date.now() - start) / milliseconds);
      const eased = part * part * (3 - 2 * part);
      at = { x: from.x + (goal.x - from.x) * eased, y: from.y + (goal.y - from.y) * eased };
      await page.mouse.move(at.x, at.y);
      await page.waitForTimeout(8);
    }
  };
  const click = async (to: Locator) => {
    await expect(to).toBeVisible();
    await glide(to);
    await page.waitForTimeout(160);
    await page.mouse.down();
    await page.waitForTimeout(60);
    await page.mouse.up();
  };
  const tab = (name: string) => page.getByRole("navigation", { name: "Main" }).getByRole("link", { name });

  // Everything is loaded once before, so that nobody waits in the demo.
  await page.goto(`${home}/movies`);
  await page.waitForTimeout(2000);
  await page.goto(home);
  await expect(page.getByText("5 of 6 on")).toBeVisible();
  await page.mouse.move(at.x, at.y);
  await page.waitForTimeout(1000);

  const inside = await page.evaluate(() => ({ x: screenX + (outerWidth - innerWidth) / 2, y: screenY + outerHeight - innerHeight, width: innerWidth, height: innerHeight }));
  console.log(`      ${JSON.stringify(inside)}`);
  // The page is a little shorter than the window, so that the addresses Chrome shows at the bottom aren't in the video.
  const chrome = await page.context().newCDPSession(page);
  await chrome.send("Emulation.setDeviceMetricsOverride", { ...size, deviceScaleFactor: 0, mobile: false });
  await page.waitForTimeout(500);
  const recorder: ChildProcess = spawn("ffmpeg", [
    "-loglevel", "error", "-y", "-f", "x11grab", "-draw_mouse", "0", "-framerate", "30", "-video_size", `${size.width}x${size.height}`,
    "-i", `${env("DISPLAY")}+${Math.round(inside.x)},${Math.round(inside.y)}`, "-c:v", "libx264", "-preset", "ultrafast", "-crf", "8", "pictures/raw.mkv",
  ], { stdio: ["pipe", "inherit", "inherit"] });
  const saved = new Promise((resolve) => recorder.on("exit", resolve));
  await page.waitForTimeout(900);

  await glide(card(page, "Studio PC"));
  await page.waitForTimeout(350);
  await click(card(page, "Attic server").getByRole("link", { name: "Files" }));
  await page.waitForTimeout(700);
  await click(entry(page, "Photos"));
  await page.waitForTimeout(500);
  await click(entry(page, "Summer"));
  await page.waitForTimeout(1300);
  await click(entry(page, "IMG_2042"));
  await page.waitForTimeout(1700);
  await click(page.getByRole("button", { name: "Close" }));
  await page.waitForTimeout(400);
  await click(tab("Movies"));
  await page.waitForTimeout(1500);
  await click(watch(page, "Sintel"));
  await film.playing(page);
  await page.waitForTimeout(5500);
  await click(page.getByRole("link", { name: "Back to movies" }));
  await page.waitForTimeout(500);
  await click(tab("Devices"));
  await page.waitForTimeout(400);
  await click(card(page, "Attic server").getByRole("link", { name: "Terminal" }));
  await expect(page.locator(".xterm-rows")).toContainText("$");
  await page.waitForTimeout(500);
  for (const [command, wait] of [["ls Photos/Summer", 1300], ["htop -u maya", 3200]] as const) {
    await page.keyboard.type(command, { delay: 70 });
    await page.waitForTimeout(250);
    await page.keyboard.press("Enter");
    await page.waitForTimeout(wait);
  }
  await click(page.getByRole("link", { name: "Back to Attic server" }));
  await click(page.getByRole("link", { name: /^Screen/ }));
  await click(page.getByLabel("Password"));
  await page.keyboard.type(env("DEVICE_PASSWORD"), { delay: 25 });
  await page.waitForTimeout(200);
  await click(page.getByRole("button", { name: "Show the screen" }));
  const screen = page.getByLabel("The screen of Attic server");
  await expect(screen).toBeVisible();
  await page.waitForTimeout(1500);
  // Writes into the text that is open there.
  await click(screen);
  await page.keyboard.press("Control+End");
  await page.keyboard.type("Written from the sofa.", { delay: 70 });
  await page.waitForTimeout(1500);
  recorder.stdin!.write("q");
  await saved;
  await browser.close();
});
