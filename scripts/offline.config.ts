import { defineConfig, devices } from "@playwright/test"
import { assertLocalPersistenceEnvironment } from "./run-persistence-evidence"

assertLocalPersistenceEnvironment(process.env)

export default defineConfig({
  globalSetup: "../apps/web/offline-builds.ts",
  testDir: "../apps/web",
  testMatch: "offline-editor.spec.ts",
  outputDir: "../artifacts/offline/results",
  forbidOnly: true,
  retries: 0,
  timeout: 150_000,
  expect: { timeout: 30_000 },
  workers: 3,
  reporter: "list",
  use: { screenshot: "only-on-failure", trace: "retain-on-failure" },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "firefox", use: { ...devices["Desktop Firefox"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
})
