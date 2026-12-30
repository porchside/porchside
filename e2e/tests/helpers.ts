import { mkdirSync } from "node:fs";
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page } from "@playwright/test";

export const env = (name: string) => {
  const value = process.env[name];
  if (!value) throw new Error(`${name} isn't set`);
  return value;
};

mkdirSync("screenshots", { recursive: true });

/** Takes a picture, and checks what a person would notice: the page fits, and everyone can use it. */
export async function look(page: Page, name: string, { check = true } = {}) {
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(350);
  await page.screenshot({ path: `screenshots/${name}.png` });
  if (!check) return;
  const wider = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect.soft(wider, `${name} scrolls sideways`).toBeLessThanOrEqual(0);
  const { violations } = await new AxeBuilder({ page }).exclude(".xterm").analyze();
  const found = violations.map((item) => `${item.id}: ${item.nodes.slice(0, 4).map((node) => `${node.target} ${node.any[0]?.message ?? ""}`).join(" | ")}`);
  expect.soft(found, `${name} has accessibility problems`).toEqual([]);
}

/** Collects what goes wrong inside the page, which a person wouldn't see. */
export function watchErrors(page: Page) {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(String(error)));
  page.on("console", (entry) => {
    // Refused requests are logged by the browser as well, and are often expected.
    if (entry.type() === "error" && !entry.text().startsWith("Failed to load resource")) errors.push(entry.text());
  });
  return errors;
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

export async function signInToDevice(page: Page, user: string, password: string, name: string, look = "Laptop", group = "Home") {
  await page.getByLabel("User name on the device").fill(user);
  await page.getByLabel("Password on the device").fill(password);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByText("It's connected.")).toBeVisible();
  await page.getByLabel("Name").fill(name);
  await page.getByText(look, { exact: true }).click();
  await page.getByLabel("Group").fill(group);
}
