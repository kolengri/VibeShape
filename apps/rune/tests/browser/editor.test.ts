import { afterAll, beforeAll, expect, test } from "bun:test"
import { resolve, sep } from "node:path"
import { type Browser, chromium, type Locator, type Page } from "@playwright/test"

// biome-ignore lint/suspicious/noUndeclaredEnvVars: This standalone Bun suite serves a compiled Cargo distribution outside the Turbo task graph.
const root = resolve(process.env.VIBESHAPE_RUNE_WEB ?? "apps/rune/target/web")
let browser: Browser
let server: ReturnType<typeof Bun.serve>

beforeAll(async () => {
  if (!(await Bun.file(resolve(root, "index.html")).exists())) {
    throw new Error("Build apps/rune first, or set VIBESHAPE_RUNE_WEB to the built static folder.")
  }
  server = Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    fetch(request) {
      const url = new URL(request.url)
      const path = resolve(root, `.${url.pathname === "/" ? "/index.html" : url.pathname}`)
      return path.startsWith(root + sep)
        ? new Response(Bun.file(path))
        : new Response(null, { status: 404 })
    },
  })
  browser = await chromium.launch()
})
afterAll(async () => {
  await browser?.close()
  server?.stop(true)
})

// Rune paints the editor and mirrors its controls to the browser accessibility tree.
// Activate at the rendered coordinates to catch mismatches between the two.
async function click(page: Page, target: Locator) {
  await target.waitFor({ state: "visible" })
  await page.waitForFunction(
    (element) => element?.getAttribute("aria-disabled") !== "true",
    await target.elementHandle(),
  )
  const box = await target.boundingBox()
  if (!box) throw new Error("The control has no rendered bounds")
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2)
}

async function editor(check: (page: Page) => Promise<void>, height = 800) {
  const page = await browser.newPage({ viewport: { width: 1280, height }, acceptDownloads: true })
  const errors: string[] = []
  page.on("pageerror", (error) => errors.push(error.message))
  try {
    await page.addInitScript(() => {
      Reflect.deleteProperty(globalThis, "showSaveFilePicker")
    })
    await page.goto(server.url.href)
    const chooser = page.getByRole("main", { name: "Project chooser" })
    const volume = page.getByText("Volume 48000.000 mm³", { exact: true })
    await chooser.or(volume).first().waitFor()
    if (await chooser.isVisible()) {
      await click(page, button(page, "New template"))
    }
    await volume.waitFor()
    await check(page)
    expect(errors).toEqual([])
  } finally {
    await page.context().close()
  }
}

function button(page: Page, name: string) {
  return page.getByRole("button", { name, exact: true }).first()
}

test("edit the template after creating an associative sheet; Undo and Redo preserve the solid", async () => {
  await editor(async (page) => {
    await click(page, button(page, "Drawings"))
    await click(page, button(page, "Create drawing"))
    await button(page, "Export drawing PDF").waitFor()
    await click(page, button(page, "Return to model"))
    await click(
      page,
      page
        .getByRole("group", { name: "Model tree", exact: true })
        .getByRole("button", { name: "Extrusion", exact: true }),
    )
    const field = page
      .getByRole("group", { name: "Task panel" })
      .getByRole("textbox", { name: /^Distance/ })
      .first()
    await click(page, field)
    await page.keyboard.press("ControlOrMeta+a")
    await page.keyboard.insertText("30")
    await click(page, button(page, "Apply feature changes"))
    await page.getByText("Volume 72000.000 mm³", { exact: true }).waitFor()
    await click(page, button(page, "Undo"))
    await page.getByText("Volume 48000.000 mm³", { exact: true }).waitFor()
    await click(page, button(page, "Redo"))
    await page.getByText("Volume 72000.000 mm³", { exact: true }).waitFor()
  })
}, 120_000)

async function stl(page: Page, part?: string) {
  await click(page, button(page, "Export model"))
  if (part)
    await click(
      page,
      page
        .getByRole("group", { name: "Parts to export" })
        .getByRole("button", { name: part, exact: true }),
    )
  const download = page.waitForEvent("download")
  await click(page, button(page, "STL"))
  const path = await (await download).path()
  if (!path) throw new Error("STL download failed")
  const data = await Bun.file(path).text()
  expect(data.trimStart().startsWith("solid ")).toBe(true)
  expect(data.trimEnd()).toMatch(/endsolid( [^\n]*)?$/)
  let vertices = 0,
    height = -Infinity
  for (const vertex of data.matchAll(/\bvertex\s+(\S+)\s+(\S+)\s+(\S+)/g)) {
    vertices++
    height = Math.max(height, Number(vertex[3]))
  }
  expect(vertices % 3).toBe(0)
  return { triangles: vertices / 3, height }
}

