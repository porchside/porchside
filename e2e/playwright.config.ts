import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "tests",
  // The tests set up one Porchside and carry on from there, in order.
  workers: 1,
  maxFailures: 0,
  timeout: 60_000,
  expect: { timeout: 15_000 },
  reporter: [["list"]],
  outputDir: "test-results",
  use: {
    baseURL: process.env.PORCHSIDE_ADDRESS ?? "http://localhost:8080",
    viewport: { width: 1280, height: 800 },
    ignoreHTTPSErrors: true,
    screenshot: "only-on-failure",
  },
  projects: [
    // Playwright's own Chromium can't play the usual video formats.
    { name: "chrome", testIgnore: ["browsers.spec.ts", "phones.spec.ts", "pictures.spec.ts", "frames.spec.ts"], use: { channel: "chrome" } },
    { name: "chrome-films", testMatch: "browsers.spec.ts", use: { channel: "chrome" } },
    { name: "firefox", testMatch: "browsers.spec.ts", use: { browserName: "firefox" } },
    { name: "webkit", testMatch: "browsers.spec.ts", use: { browserName: "webkit" } },
    // GitHub's Macs are sometimes too slow for the simulator, and what fails then is only that.
    { name: "phones", testMatch: "phones.spec.ts", retries: 2 },
    { name: "pictures", testMatch: "pictures.spec.ts", use: { channel: "chrome" } },
    { name: "frames", testMatch: "frames.spec.ts", use: { channel: "chrome" } },
  ],
});
