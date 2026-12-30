import { readFile } from "node:fs/promises"
import type { Page } from "@playwright/test"
import { openApplicationMenuItem } from "./application-menu-support"
import { expect, test } from "./fixtures"
import { invokeModelCommand } from "./model-command-support"

async function readPreparedStl(page: Page) {
  const download = page.waitForEvent("download")
  await page.getByRole("button", { name: "Download prepared STL" }).click()
  const file = await download
  expect(file.suggestedFilename()).toMatch(/\.stl$/)
  const path = await file.path()
  if (!path) throw new Error("Expected a prepared STL file.")
  await file.saveAs(test.info().outputPath("prepared.stl"))
  const bytes = await readFile(path)
  return Array.from({ length: bytes.readUInt32LE(80) }, (_, i) =>
    Array.from({ length: 3 }, (_, j) =>
      [0, 1, 2].map((axis) => bytes.readFloatLE(96 + i * 50 + j * 12 + axis * 4)),
    ),
  )
}

test("compares solved layers, rotates a disposable copy and exports the chosen angle", async ({
  page,
}) => {
  test.setTimeout(100_000)
  await page.goto("/")
  await expect(
    page
      .getByRole("status", { name: "Project save status", exact: true })
      .filter({ hasText: /^Saved$/ }),
  ).toBeVisible()
  await invokeModelCommand(page, "Primitives", "Box")
  const box = page.getByRole("form", { name: "Create box" })
  await box.getByRole("button", { name: "Create box", exact: true }).click()
  await expect(box).not.toBeVisible()
  await invokeModelCommand(page, "Primitives", "Box")
  await box.getByRole("combobox", { name: "Origin X", exact: true }).fill("80 mm")
  await box.getByRole("button", { name: "Create box", exact: true }).click()
  await expect(box).not.toBeVisible()
  await openApplicationMenuItem(page, "Export geometry…")
  const dialog = page.getByRole("dialog", { name: "Export model" })
  const button = (name: string) => dialog.getByRole("button", { name, exact: true })
  await dialog.getByRole("combobox", { name: "Export scope" }).click()
  await page.getByRole("option", { name: "Box 1", exact: true }).click()
  await button("Prepare print…").click()
  await dialog.getByLabel("Tilt around X (degrees)").fill("0")
  await dialog.getByLabel("Generate experimental breakaway fins").click()
  await button("Generate print preview").click()
  const source = await readPreparedStl(page)
  expect(source).toHaveLength(12)
  const ends = source.flat().map((p) => p[0] ?? 0)
  const facet = (value: number) =>
    String(1 + source.findIndex((triangle) => triangle.every((p) => p[0] === value)))
  await button("Compare print orientations").click()
  const few = dialog.getByRole("button", { name: /Fewest supports/ })
  const strong = dialog.getByRole("button", { name: /Strongest/ })
  await expect(few).toBeEnabled({ timeout: 15000 })
  await expect(dialog.getByText("Model only (X × Y × Z) · 20 × 20 × 20 mm")).toBeVisible()
  await expect(dialog.getByText(/the build volume in this orientation/)).toHaveCount(0)
  await expect(strong).toBeDisabled()
  await expect(button("Download prepared STL")).toHaveCount(0)
  const canvas = dialog.getByLabel("Part orientation, tensile stress and estimated supports")
  await expect(canvas).toBeVisible()
  await expect
    .poll(() => canvas.evaluate((c) => c.getAttribute("data-engine")))
    .toContain("three.js")
  await canvas.click()
  await expect(button("Fix selection")).toBeEnabled()
  await button("Fix selection").click()
  await dialog.getByLabel("Fixed triangle", { exact: true }).fill(facet(Math.min(...ends)))
  await dialog.getByLabel("Loaded triangle", { exact: true }).fill(facet(Math.max(...ends)))
  await button("Analyze layer tension").click()
  await button("Cancel analysis").click()
  await expect(button("Analyze layer tension")).toBeEnabled()
  await button("Analyze layer tension").click()
  await expect(strong).toBeEnabled({ timeout: 45000 })
  await expect(strong).toContainText("100%")
  await strong.click()
  await expect(strong).toHaveAttribute("aria-pressed", "true")
  await dialog.getByRole("button", { name: /Balanced/ }).click()
  await few.click()
  await dialog.getByRole("button", { name: /^Manual/ }).click()
  const tilt = dialog.getByRole("slider", { name: "Tilt X" })
  await canvas.scrollIntoViewIfNeeded()
  const bounds = await canvas.boundingBox()
  if (!bounds) throw new Error("Missing orientation canvas")
  // Frontmost red arc on the initial, unrotated cube.
  const radius = Math.min(bounds.width, bounds.height) * 0.37
  const x = bounds.x + bounds.width / 2 - radius * 0.55
  const y = bounds.y + bounds.height / 2 + radius * 0.35
  await page.mouse.move(x, y)
  await page.mouse.down()
  await page.mouse.move(x, y + 40, { steps: 5 })
  await page.mouse.up()
  await expect(tilt).not.toHaveValue("0")
  await expect(dialog.getByText(/Peak layer tension/)).toBeVisible()
  await page.screenshot({ path: test.info().outputPath("orientation.png") })
  await tilt.press("Home")
  await tilt.press("ArrowRight")
  await tilt.press("ArrowRight")
  await expect(dialog.getByText(/Peak layer tension/)).toBeVisible()
  await expect(tilt).toHaveValue("-179.8")

  await button("Use orientation").click()
  await expect(dialog.getByLabel("Tilt around X (degrees)")).toHaveValue("-179.8")
  const rotated = await readPreparedStl(page)
  expect(rotated).toHaveLength(12)
  const z = (mesh: typeof rotated) => mesh.flat().map((p) => p[2] ?? 0)
  expect(Math.min(...z(rotated))).toBeCloseTo(0, 5)
  expect(Math.max(...z(rotated))).toBeGreaterThan(Math.max(...z(source)))
  const archive = page.waitForEvent("download")
  await button("Download prepared 3MF").click()
  await (await archive).saveAs(test.info().outputPath("prepared.3mf"))
  await button("Close").click()
  await expect(page.getByRole("region", { name: "3D viewport" })).toHaveAttribute(
    "data-rendered-feature-count",
    "2",
  )
})