test("preview and apply a default relief layer, then export the changed, undone and redone geometry", async () => {
  await editor(async (page) => {
    for (const name of ["Box", "Create body", "Surface relief", "Add layer", "Preview"]) {
      await click(page, button(page, name))
    }
    await page.getByText("Draft preview", { exact: true }).waitFor()
    await click(page, button(page, "Apply"))
    await page.getByText("Draft preview", { exact: true }).waitFor({ state: "hidden" })
    await click(page, button(page, "Return to Part Design"))
    const relief = await stl(page)
    expect(relief.triangles).toBeGreaterThan(12)
    expect(relief.height).toBeGreaterThan(20)
    await click(page, button(page, "Undo"))
    await button(page, "Redo").waitFor()
    expect(await stl(page)).toEqual({ triangles: 12, height: 20 })
    await click(page, button(page, "Redo"))
    expect(await stl(page)).toEqual(relief)
  }, 1800)
}, 150_000)

test("section clips the viewport while measurements retain the full solid and follow document units", async () => {
  await editor(async (page) => {
    await click(page, button(page, "Box"))
    await click(page, button(page, "Create body"))
    await click(page, button(page, "Measure"))
    await page.getByText("Surface area 8800.000 mm²", { exact: true }).waitFor()
    await click(page, button(page, "Faces"))
    await click(page, button(page, "Face 1"))
    await page.getByText(/^Area [0-9.]+ mm²$/).waitFor()
    const clip = { x: 390, y: 220, width: 430, height: 330 }
    const whole = await page.screenshot({ clip })
    await click(page, button(page, "Section view"))
    await button(page, "Flip side").waitFor()
    expect((await page.screenshot({ clip })).equals(whole)).toBe(false)
    await click(page, button(page, "Close section view"))
    expect((await page.screenshot({ clip })).equals(whole)).toBe(true)
    await click(page, button(page, "Units: mm · deg"))
    await click(page, button(page, "cm"))
    await page.getByText("Volume 48.000 cm³", { exact: true }).waitFor()
    await click(page, button(page, "Units: cm · deg"))
    await page.getByText("Surface area 88.000 cm²", { exact: true }).waitFor()
    await page.getByText(/^Area [0-9.]+ cm²$/).waitFor()
  })
}, 120_000)

test("body visibility survives hiding, plane overlays track the camera, and feature previews are disposable", async () => {
  await editor(async (page) => {
    await click(page, button(page, "Box"))
    await click(page, button(page, "Create body"))
    const tree = page.getByRole("group", { name: "Model tree", exact: true })
    const hide = tree.getByRole("button", { name: /^Hide Body/i }).first()
    await click(page, hide)
    await click(page, tree.getByRole("button", { name: /^Show Body/i }).first())
    await hide.waitFor()
    const originalClip = { x: 390, y: 220, width: 430, height: 330 }
    const original = await page.screenshot({ clip: originalClip })
    await click(page, button(page, "Show XY plane"))
    await button(page, "Hide XY plane").waitFor()
    expect((await page.screenshot({ clip: originalClip })).equals(original)).toBe(false)
    await click(page, button(page, "Hide XY plane"))
    expect((await page.screenshot({ clip: originalClip })).equals(original)).toBe(true)
    const filter = page.getByRole("textbox", { name: "Filter model tree" })
    await click(page, filter)
    await page.keyboard.insertText("unmatched")
    await hide.waitFor({ state: "hidden" })
    await page.keyboard.press("ControlOrMeta+a")
    await page.keyboard.press("Backspace")
    await hide.waitFor()
    await click(page, button(page, "Modeling tools"))
    await click(page, button(page, "Cone"))
    await click(page, button(page, "Preview"))
    await page.getByText("Feature preview", { exact: true }).waitFor()
    await page.getByText("Volume 48000.000 mm³", { exact: true }).waitFor()
    await click(page, button(page, "Show original"))
    await page.getByText("Feature preview", { exact: true }).waitFor({ state: "hidden" })
    await click(page, button(page, "Apply Cone"))
    await page.getByText("Volume 55068.583 mm³", { exact: true }).waitFor()
    await click(page, button(page, "Undo"))
    await page.getByText("Volume 48000.000 mm³", { exact: true }).waitFor()
  })
}, 120_000)

