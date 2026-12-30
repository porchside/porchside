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
    // Playwright's own browser can't play the usual video formats.
    channel: "chrome",
    baseURL: process.env.PORCHSIDE_ADDRESS ?? "http://localhost:8080",
    viewport: { width: 1280, height: 800 },
    ignoreHTTPSErrors: true,
    screenshot: "only-on-failure",
  },
});