test("compares the round and square Joint Maker bores under load and invalidates edited loads", async ({
  page,
}) => {
  test.setTimeout(100000)
  await page.goto("/")
  await invokeModelCommand(page, "Modify", "Generative Design")
  const panel = page.getByRole("region", { name: "Generative Design", exact: true })
  await panel.getByRole("button", { name: "Joint Maker" }).click()
  const maker = page.getByRole("dialog", { name: "Joint Maker" })
  await maker.getByRole("button", { name: "Preview geometry" }).click()
  await maker.getByRole("button", { name: "Add to project" }).click()
  await expect(maker).not.toBeVisible({ timeout: 30000 })
  await panel.getByRole("button", { name: "Close", exact: true }).click()
  await openApplicationMenuItem(page, "Export geometry…")
  const dialog = page.getByRole("dialog", { name: "Export model" })
  const button = (name: string) => dialog.getByRole("button", { name, exact: true })
  await button("Prepare print…").click()
  await dialog.getByLabel("Tilt around X (degrees)").fill("0")
  await dialog.getByLabel("Generate experimental breakaway fins").uncheck()
  await button("Generate print preview").click()
  const source = await readPreparedStl(page)
  // Identify the two bore patches on this export, independent of OCCT face order.
  const round = source.findIndex((triangle) =>
    triangle.every(([x = 0, y = 0]) => Math.abs(Math.hypot(x + 27.5, y) - 8.25) < 0.001),
  )
  const square = source.findIndex((triangle) =>
    triangle.every(([x = 0, , z = 0]) => Math.abs(x - 27.5) <= 8.251 && Math.abs(z - 8.25) < 0.001),
  )
  expect(round).toBeGreaterThanOrEqual(0)
  expect(square).toBeGreaterThanOrEqual(0)
  await button("Compare print orientations").click()
  await dialog.getByRole("slider", { name: "Tilt X" }).press("Home")
  await button("Back to preview").click()
  await expect(dialog.getByLabel("Tilt around X (degrees)")).toHaveValue("0")
  await button("Compare print orientations").click()
  await dialog.getByLabel("Fixed triangle", { exact: true }).fill(String(round + 1))
  await dialog.getByLabel("Loaded triangle", { exact: true }).fill(String(square + 1))
  await button("Analyze layer tension").click()
  const balanced = dialog.getByRole("button", { name: /Balanced/ })
  await expect(balanced).toBeEnabled({ timeout: 35000 })
  await balanced.click()
  await expect(balanced).toHaveAttribute("aria-pressed", "true")
  const heat = dialog.getByText(/Peak layer tension/)
  await expect(heat).toBeVisible()
  const peak = async () => Number((await heat.innerText()).match(/([\d.]+) MPa/)?.[1])
  const fullLoad = await peak()
  expect(fullLoad).toBeGreaterThan(0)
  await dialog
    .getByLabel("Part orientation, tensile stress and estimated supports")
    .scrollIntoViewIfNeeded()
  await page.screenshot({ path: test.info().outputPath("joint.png") })
  await dialog.getByLabel("Force Z (N)").fill("-10")
  await expect(heat).toHaveCount(0)
  await expect(balanced).toBeDisabled()
  await button("Analyze layer tension").click()
  await expect(balanced).toBeEnabled({ timeout: 35000 })
  await balanced.click()
  await expect(balanced).toHaveAttribute("aria-pressed", "true")
  expect((await peak()) / fullLoad).toBeCloseTo(0.5, 2)
  const tilt = await dialog.getByRole("slider", { name: "Tilt X" }).inputValue()
  expect(Math.abs(Number(tilt))).toBe(90)
  await button("Use orientation").click()
  await expect(dialog.getByLabel("Tilt around X (degrees)")).toHaveValue(tilt)
  const rotated = await readPreparedStl(page)
  expect(rotated).toHaveLength(source.length)
  // The original Z-axis bore now runs along Y. Check the exported surface, not just the form.
  for (const [x = 0, , z = 0] of rotated[round] ?? [])
    expect(Math.hypot(x + 27.5, z - 16.5)).toBeCloseTo(8.25, 3)
  const archive = page.waitForEvent("download")
  await button("Download prepared 3MF").click()
  await (await archive).saveAs(test.info().outputPath("balanced.3mf"))
})