test("optimize a solid for printing, download the verified STEP, and undo the new part", async () => {
  await editor(async (page) => {
    await click(page, button(page, "Box"))
    for (const [label, value] of [
      ["Length (mm)", "16"],
      ["Width (mm)", "8"],
      ["Height (mm)", "8"],
    ] as const) {
      await click(page, page.getByRole("textbox", { name: label, exact: true }))
      await page.keyboard.press("ControlOrMeta+a")
      await page.keyboard.insertText(value)
    }
    await click(page, button(page, "Create body"))
    await page.getByText("Volume 1024.000 mm³", { exact: true }).waitFor()
    await click(page, button(page, "Structural optimization"))
    await click(page, button(page, "Optimize for printing"))
    await click(page, button(page, "Select print bed face"))
    const viewport = await page
      .getByRole("img", { name: "Solid viewport. Drag to orbit.", exact: true })
      .boundingBox()
    if (!viewport) throw new Error("Missing viewport")
    await page.mouse.click(viewport.x + viewport.width * 0.52, viewport.y + viewport.height * 0.44)
    await page.getByText(/^Bed face \d+/).waitFor()
    await click(page, button(page, "Optimize and verify"))
    await page.getByText(/4 load cases verified/).waitFor({ timeout: 180_000 })
    await page.getByText("Volume 1024.000 mm³", { exact: true }).waitFor()
    const download = page.waitForEvent("download")
    await click(page, button(page, "Save verified STEP"))
    const saved = await (await download).path()
    if (!saved) throw new Error("Missing exact STEP")
    expect(await Bun.file(saved).text()).toMatch(/=(MANIFOLD_SOLID_BREP|BREP_WITH_VOIDS)\(/)
    await click(page, button(page, "Add optimized part"))
    await page.getByText("Volume 1024.000 mm³", { exact: true }).waitFor({ state: "hidden" })
    await click(page, button(page, "Undo"))
    await page.getByText("Volume 1024.000 mm³", { exact: true }).waitFor()
  }, 1100)
}, 240_000)

test("seek History without editing the saved design and insert one feature at the selected boundary", async () => {
  await editor(async (page) => {
    await click(page, button(page, "Box"))
    await click(page, button(page, "Create body"))
    const history = page.getByRole("group", { name: "History", exact: true })
    const steps = history.getByRole("button", { name: /^History step / })
    await steps.first().waitFor()
    expect(await steps.first().ariaSnapshot()).toContain("History step 1 · Box1")
    await click(page, history.getByRole("button", { name: "Roll back to the start" }))
    await history.getByText("0 / 1", { exact: true }).waitFor()
    await page.getByText("Volume 48000.000 mm³", { exact: true }).waitFor()
    await click(page, button(page, "Cylinder"))
    await click(page, button(page, "Create body"))
    await history.getByText("2 / 2", { exact: true }).waitFor()
    expect(await steps.count()).toBe(2)
    expect(await steps.first().ariaSnapshot()).toContain("Cylinder")
    expect(await steps.nth(1).ariaSnapshot()).toContain("History step 2 · Box1")
    await click(page, button(page, "Undo"))
    await history.getByText("1 / 1", { exact: true }).waitFor()
    expect(await steps.first().ariaSnapshot()).toContain("History step 1 · Box1")
    await click(page, button(page, "Redo"))
    await history.getByText("2 / 2", { exact: true }).waitFor()
    expect(await steps.first().ariaSnapshot()).toContain("Cylinder")
  })
}, 120_000)

test("export one hidden part or all parts with their authored dimensions", async () => {
  await editor(async (page) => {
    await click(page, button(page, "Box"))
    await click(page, button(page, "Create body"))
    await button(page, "Hide Body1").waitFor()
    const field = page.getByRole("textbox", { name: "Height (mm)", exact: true })
    await click(page, field)
    await page.keyboard.press("ControlOrMeta+a")
    await page.keyboard.insertText("6")
    await click(page, button(page, "Create body"))
    await click(page, button(page, "Hide Body2"))
    await button(page, "Show Body2").waitFor()
    expect(await stl(page, "Body2")).toEqual({ triangles: 12, height: 6 })
    expect(await stl(page)).toEqual({ triangles: 24, height: 20 })
    await click(page, button(page, "Export model"))
    await click(
      page,
      page
        .getByRole("group", { name: "Parts to export" })
        .getByRole("button", { name: "Body2", exact: true }),
    )
    const file = page.waitForEvent("download")
    await click(page, button(page, "STEP"))
    const path = await (await file).path()
    if (!path) throw new Error("Missing selected STEP download")
    const step = await Bun.file(path).text()
    expect(step.match(/=MANIFOLD_SOLID_BREP\(/g)?.length).toBe(1)
    expect(step).toContain("Body2")
    await button(page, "Show Body2").waitFor()
  })
}, 120_000)

test("pick through a body, inspect it and change its saved visual material", async () => {
  await editor(async (page) => {
    await click(page, button(page, "Box"))
    await click(page, button(page, "Create body"))
    await button(page, "Hide Body1").waitFor()
    const viewport = await page
      .getByRole("img", { name: "Solid viewport. Drag to orbit." })
      .boundingBox()
    if (!viewport) throw new Error("Missing viewport")
    await page.mouse.click(
      viewport.x + viewport.width * 0.52,
      viewport.y + viewport.height * 0.44,
      { button: "right" },
    )
    const actions = page.getByRole("group", { name: "Selection actions" })
    await click(page, actions.getByRole("button", { name: "Select Other" }))
    const faces = actions.getByRole("button", { name: /^Body1 · Face / })
    await faces.nth(1).waitFor()
    expect(await faces.count()).toBe(2)
    const second = (await faces.nth(1).ariaSnapshot()).match(/Body1 · Face \d+/)?.[0]
    if (!second) throw new Error("Missing back-face name")
    await click(page, faces.nth(1))
    await actions.getByText(second, { exact: true }).waitFor()
    await click(page, actions.getByRole("button", { name: "Properties" }))
    await page.getByText("Body volume 48000.000 mm³", { exact: true }).waitFor()
    await click(page, button(page, "Material and Color"))
    const finish = button(page, "Copper")
    await click(page, finish)
    await page.getByRole("button", { name: "Copper", pressed: true, exact: true }).waitFor()
    await page.getByText("Volume 48000.000 mm³", { exact: true }).waitFor()
    await click(page, button(page, "Undo"))
    await page.getByRole("button", { name: "Copper", pressed: false, exact: true }).waitFor()
    await click(page, button(page, "Redo"))
    await page.getByRole("button", { name: "Copper", pressed: true, exact: true }).waitFor()
    await click(page, button(page, "Reset appearance"))
    await page.getByRole("button", { name: "Copper", pressed: false, exact: true }).waitFor()
  }, 1000)
}, 120_000)

test("confirm deletion of a profile and keep its editable extrusion through Undo and Redo", async () => {
  await editor(async (page) => {
    await click(page, button(page, "Drawings"))
    await click(page, button(page, "Create drawing"))
    await button(page, "Export drawing PDF").waitFor()
    await click(page, button(page, "Return to model"))
    const tree = page.getByRole("group", { name: "Model tree", exact: true })
    const sketch = tree.getByRole("button", { name: "Rectangle sketch", exact: true })
    await click(page, sketch)
    await click(page, button(page, "Delete feature"))
    const confirmation = page.getByRole("group", { name: "Confirm feature deletion" })
    await confirmation.getByText("Extrusion", { exact: true }).waitFor()
    await click(page, confirmation.getByRole("button", { name: "Cancel", exact: true }))
    await sketch.waitFor()
    await click(page, button(page, "Delete feature"))
    await click(page, confirmation.getByRole("button", { name: "Confirm deletion" }))
    const missing = tree.getByRole("button", { name: "Extrusion · missing input", exact: true })
    await missing.waitFor()
    expect(await sketch.count()).toBe(0)
    await click(page, missing)
    await page.getByText("Missing input · Rectangle sketch", { exact: true }).waitFor()
    await click(page, button(page, "Undo"))
    await sketch.waitFor()
    await page.getByText("Volume 48000.000 mm³", { exact: true }).waitFor()
    await click(page, button(page, "Redo"))
    await missing.waitFor()
  }, 1000)
}, 120_000)

test("open the model browser on a narrow screen and select a saved feature", async () => {
  await editor(async (page) => {
    await click(page, button(page, "Box"))
    await click(page, button(page, "Create body"))
    await button(page, "Hide Body1").waitFor()
    await page.setViewportSize({ width: 390, height: 844 })
    const toggle = button(page, "Model browser")
    await click(page, toggle)
    const tree = page.getByRole("group", { name: "Model tree", exact: true })
    const feature = tree.getByRole("button", { name: "Box1", exact: true })
    const sheet = await tree.boundingBox()
    if (!sheet) throw new Error("The model browser has no rendered bounds")
    await page.mouse.move(sheet.x + sheet.width / 2, sheet.y + sheet.height / 2)
    await page.mouse.wheel(0, 400)
    await page.waitForFunction(
      ([panel, row]) => {
        if (!panel || !row) return false
        const bounds = panel.getBoundingClientRect()
        const center = row.getBoundingClientRect().y + row.getBoundingClientRect().height / 2
        return center >= bounds.top && center <= bounds.bottom
      },
      [await tree.elementHandle(), await feature.elementHandle()],
    )
    await click(page, feature)
    await page.getByText("Feature properties", { exact: true }).waitFor()
    expect(await tree.count()).toBe(0)
    await click(page, toggle)
    await tree.waitFor()
  })
}, 90_000)
