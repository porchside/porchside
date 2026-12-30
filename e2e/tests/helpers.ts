import { appendFileSync, existsSync, mkdirSync, readFileSync } from "node:fs";
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page } from "@playwright/test";

export const env = (name: string) => {
  const value = process.env[name];
  if (!value) throw new Error(`${name} isn't set`);
  return value;
};

mkdirSync("screenshots", { recursive: true });

const notes = "screenshots/findings.txt";
/** Notes something that isn't right without stopping, so that one run shows everything. */
export const note = (text: string) => appendFileSync(notes, `${text}\n`);
export const findings = () => (existsSync(notes) ? readFileSync(notes, "utf8").trim().split("\n") : []);

/** Takes a picture, and checks what a person would notice: the page fits, and everyone can use it. */
export async function look(page: Page, name: string, { check = true } = {}) {
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(350);
  await page.screenshot({ path: `screenshots/${name}.png` });
  if (!check) return;
  const wider = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  if (wider > 0) note(`${name}: scrolls sideways by ${wider}`);
  const { violations } = await new AxeBuilder({ page }).exclude(".xterm").analyze();
  for (const { id, nodes } of violations) {
    note(`${name}: ${id}: ${nodes.slice(0, 5).map((node) => `${node.target} ${node.any[0]?.message ?? ""}`).join(" | ")}`);
  }
}

/** Collects what goes wrong inside the page, which a person wouldn't see. */
export function watchErrors(page: Page) {
  page.on("pageerror", (error) => note(`${page.url()}: ${error}`));
  page.on("console", (entry) => {
    // Refused requests are logged by the browser as well, and are often expected. A lost connection isn't.
    if (entry.type() === "error" && !entry.text().includes("the server responded with a status")) note(`${page.url()}: ${entry.text().slice(0, 300)}`);
  });
}

export async function createOwner(page: Page, link: string, password: string) {
  await page.goto(link);
  await expect(page.getByRole("heading", { name: "Make this place yours" })).toBeVisible();
  expect(page.url()).not.toContain("setup=");
  await look(page, "01-welcome");
  await page.getByLabel("Name").fill("Alex");
  await page.getByLabel("Password").fill(password);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("heading", { name: "Add your first device" })).toBeVisible();
}

export async function signIn(page: Page, password: string) {
  await page.getByLabel("Name").fill("Alex");
  await page.getByLabel("Password").fill(password);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { name: "Devices" })).toBeVisible();
}

export async function signInToDevice(page: Page, user: string, password: string, name: string, look = "Laptop", group = "Home") {
  await page.getByLabel("User name on the device").fill(user);
  await page.getByLabel("Password on the device").fill(password);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByText("It's connected.")).toBeVisible();
  await page.getByLabel("Name").fill(name);
  await page.getByText(look, { exact: true }).click();
  await page.getByLabel("Group").fill(group);
}
