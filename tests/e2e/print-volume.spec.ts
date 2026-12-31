import type { Page } from "@playwright/test"
import { openApplicationMenuItem } from "./application-menu-support"
import { saved, saveProject } from "./authored-parts-ui-support"
import { expect, test } from "./fixtures"
import { invokeModelCommand } from "./model-command-support"

async function configurePrinter(page: Page, margin = 0) {
  await page.goto("/")
  await expect(
    page
      .getByRole("status", { name: "Project save status", exact: true })
      .filter({ hasText: /^Saved$/ }),
  ).toBeVisible()
  await openApplicationMenuItem(page, "Settings…")
  const settings = page.getByRole("dialog", { name: "Settings", exact: true })
  await settings.getByRole("tab", { name: "Printer build volume", exact: true }).click()
  await settings.getByLabel("Bed width X (mm)").fill("30")
  await settings.getByLabel("Bed depth Y (mm)").fill("30")
  await settings.getByLabel("Maximum print height Z (mm)").fill("25")
  if (margin) await settings.getByLabel("Bed edge margin (mm)").fill(String(margin))
  await settings.getByRole("button", { name: "Apply printer profile" }).click()
  await expect(settings.getByLabel("Show printer bed and height envelope")).toBeChecked()
  await settings.getByRole("button", { name: "Done", exact: true }).click()
}

test("compares seated dimensions and printer margins before applying an orientation", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1024, height: 768 })
  await page.emulateMedia({ reducedMotion: "reduce" })
  await configurePrinter(page, 5)
  await invokeModelCommand(page, "Primitives", "Box")
  const box = page.getByRole("form", { name: "Create box" })
  await box.getByRole("button", { name: "Create box", exact: true }).click()
  await expect(box).toBeHidden()
  await openApplicationMenuItem(page, "Export geometry…")
  const dialog = page.getByRole("dialog", { name: "Export model" })
  const button = (name: string | RegExp) => dialog.getByRole("button", { name })
  await button("Prepare print…").click()
  await dialog.getByLabel("Tilt around X (degrees)").fill("45")
  await dialog.getByLabel("Generate experimental breakaway fins").uncheck()
  await button("Generate print preview").click()
  await button("Compare print orientations").click()
  const comparison = dialog.getByRole("region", { name: "Compare print orientations" })
  const size = comparison.getByRole("status").filter({ hasText: "Model only" })
  const manual = button(/^Manual/)
  const fewest = button(/^Fewest supports/)
  await expect(size).toContainText("20 × 28.28 × 28.28 mm")
  await expect(manual).toContainText("Outside build volume")
  await expect(fewest).not.toContainText("Outside build volume")
  await expect(comparison.getByText("Bed margin of 5 mm on each side")).toBeVisible()
  await expect(comparison.getByText("Y lower boundary: exceeds by 4.14 mm")).toBeVisible()
  await expect(comparison.getByText("Z upper boundary: exceeds by 3.28 mm")).toBeVisible()
  await expect(button("Use orientation")).toBeEnabled()
  for (const zoom of [1, 2]) {
    await page.locator("html").evaluate((html, scale) => {
      html.classList.toggle("dark", scale === 1)
      html.style.zoom = String(scale)
    }, zoom)
    await size.scrollIntoViewIfNeeded()
    expect(await comparison.evaluate((panel) => panel.scrollWidth <= panel.clientWidth)).toBe(true)
    await page.screenshot({ path: test.info().outputPath(`orientation-fit-${zoom}x.png`) })
  }
  await page.locator("html").evaluate((html) => {
    html.style.zoom = ""
  })
  await fewest.click()
  await expect(size).toContainText("20 × 20 × 20 mm")
  await expect(comparison.getByText("Within the build volume in this orientation")).toBeVisible()
  await expect(comparison.getByText(/exceeds by/)).toHaveCount(0)
  await manual.click()
  await expect(size).toContainText("20 × 28.28 × 28.28 mm")
  await comparison.getByRole("slider", { name: "Tilt X" }).press("Home")
  await expect(size).toContainText("20 × 20 × 20 mm")
  await expect(manual).not.toContainText("Outside build volume")
  await button("Back to preview").click()
  await expect(dialog.getByLabel("Tilt around X (degrees)")).toHaveValue("45")
})

