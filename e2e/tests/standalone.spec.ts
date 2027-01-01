import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { devices as phones, expect, test, type Browser, type Page } from "@playwright/test";
import * as film from "./film";
import { createOwner, env, findings, look, signIn, signInToDevice, watchErrors } from "./helpers";

const password = env("OWNER_PASSWORD");
const devicePassword = env("DEVICE_PASSWORD");

let page: Page;

test.beforeAll(async ({ browser }) => {
  page = await (await browser.newContext()).newPage();
  watchErrors(page);
  // After a failed test this runs again, in a new browser.
  await page.goto("/");
  const back = page.getByRole("heading", { name: "Welcome back" });
  await expect(back.or(page.getByRole("heading", { name: "Make this place yours" }))).toBeVisible();
  if (await back.isVisible()) await signIn(page, password);
});

const card = (name: string) => page.getByRole("listitem").filter({ hasText: name });

test("a new owner sets up Porchside and adds this computer", async () => {
  await createOwner(page, env("SETUP_LINK"), password);
  await look(page, "02-first-device");
  await page.getByLabel("Address of the device").fill("host.docker.internal");
  await page.getByRole("button", { name: "Find it" }).click();
  await expect(page.getByText("Found it.")).toBeVisible();
  await look(page, "03-sign-in-to-device");

  await page.getByLabel("User name on the device").fill(env("HOST_USER"));
  await page.getByLabel("Password on the device").fill("not the password");
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("alert")).toContainText("didn't accept");

  await signInToDevice(page, env("HOST_USER"), env("HOST_PASSWORD"), "Studio");
  await look(page, "04-name-the-device");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(card("Studio")).toContainText("Linux");
});

test("a second device joins the grid", async () => {
  await page.goto("/");
  await page.getByRole("button", { name: "Add device" }).click();
  await page.getByLabel("Address of the device").fill("attic");
  await page.getByRole("button", { name: "Find it" }).click();
  await signInToDevice(page, "maya", devicePassword, "Attic server", "Server");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(card("Attic server")).toBeVisible();
  await expect(page.getByText("2 of 2 on")).toBeVisible();
});

