import { execFileSync } from "node:child_process";
import { expect, test } from "@playwright/test";
import { createOwner, env, findings, look, signInToDevice, watchErrors } from "./helpers";

const onDevice = (command: string) => execFileSync("docker", ["exec", "attic", "sh", "-c", command], { encoding: "utf8" });

test.use({ launchOptions: { args: ["--host-resolver-rules=MAP home.porchside.test 172.17.0.1"] } });

test("a computer somewhere else joins the network and is added", async ({ page }) => {
  test.setTimeout(120_000);
  watchErrors(page);
  await createOwner(page, env("SETUP_LINK"), env("OWNER_PASSWORD"));
  await expect(page.getByRole("heading", { name: "On your network" })).toBeVisible();
  await look(page, "20-network");
  await page.getByRole("button", { name: /Connect another/ }).click();
  const command = page.locator("code").filter({ hasText: "tailscale up" });
  await expect(command).toBeVisible();
  const text = (await command.textContent())!;
  expect(text).toContain("--login-server https://home.porchside.test");

  // Exactly what a person would paste, except that this computer has no sudo.
  onDevice(`${text.replace("sudo ", "")} --hostname attic --timeout 40s`);
  await page.getByRole("button", { name: "I've done this" }).click();
  await page.getByRole("button", { name: /^attic/ }).click();
  await expect(page.getByText("Found it.")).toBeVisible({ timeout: 30_000 });
  await signInToDevice(page, "maya", env("DEVICE_PASSWORD"), "Attic", "Server");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("listitem").filter({ hasText: "Attic" })).toContainText("Linux");
  await look(page, "21-network-device");
  await page.getByRole("link", { name: "Files" }).click();
  await expect(page.getByRole("button", { name: /^over the network\.txt/ })).toBeVisible();
  await page.goto("/settings/network");
  await expect(page.getByText("100.64.0.")).toBeVisible();
  await look(page, "22-network-settings");
  expect(findings()).toEqual([]);
});

test("Headscale's admin side can't be reached from outside", async ({ page }) => {
  const open = async (path: string) => {
    const answer = await page.goto(`https://home.porchside.test${path}`);
    return { status: answer!.status(), text: await answer!.text() };
  };
  // Devices need this one, so it shows that Headscale is reachable at all.
  expect(await open("/health")).toEqual({ status: 200, text: expect.stringContaining("pass") });
  for (const path of ["/api/v1/node", "/api/v1/apikey", "/api/v1/user"]) {
    const answer = await open(path);
    expect(answer.status, path).toBe(404);
    expect(answer.text, path).toContain("error");
    expect(answer.text, path).not.toMatch(/unauthorized|nodes|apiKeys/i);
  }
  for (const path of ["/swagger", "/metrics"]) expect((await open(path)).text, path).toContain("<title>Porchside");
});