test("checks current CAD placement and a rotated print copy against a persistent printer profile", async ({
  page,
}) => {
  await configurePrinter(page)
  const toolbar = page.getByRole("toolbar", { name: "Model commands" })
  await invokeModelCommand(page, "Primitives", "Box")
  const box = page.getByRole("form", { name: "Create box" })
  await box.getByRole("combobox", { name: "Width", exact: true }).fill("40 mm")
  await box.getByRole("combobox", { name: "Depth", exact: true }).fill("20 mm")
  await box.getByRole("combobox", { name: "Height", exact: true }).fill("30 mm")
  await box.getByRole("button", { name: "Create box", exact: true }).click()
  const viewport = page.getByRole("region", { name: "3D viewport" })
  await expect(viewport.getByText("Outside the build volume in this orientation")).toBeVisible()
  await expect(viewport.getByText("Z upper boundary: exceeds by 5.00 mm")).toBeVisible()
  await saved(page)
  await page.reload()
  await expect(viewport.getByText("Custom printer: 30 × 30 × 25 mm")).toBeVisible()
  await page.screenshot({ path: test.info().outputPath("main-print-bed.png") })
  // Saved Undo survives reload (ADR-0125), so prove that print preparation adds no document
  // revision, journal event or Undo step by comparing the saved project before and after.
  const beforePrint = await saveProject(page)
  const undo = toolbar.getByRole("button", { name: "Undo", exact: true })
  const redo = toolbar.getByRole("button", { name: "Redo", exact: true })
  await expect(undo).toBeEnabled()
  await expect(redo).toBeDisabled()
  await openApplicationMenuItem(page, "Export geometry…")
  const exportDialog = page.getByRole("dialog", { name: "Export model" })
  await exportDialog.getByRole("button", { name: "Prepare print…" }).click()
  await exportDialog.getByLabel("Tilt around X (degrees)").fill("0")
  await exportDialog.getByLabel("Generate experimental breakaway fins").uncheck()
  await exportDialog.getByRole("button", { name: "Generate print preview" }).click()
  await expect(exportDialog.getByText("X upper boundary: exceeds by 5.00 mm")).toBeVisible()
  await expect(exportDialog.getByText("X lower boundary: exceeds by 5.00 mm")).toBeVisible()
  await exportDialog.getByLabel("Rotate on bed around Z (degrees)").fill("90")
  await expect(
    exportDialog.getByRole("button", { name: "Download prepared 3MF" }),
  ).not.toBeVisible()
  await exportDialog.getByRole("button", { name: "Generate print preview" }).click()
  await expect(exportDialog.getByText("Y upper boundary: exceeds by 5.00 mm")).toBeVisible()
  await expect(exportDialog.getByText("X upper boundary: exceeds by 5.00 mm")).not.toBeVisible()
  await expect(exportDialog.getByText(/1 body · 0 fins/)).toBeVisible()
  await exportDialog.getByRole("button", { name: "Fit preview", exact: true }).click()
  await page.screenshot({ path: test.info().outputPath("print-bed-dark.png") })
  await page.locator("html").evaluate((element) => element.classList.remove("dark"))
  await page.screenshot({ path: test.info().outputPath("print-bed-light.png") })
  const printCanvas = exportDialog.getByLabel("Prepared print model and breakaway fins")
  const area = await printCanvas.boundingBox()
  if (!area) throw new Error("Print preview canvas has no bounds.")
  await printCanvas.click({ position: { x: area.width / 2, y: area.height * 0.32 } })
  const layFace = exportDialog.getByRole("button", { name: "Lay selected face on bed" })
  await expect(layFace).toBeEnabled()
  await layFace.click()
  await expect(exportDialog.getByLabel("Rotate on bed around Z (degrees)")).toHaveValue("0")
  await expect(
    exportDialog.getByText("Prepared bounds: 40.00 × 20.00 × 30.00 mm.", { exact: false }),
  ).toBeVisible()

  await exportDialog.getByRole("button", { name: "Close", exact: true }).click()
  await expect(page.getByRole("button", { name: "Actions for Box 1" })).toBeVisible()
  const afterPrint = await saveProject(page)
  expect(afterPrint.project.snapshot.revision).toBe(beforePrint.project.snapshot.revision)
  expect(afterPrint.project.versionedEvents).toHaveLength(
    beforePrint.project.versionedEvents.length,
  )
  await expect(redo).toBeDisabled()
  await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1")
  await page.getByRole("treeitem", { name: "Box 1", exact: true }).click()
  const original = page.getByRole("form", { name: "Edit box" })
  await expect(original.getByRole("combobox", { name: "Width", exact: true })).toHaveValue("40 mm")
  await expect(original.getByRole("combobox", { name: "Depth", exact: true })).toHaveValue("20 mm")
  await expect(original.getByRole("combobox", { name: "Height", exact: true })).toHaveValue("30 mm")
})
