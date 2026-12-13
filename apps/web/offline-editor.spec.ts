import { resolve } from "node:path"
import { expect, type Page, test } from "@playwright/test"
import { openApplicationMenuItem } from "../../tests/e2e/application-menu-support"
import { createEditorProject } from "../../tests/e2e/fixtures"
import { invokeModelCommand } from "../../tests/e2e/model-command-support"
import { closeVariablesDialog } from "../../tests/e2e/variables-ui-support"
import { createStaticEditor } from "../mcp-server/src/static-editor"

function buildId(page: Page) {
  return page.locator('meta[name="test-build"]')
}

function width(page: Page) {
  return page
    .getByRole("form", { name: "Edit box" })
    .getByRole("combobox", { name: "Width", exact: true })
}

test("keeps a dirty editor on A through a broken rollout, activates B after close and reopens offline", async ({
  page,
  context,
}) => {
  let serve: (request: Request) => Promise<Response>
  let broken = false
  let offline = false
  const start = (port: number) =>
    Bun.serve({
      hostname: "127.0.0.1",
      port,
      fetch(request) {
        if (offline) return new Response(null, { status: 503 })
        if (broken && request.url.endsWith(".wasm")) return new Response("wrong build")
        const path = new URL(request.url).pathname
        if (path === "/sources/index.html")
          return Response.redirect(new URL("/sources/", request.url))
        if (path === "/sources/")
          return serve(new Request(new URL("/sources/index.html", request.url), request))
        return serve(request)
      },
    })
  let server = start(0)
  const origin = server.url.origin
  const editor = (id: string, paired = false) =>
    createStaticEditor({
      directory: resolve(import.meta.dirname, "../../artifacts/offline", id),
      origin,
      ...(paired ? { api: async () => new Response(null, { status: 404 }) } : {}),
    })
  try {
    serve = await editor("A", true)
    const marker = page.locator('meta[name="vibeshape-local-automation"]')
    await page.goto(origin)
    await expect(marker).toHaveCount(1)
    await expect(page.getByText(/Editor available offline/)).toContainText(origin)
    await expect(buildId(page)).toHaveAttribute("content", "A")
    await page.reload()
    await expect(marker).toHaveCount(1)
    serve = await editor("A")
    await page.reload()
    await expect(marker).toHaveCount(0)
    await createEditorProject(page)
    const project = page.url()
    await page.getByRole("treeitem", { name: "Variables" }).click()
    await page.getByRole("button", { name: "Add variable" }).click()
    await page.getByRole("textbox", { name: "Variable name" }).fill("depth")
    await page.getByRole("combobox", { name: "Variable expression" }).fill("24 mm")
    await page.getByRole("button", { name: "Apply variables" }).click()
    await closeVariablesDialog(page)
    await invokeModelCommand(page, "Primitives", "Box")
    await page.getByRole("combobox", { name: "Depth", exact: true }).fill("#depth")
    await page.getByRole("button", { name: "Create box", exact: true }).click()
    await expect(page.getByRole("treeitem", { name: "Box 1", exact: true })).toBeVisible()
    await expect(page.getByRole("status", { name: "Project save status" })).toHaveText("Saved")
    await server.stop(true)
    await page.reload()
    await expect(page.locator("html")).toHaveAttribute("data-build", "A")
    await expect(marker).toHaveCount(0)
    await page.getByRole("treeitem", { name: "Box 1", exact: true }).click()
    await expect(page.getByRole("combobox", { name: "Depth", exact: true })).toHaveValue("#depth")
    server = start(Number(new URL(origin).port))
    await width(page).fill("33 mm")
    await page.evaluate(() => caches.open("unrelated").then(() => true))
    serve = await editor("B")
    broken = true
    await page.evaluate(async () => {
      const registration = await navigator.serviceWorker.ready
      const failed = new Promise<void>((resolve) => {
        registration.addEventListener(
          "updatefound",
          () => {
            const worker = registration.installing
            worker?.addEventListener("statechange", () => {
              if (worker.state === "redundant") resolve()
            })
          },
          { once: true },
        )
      })
      await registration.update()
      await failed
    })
    await expect(width(page)).toHaveValue("33 mm")
    const library = await context.newPage()
    offline = true
    await library.goto(origin)
    await expect(buildId(library)).toHaveAttribute("content", "A")
    await expect(library.getByRole("heading", { name: "Projects", exact: true })).toBeVisible()
    offline = false
    broken = false
    await page.evaluate(async () => {
      await (await navigator.serviceWorker.ready).update()
    })
    await expect(
      library.getByRole("status").filter({ hasText: "Update ready" }).first(),
    ).toBeVisible()
    await expect(width(page)).toHaveValue("33 mm")
    await page.getByRole("button", { name: "Update box", exact: true }).click()
    await expect(page.getByRole("status", { name: "Project save status" })).toHaveText("Saved")
    const download = page.waitForEvent("download")
    await openApplicationMenuItem(page, "Save project (.vshape)")
    const backup = test.info().outputPath("saved.vshape")
    await (await download).saveAs(backup)
    await page.close()
    await expect(buildId(library)).toHaveAttribute("content", "A")
    await library.close()
    offline = true
    const reopened = await context.newPage()
    await reopened.goto(project)
    await expect(buildId(reopened)).toHaveAttribute("content", "B")
    await reopened.getByRole("treeitem", { name: "Box 1", exact: true }).click()
    await expect(width(reopened)).toHaveValue("33 mm")
    await expect(reopened.locator("html")).toHaveAttribute("data-build", "B")
    await expect(reopened.getByRole("region", { name: "3D viewport" })).toHaveAttribute(
      "data-rendered-feature-count",
      "1",
    )
    const keys = await reopened.evaluate(async () => {
      const cached = await Promise.all(
        (await caches.keys()).map(async (key) => {
          const cache = await caches.open(key)
          return { key, urls: (await cache.keys()).map((request) => request.url) }
        }),
      )
      return cached
    })
    expect(keys.some(({ key }) => key === "unrelated")).toBe(true)
    const shells = keys.filter(({ key }) => key.startsWith("vibeshape-shell-"))
    expect(shells).toHaveLength(1)
    expect(shells[0]?.urls.some((url) => url.includes("?") || url.includes("/__vibeshape"))).toBe(
      false,
    )
    expect(
      await reopened.evaluate(async () => (await fetch("/sources/worker-licenses.txt")).ok),
    ).toBe(true)
    expect(
      await reopened.evaluate(async () => (await fetch("/__vibeshape/automation/status")).status),
    ).toBe(503)
    const notices = await context.newPage()
    for (const path of ["/sources/index.html", "/sources/"]) {
      await notices.goto(origin + path)
      await expect(notices.getByRole("link", { name: "Worker dependency licenses" })).toBeVisible()
    }
    await notices.close()
    await reopened
      .getByRole("form", { name: "Edit box" })
      .getByRole("button", { name: "Cancel" })
      .click()
    await openApplicationMenuItem(reopened, "Projects")
    await reopened
      .getByRole("main")
      .getByLabel("Choose VibeShape project file")
      .setInputFiles(backup)
    await reopened.getByRole("treeitem", { name: "Box 1", exact: true }).click()
    expect(reopened.url()).not.toBe(project)
    await expect(width(reopened)).toHaveValue("33 mm")
    await width(reopened).fill("44 mm")
    await reopened.getByRole("button", { name: "Update box", exact: true }).click()
    await expect(reopened.getByRole("status", { name: "Project save status" })).toHaveText("Saved")
    serve = await editor("A")
    offline = false
    await reopened.evaluate(async () => {
      await (await navigator.serviceWorker.ready).update()
    })
    await expect(reopened.getByText(/Update ready/).first()).toBeVisible()
    await reopened.close()
    await server.stop(true)
    const rolledBack = await context.newPage()
    await rolledBack.goto(project)
    await expect(rolledBack.locator("html")).toHaveAttribute("data-build", "A")
    await rolledBack.getByRole("treeitem", { name: "Box 1", exact: true }).click()
    await expect(width(rolledBack)).toHaveValue("33 mm")
  } finally {
    await server.stop(true)
  }
})
