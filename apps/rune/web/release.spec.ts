import { expect, test } from "bun:test"
import { appendFile, cp, mkdtemp, readdir, rm } from "node:fs/promises"
import { tmpdir } from "node:os"
import { join, resolve, sep } from "node:path"
import { chromium, type Page, expect as playwrightExpect } from "@playwright/test"

// biome-ignore lint/suspicious/noUndeclaredEnvVars: These are inputs to the standalone release test.
const artifact = resolve(process.env.VIBESHAPE_RUNE_WEB ?? "apps/rune/target/web-release")
// biome-ignore lint/suspicious/noUndeclaredEnvVars: Supply an independently compiled release for a local rollover.
const previous = process.env.VIBESHAPE_RUNE_PREVIOUS_WEB
const publisher = resolve(import.meta.dir, "install-release.py")
const expectLocator = playwrightExpect.configure({ timeout: 60_000 })

async function install(input: string, output: string, ...args: string[]) {
  const proc = Bun.spawn(["python3", publisher, input, output, ...args], {
    stdout: "pipe",
    stderr: "pipe",
  })
  const [code, stdout, stderr] = await Promise.all([
    proc.exited,
    new Response(proc.stdout).text(),
    new Response(proc.stderr).text(),
  ])
  if (code !== 0) throw new Error(stdout + stderr)
}

async function buildName(distribution: string) {
  const [name, ...extra] = await readdir(join(distribution, "builds"))
  if (!name || extra.length)
    throw new Error("Expected an independently built one-version artifact.")
  return name
}

async function click(page: Page, name: string) {
  const button = page.getByRole("button", { name, exact: true }).first()
  await expectLocator(button).toBeEnabled()
  const box = await button.boundingBox()
  if (!box) throw new Error(`The ${name} control has no rendered bounds.`)
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2)
}

test("an open Rune tab can start its first recipe after a new Pages release", async () => {
  const temp = await mkdtemp(join(tmpdir(), "vibeshape-rune-pages-"))
  const first = previous ? resolve(previous) : artifact
  const oldName = await buildName(first)
  let published: string | undefined
  const requests: string[] = []
  const server = Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    async fetch(request) {
      if (!published) {
        return new Response("<title>Deployment Not Found</title>", { status: 404 })
      }
      const { pathname } = new URL(request.url)
      const file = pathname.endsWith("/") ? `${pathname}index.html` : pathname
      const path = resolve(published, `.${file}`)
      const asset = Bun.file(path)
      if (!path.startsWith(published + sep) || !(await asset.exists())) {
        return new Response(null, { status: 404 })
      }
      requests.push(pathname)
      return new Response(asset, {
        headers: {
          "Cache-Control": pathname.startsWith("/builds/")
            ? "public, max-age=31536000, immutable, no-transform"
            : "no-store",
        },
      })
    },
  })
  const origin = server.url.origin
  let browser: Awaited<ReturnType<typeof chromium.launch>> | undefined
  try {
    let second = artifact
    if (!previous) {
      // CI has one compiled artifact. Change the served worker bytes to make a second asset tree.
      const edited = join(temp, "edited")
      await cp(join(first, "builds", oldName), edited, { recursive: true })
      await appendFile(join(edited, "recipes", "worker.js"), "\n// Publisher rollover fixture.\n")
      second = join(temp, "second")
      await install(edited, second)
    }
    const newName = await buildName(second)
    expect(newName).not.toBe(oldName)
    const oldWorker = `/builds/${oldName}/recipes/worker.js`
    const oldQuickJs = `/builds/${oldName}/recipes/emscripten-module.wasm`
    const stagingA = join(temp, "published-a")
    await install(first, stagingA, "--retain-from", origin, "--initialize")
    published = stagingA
    browser = await chromium.launch()
    const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
    const existing = await context.newPage()
    await existing.goto(origin)
    await click(existing, "New design")
    await click(existing, "Open Part Design")
    await click(existing, "Scripts and macros")
    await click(existing, "Load loop example")
    expect(new URL(await existing.evaluate(() => document.baseURI)).pathname).toBe(
      `/builds/${oldName}/`,
    )
    expect(requests).not.toContain(oldWorker)
    expect(requests).not.toContain(oldQuickJs)

    const stagingB = join(temp, "published-b")
    await install(second, stagingB, "--retain-from", origin)
    published = stagingB
    // Measure the tab's own requests after rollover, excluding the publisher's verification reads.
    requests.length = 0
    await click(existing, "Run and preview")
    await expectLocator(
      existing.getByRole("button", { name: "Apply recipe", exact: true }),
    ).toBeEnabled()
    expect(requests).toContain(oldWorker)
    expect(requests).toContain(oldQuickJs)
    expect(requests).not.toContain(`/builds/${newName}/recipes/worker.js`)

    const fresh = await context.newPage()
    await fresh.goto(origin)
    await expectLocator(fresh.getByRole("main", { name: "Project chooser" })).toBeVisible()
    await expectLocator(fresh.getByText("Untitled design", { exact: true }).first()).toBeVisible()
    expect(new URL(await fresh.evaluate(() => document.baseURI)).pathname).toBe(
      `/builds/${newName}/`,
    )
    await click(fresh, "Untitled design")
    await expectLocator(fresh.getByRole("button", { name: "Open Part Design" })).toBeVisible()
    expect(requests).toContain(`/builds/${newName}/cad-worker.js`)
    expect(new URL(existing.url()).origin).toBe(new URL(fresh.url()).origin)
  } finally {
    await browser?.close()
    server.stop(true)
    await rm(temp, { recursive: true, force: true })
  }
}, 180_000)