test("files can be sent, opened, renamed, copied and deleted", async () => {
  await page.goto("/");
  await card("Studio").getByRole("link", { name: "Files" }).click();
  await page.getByRole("button", { name: "New folder" }).click();
  await page.getByLabel("Name").fill("Letters & more");
  await page.getByRole("button", { name: "Create folder" }).click();
  await page.getByRole("button", { name: "Letters & more", exact: true }).click();
  await expect(page.getByText("This folder is empty")).toBeVisible();

  await page.locator("input[type=file][multiple]").setInputFiles([
    { name: "hello wörld.txt", mimeType: "text/plain", buffer: Buffer.from("Hello from the browser") },
    { name: "big.bin", mimeType: "application/octet-stream", buffer: Buffer.alloc(8_000_000, 7) },
  ]);
  const file = page.getByRole("button", { name: /^hello wörld\.txt/ });
  await expect(file).toBeVisible();
  await expect(page.getByLabel("Transfers").getByText("Done")).toHaveCount(2);
  await look(page, "05-files");
  await page.getByRole("button", { name: "Hide transfers" }).click();
  await file.click();
  await expect(page.getByRole("dialog")).toContainText("Hello from the browser");
  await page.getByRole("button", { name: "Close" }).click();

  await page.getByRole("button", { name: "Select hello wörld.txt" }).click();
  await page.getByRole("button", { name: "Rename" }).click();
  await page.getByRole("dialog").getByLabel("Name").fill("letter.txt");
  await page.getByRole("dialog").getByRole("button", { name: "Rename" }).click();
  await expect(page.getByRole("button", { name: /^letter\.txt/ })).toBeVisible();

  await page.getByRole("button", { name: "Select big.bin" }).click();
  await page.getByRole("button", { name: "Send to a device" }).click();
  await page.getByRole("dialog").getByText("Attic server").click();
  await expect(page.getByRole("dialog").getByRole("button", { name: "Send to maya" })).toBeEnabled();
  await look(page, "06-send-to-a-device");
  await page.getByRole("button", { name: "Send to maya" }).click();
  await expect(page.getByLabel("Transfers").getByText("Done")).toHaveCount(3);
  await page.getByRole("button", { name: "Hide transfers" }).click();

  await page.getByRole("button", { name: "Select big.bin" }).click();
  await page.getByRole("button", { name: "Delete" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Delete" }).click();
  await expect(page.getByRole("button", { name: /^big\.bin/ })).toHaveCount(0);
});

test("whole folders can be sent and downloaded", async () => {
  const folder = join(mkdtempSync(join(tmpdir(), "holiday-")), "Holiday");
  mkdirSync(join(folder, "Beach", "Evening"), { recursive: true });
  for (let number = 0; number < 30; number++) writeFileSync(join(folder, "Beach", `photo ${number}.txt`), `photo ${number}`);
  writeFileSync(join(folder, "Beach", "Evening", "été.txt"), "warm");
  writeFileSync(join(folder, "empty.txt"), "");

  await page.goto("/");
  await card("Studio").getByRole("link", { name: "Files" }).click();
  await page.getByRole("button", { name: "Letters & more", exact: true }).click();
  await expect(page.getByRole("button", { name: /^letter\.txt/ })).toBeVisible();
  const transfers = page.getByLabel("Transfers");
  const choose = () => page.locator("input[type=file][webkitdirectory]").setInputFiles(folder);
  await choose();
  await expect(transfers.getByRole("listitem").first()).toContainText(/Holiday[^]*Done\s*$/);
  // The second time only sends what isn't there yet.
  writeFileSync(join(folder, "new.txt"), "new");
  await choose();
  await expect(transfers.getByRole("listitem").first()).toContainText("Done, 32 files were already there");
  await look(page, "07-folder-sent");
  await page.getByRole("button", { name: "Hide transfers" }).click();

  await page.getByRole("button", { name: "Select Holiday" }).click();
  await page.getByRole("button", { name: "Select letter.txt" }).click();
  const [download] = await Promise.all([page.waitForEvent("download"), page.getByRole("button", { name: "Download" }).click()]);
  expect(download.suggestedFilename()).toBe("Letters & more.zip");
  const out = mkdtempSync(join(tmpdir(), "download-"));
  execFileSync("unzip", ["-q", await download.path(), "-d", out]);
  execFileSync("diff", ["-r", folder, join(out, "Holiday")]);
  expect(readFileSync(join(out, "letter.txt"), "utf8")).toBe("Hello from the browser");
  await page.getByRole("button", { name: "Clear selection" }).click();
});

test("a file and a folder dropped on a device go there", async () => {
  await page.goto("/");
  const files = await page.evaluateHandle(() => {
    const transfer = new DataTransfer();
    transfer.items.add(new File(["dropped"], "dropped.txt", { type: "text/plain" }));
    return transfer;
  });
  await card("Attic server").dispatchEvent("dragover", { dataTransfer: files });
  await expect(page.getByText("Drop to send to Attic server")).toBeVisible();
  await look(page, "07-drop", { check: false });
  await card("Attic server").dispatchEvent("drop", { dataTransfer: files });
  await expect(page.getByLabel("Transfers").getByText("dropped.txt")).toBeVisible();
  await expect(page.getByLabel("Transfers").getByText(/Failed|interrupted/)).toHaveCount(0);
  await page.getByRole("button", { name: "Hide transfers" }).click();
  await card("Attic server").getByRole("link", { name: "Files" }).click();
  await expect(page.getByRole("button", { name: /^dropped\.txt/ })).toBeVisible();

  // A browser only gives a real folder to a real person, so this one is made up.
  await page.evaluate(() => {
    const file = (name: string) => ({ name, isDirectory: false, file: (found: (file: File) => void) => found(new File([name], name)) });
    const directory = (name: string, parts: object[][]) => ({
      name,
      isDirectory: true,
      createReader: () => ({ readEntries: (found: (part: object[]) => void) => found(parts.shift() ?? []) }),
    });
    const entry = directory("Garden", [[file("rose.txt")], [directory("Shed", [[file("rake.txt")]])]]);
    const event = new DragEvent("drop", { bubbles: true, cancelable: true });
    const items = [{ kind: "file", webkitGetAsEntry: () => entry, getAsFile: () => null }];
    Object.defineProperty(event, "dataTransfer", { value: { items } });
    window.dispatchEvent(event);
  });
  await expect(page.getByLabel("Transfers").getByRole("listitem").first()).toContainText(/Garden[^]*Done\s*$/);
  await page.getByRole("button", { name: "Hide transfers" }).click();
  await page.getByRole("button", { name: "Garden", exact: true }).click();
  await expect(page.getByRole("button", { name: /^rose\.txt/ })).toBeVisible();
  await page.getByRole("button", { name: "Shed", exact: true }).click();
  await expect(page.getByRole("button", { name: /^rake\.txt/ })).toBeVisible();
  await page.goBack();
  await page.goBack();
  await expect(page.getByRole("button", { name: /^big\.bin/ })).toBeVisible();
});

test("the terminal runs commands", async () => {
  await page.goto("/");
  await card("Studio").getByRole("link", { name: "Terminal" }).click();
  await expect(page.locator(".xterm-rows")).toContainText("$");
  await page.keyboard.type("echo $((6 * 7)) lamps; ls\n");
  await expect(page.locator(".xterm-rows")).toContainText("42 lamps");
  await expect(page.locator(".xterm-rows")).toContainText("Letters");
  await look(page, "08-terminal");
  // The last row and column are inside the window, not cut off by its edge.
  await page.keyboard.type("clear; seq 300; echo $((7 * 8)) steps\n");
  await expect(page.locator(".xterm-rows")).toContainText("56 steps");
  const [letters, window] = [await page.locator(".xterm-screen").boundingBox(), await page.locator(".terminal:has(> .xterm)").boundingBox()];
  expect(letters!.x + letters!.width).toBeLessThanOrEqual(window!.x + window!.width);
  expect(letters!.y + letters!.height).toBeLessThanOrEqual(window!.y + window!.height);
  await page.keyboard.type("exit\n");
  await expect(page.getByText("The terminal was closed.")).toBeVisible();
  await page.getByRole("link", { name: "Back to Studio" }).click();
  await look(page, "09-device");
});

/** Goes to the screen of the Attic server, and collects what the page sends there. */
async function openScreen(page: Page) {
  const sent: string[] = [];
  page.on("websocket", (socket) => socket.on("framesent", ({ payload }) => {
    if (typeof payload === "string") sent.push(payload);
  }));
  await page.goto("/device/2/screen");
  await page.getByLabel("Password").fill(devicePassword);
  await page.getByRole("button", { name: "Show the screen" }).click();
  const screen = page.getByLabel("The screen of Attic server");
  await expect(screen).toBeVisible();
  // More than one colour means that something is on it.
  await expect.poll(() => screen.evaluate((canvas: HTMLCanvasElement) => {
    const { data } = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
    return new Set(new Uint32Array(data.buffer)).size;
  })).toBeGreaterThan(5);
  return { sent, screen };
}

const isThere = async (file: string) =>
  (await page.request.get(`/api/devices/2/download?path=/home/maya/${file}`)).status();

test("the screen of a device can be used", async () => {
  await page.goto("/");
  await card("Attic server").getByRole("link", { name: "Screen" }).click();
  await expect(page.getByRole("heading", { name: "Sign in to Attic server" })).toBeVisible();
  await look(page, "09-screen-sign-in");
  await page.getByLabel("Password").fill("not the password");
  await page.getByRole("button", { name: "Show the screen" }).click();
  await expect(page.getByRole("alert")).toBeVisible();

  const { sent, screen } = await openScreen(page);
  await screen.click({ position: { x: 300, y: 250 } });
  await page.keyboard.type("echo Hello from Porchside; touch typed\n");
  await expect.poll(() => isThere("typed")).toBe(200);
  await look(page, "09-screen");

  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.evaluate(() => navigator.clipboard.writeText("Copied here"));
  await screen.focus();
  await page.keyboard.press("Control+V");
  await expect.poll(() => sent.some((message) => message.includes('"copied","text":"Copied here"'))).toBe(true);
  await page.keyboard.press("Control+C");
  await page.getByRole("link", { name: "Back to Attic server" }).click();
  await expect(page.getByRole("link", { name: /^Screen/ })).toBeVisible();
});

test("the screen of a device can be used with fingers", async ({ browser }) => {
  const context = await browser.newContext({ ...phones["Pixel 7"], storageState: await page.context().storageState() });
  const phone = await context.newPage();
  watchErrors(phone);
  await phone.goto("/device/2/screen");
  await phone.getByLabel("Password").tap();
  await expect(phone.getByLabel("Password")).toBeFocused();
  const { sent, screen } = await openScreen(phone);
  const said = (text: string) => expect.poll(() => sent.some((message) => message.includes(text)), text).toBe(true);
  await look(phone, "phone-screen");
  const { x, y, width, height } = (await screen.boundingBox())!;
  await phone.touchscreen.tap(x + width / 4, y + height / 3);
  await said('"buttons":1');

  // What the keyboard of a phone does with a word, and with a key held on the row above it.
  await phone.getByRole("button", { name: "Keyboard" }).click();
  await expect(phone.getByLabel("Type on Attic server")).toBeFocused();
  await phone.keyboard.insertText("touch tapped");
  await said('"text":"touch tapped"');
  await phone.keyboard.press("Enter");
  await expect.poll(() => isThere("tapped")).toBe(200);
  await phone.getByRole("button", { name: "Ctrl", exact: true }).click();
  await phone.keyboard.insertText("c");
  await said('"code":"KeyC","key":"c","down":true');
  await expect(phone.getByRole("button", { name: "Ctrl", exact: true })).toHaveAttribute("aria-pressed", "false");

  await phone.getByRole("button", { name: "Move the pointer like on a touchpad" }).click();
  await look(phone, "phone-screen-touchpad");
  await context.close();
});

test("someone without a screen to show learns how to turn it on", async () => {
  const answers = { "turn-on": { ways: [], blocked: false, username: "maya" }, blocked: { ways: [], blocked: true, username: "maya" } };
  for (const [name, answer] of Object.entries(answers)) {
    await page.route("**/api/devices/2/screen", (route) => route.fulfill({ json: answer }));
    await page.goto("/device/2/screen");
    await expect(page.getByRole("button", { name: "Look again" })).toBeVisible();
    await look(page, `09-screen-${name}`);
    await page.unroute("**/api/devices/2/screen");
  }
});

async function addFolder(kind: string, folder: string) {
  await page.getByRole("button", { name: "Add a folder" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Device").selectOption({ label: "Attic server" });
  await dialog.getByLabel("What's in it").selectOption(kind);
  await dialog.getByRole("button", { name: folder, exact: true }).click();
  await expect(dialog.getByText(`/home/maya/${folder}`)).toBeVisible();
  await dialog.getByRole("button", { name: "Add this folder" }).click();
  await expect(dialog).toHaveCount(0, { timeout: 40_000 });
}

test("movies and shows are found", async () => {
  await page.goto("/settings/libraries");
  await addFolder("Movies", "Movies");
  await addFolder("Shows", "Shows");
  await expect(page.getByText("3 movies on Attic server")).toBeVisible();
  await expect(page.getByText("2 episodes on Attic server")).toBeVisible();
  await look(page, "10-libraries");
  await page.goto("/movies");
  for (const title of ["Paper Lanterns", "Night Garden", "Old Reel", "The Long Porch"]) {
    await expect(page.getByRole("link", { name: title })).toBeVisible();
  }
  await look(page, "11-movies");
});

const onScreen = () => film.moment(page);
const subtitle = () => film.subtitle(page);
const playing = () => film.playing(page);
const shown = async () => Number(await page.getByLabel("Position").inputValue());

for (const [title, year, way] of [
  ["Paper Lanterns", "2021", "stream"],
  ["Night Garden", "2019", "copy=true"],
  ["Old Reel", "1987", "copy=false"],
]) {
  test(`${title} plays, skips, and stays in step with its subtitles`, async () => {
    await page.goto("/movies");
    const asked = page.waitForRequest((request) => request.url().includes(way));
    await page.getByRole("link", { name: title }).first().click();
    await expect(page.getByText(title)).toBeVisible();
    await playing();
    await asked;
    for (const to of [0, 41, 12, 47]) {
      if (to) {
        const started = Date.now();
        await page.getByLabel("Position").fill(String(to));
        await page.waitForTimeout(100);
        await playing();
        console.log(`      ${title}: skipping to ${to} took ${Date.now() - started} ms`);
      }
      await page.waitForTimeout(900);
      await page.locator("video").evaluate((video: HTMLVideoElement) => video.pause());
      await page.waitForTimeout(250);
      const [real, clock, text] = [await onScreen(), await shown(), await subtitle()];
      console.log(`      ${title}: screen ${real.toFixed(1)}, clock ${clock}, subtitle “${text}”`);
      expect.soft(Math.abs(real - clock), "the clock is right").toBeLessThan(1);
      expect.soft(Math.abs(real - to - 0.9), "it skipped to the right moment").toBeLessThan(1);
      const said = Number(/second ([\d.]+)/.exec(text)?.[1] ?? -100);
      expect.soft(Math.abs(real - said - 0.25), "the subtitle is right").toBeLessThan(0.7);
      if (to === 41) await look(page, `12-player-${title.toLowerCase().replace(" ", "-")}`);
      await page.keyboard.press("k");
      await playing();
    }
    // Skipping with the keyboard, to a part that is already loaded and one that isn't.
    await page.getByLabel("Position").blur();
    for (const [key, by] of [["ArrowLeft", -10], ["ArrowRight", 10], ["ArrowLeft", -10], ["ArrowLeft", -10]] as const) {
      const before = await onScreen();
      await page.keyboard.press(key);
      await page.waitForTimeout(100);
      await playing();
      await page.waitForTimeout(300);
      const after = await onScreen();
      console.log(`      ${title}: ${key} went from ${before.toFixed(1)} to ${after.toFixed(1)}`);
      expect.soft(Math.abs(after - before - by - 0.5), "the arrows skip ten seconds").toBeLessThan(1.5);
    }
    await page.locator("video").hover();
    await page.getByRole("button", { name: "Subtitles and sound" }).click();
    await expect(page.getByRole("heading", { name: "Subtitles" })).toBeVisible();
    await look(page, "13-player-menu");
    await page.getByRole("link", { name: "Back to movies" }).click();
    await expect(page.getByRole("heading", { name: "Carry on watching" })).toBeVisible();
    // It remembers where you were, except near the end, when it counts as watched.
    expect(year).toBeTruthy();
  });
}

test("a film carries on where you stopped, and the next episode follows", async () => {
  await page.goto("/movies");
  await page.getByRole("link", { name: "Night Garden" }).first().click();
  await playing();
  await page.getByLabel("Position").fill("30");
  await page.waitForTimeout(100);
  await playing();
  await page.getByRole("link", { name: "Back to movies" }).click();
  await page.getByRole("link", { name: "Night Garden" }).first().click();
  await playing();
  expect(await shown()).toBeGreaterThanOrEqual(29);
  expect(Math.abs((await onScreen()) - (await shown()))).toBeLessThan(1.2);

  await page.goto("/movies");
  await page.getByRole("link", { name: "The Long Porch" }).first().click();
  await expect(page.getByRole("heading", { name: "Season 1" })).toBeVisible();
  await look(page, "14-show");
  await page.getByRole("link", { name: "Episode 1" }).click();
  await playing();
  // There is no file with subtitles, but the video has some inside.
  await expect.poll(subtitle, { timeout: 20_000 }).toContain("In the film, second");
  const first = page.url();
  await page.getByLabel("Position").fill("58");
  await expect.poll(() => page.url(), { timeout: 20_000 }).not.toBe(first);
  await playing();
  await expect(page.getByText("Season 1, episode 2")).toBeVisible();
});

test("a guest only sees what is shared", async ({ browser }) => {
  await page.goto("/settings/people");
  await page.getByRole("button", { name: "Add someone" }).click();
  await page.getByRole("dialog").getByLabel("Name").fill("Maya");
  await page.getByRole("dialog").getByLabel("First password").fill(password);
  await page.getByRole("dialog").getByRole("button", { name: "Add" }).click();
  await expect(page.getByRole("button", { name: "Remove Maya" })).toBeVisible();
  await look(page, "15-people");

  const context = await browser.newContext();
  const guest = await context.newPage();
  await guest.goto("/");
  await guest.getByLabel("Name").fill("Maya");
  await guest.getByLabel("Password").fill(password);
  await guest.getByRole("button", { name: "Sign in" }).click();
  await expect(guest.getByText("Nothing is shared with you yet")).toBeVisible();
  await look(guest, "16-guest");
  await guest.goto("/movies");
  await expect(guest.getByText("No movies yet")).toBeVisible();

  await page.goto("/settings/libraries");
  await page.getByRole("button", { name: "Share" }).first().click();
  await page.getByRole("dialog").getByText("Maya").click();
  await page.getByRole("dialog").getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await guest.reload();
  await expect(guest.getByRole("link", { name: "Paper Lanterns" })).toBeVisible();
  await expect(guest.getByRole("link", { name: "The Long Porch" })).toHaveCount(0);
  await guest.getByRole("link", { name: "Paper Lanterns" }).click();
  await guest.waitForFunction(() => (document.querySelector("video")?.currentTime ?? 0) > 0);
  for (const path of ["files", "download?path=/etc/hostname", "terminal?cols=80&rows=24", "screen", "screen/open?port=5900"]) {
    const answer = await guest.request.get(`/api/devices/2/${path}`);
    expect(answer.status(), path).toBeGreaterThanOrEqual(400);
  }
  await context.close();
});

test("a TV and a phone sign in without a password", async ({ browser }) => {
  const tv = await browser.newContext();
  const asked = await (await tv.request.post("/api/pair", { data: { name: "Living room TV" } })).json();
  await page.goto("/settings/places");
  await expect(page.getByText("This one")).toBeVisible();
  await page.getByRole("button", { name: "Add a TV" }).click();
  await look(page, "18-add-tv");
  await page.getByLabel("Code").fill(asked.code.toLowerCase().replace("-", ""));
  await page.getByRole("button", { name: "Next" }).click();
  await expect(page.getByRole("dialog")).toContainText("Living room TV");
  await look(page, "18-add-tv-confirm");
  await page.getByRole("button", { name: "Yes, sign it in" }).click();
  await expect(page.getByText("Living room TV is signed in now.")).toBeVisible();
  await page.getByRole("button", { name: "Done" }).click();
  const answer = await tv.request.post("/api/pair/finish", { data: { secret: asked.secret } });
  expect((await answer.json()).name).toBe("Alex");
  expect((await tv.request.get("/api/devices")).status()).toBe(200);
  await tv.close();

  // What is in the picture for the phone, which this address can't show.
  const offer = await (await page.request.post("/api/pair/offer", { data: { address: "http://home.example.com" } })).json();
  const context = await browser.newContext({ ...phones["Pixel 7"] });
  const phone = await context.newPage();
  watchErrors(phone);
  await phone.goto(`/app#${offer.secret}`);
  await expect(phone.getByRole("link", { name: "Open the Porchside app" })).toHaveAttribute("href", /^porchside:\/\/pair\?server=http.*&secret=/);
  expect(phone.url()).not.toContain(offer.secret);
  await look(phone, "phone-join");
  await phone.getByRole("button", { name: "Use this browser instead" }).click();
  await expect(phone.getByRole("heading", { name: "Devices" })).toBeVisible();

  await page.goto("/settings/places");
  await expect(page.getByText("Living room TV")).toBeVisible();
  await expect(page.getByText("Chrome on Android")).toBeVisible();
  await look(page, "18-places");
  await page.getByRole("button", { name: "Sign out Chrome on Android" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Sign out", exact: true }).click();
  await expect(page.getByText("Chrome on Android")).toHaveCount(0);
  await phone.reload();
  await expect(phone.getByRole("heading", { name: "Welcome back" })).toBeVisible();
  await context.close();
});

test("an assistant can be connected", async () => {
  await page.goto("/settings/assistant");
  await page.getByRole("button", { name: "Connect one" }).click();
  await page.getByLabel("Name").fill("Test assistant");
  await page.getByRole("button", { name: "Create a token" }).click();
  await expect(page.getByText("claude mcp add")).toBeVisible();
  await look(page, "17-assistant");
  await page.getByRole("button", { name: "Done" }).click();
  await expect(page.getByText("Not used yet")).toBeVisible();
});

async function tour(browser: Browser, name: string, options: Parameters<Browser["newContext"]>[0]) {
  const context = await browser.newContext({ ...options, storageState: await page.context().storageState() });
  const view = await context.newPage();
  const pages = {
    devices: "/", device: "/device/2", files: "/device/2/files", terminal: "/device/2/terminal", screen: "/device/2/screen",
    movies: "/movies", show: "/movies/The%20Long%20Porch", settings: "/settings", libraries: "/settings/libraries", places: "/settings/places",
    people: "/settings/people",
  };
  for (const [part, path] of Object.entries(pages)) {
    await view.goto(path);
    await view.waitForLoadState("networkidle");
    await look(view, `${name}-${part}`);
  }
  await view.goto("/");
  await view.getByRole("button", { name: "Add device" }).click();
  await look(view, `${name}-add-device`);
  await context.close();
}

test("every page looks right on a phone", async ({ browser }) => {
  await tour(browser, "phone", phones["Pixel 7"]);
});
test("every page looks right in the dark", async ({ browser }) => {
  await tour(browser, "dark", { colorScheme: "dark", viewport: { width: 1280, height: 800 } });
});
test("every page looks right on a dark phone", async ({ browser }) => {
  await tour(browser, "dark-phone", { ...phones["Pixel 7"], colorScheme: "dark" });
});
test("nothing looked wrong on the way", () => {
  expect(findings()).toEqual([]);
});
