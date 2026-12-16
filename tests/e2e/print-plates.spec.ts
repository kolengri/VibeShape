import { readFile } from "node:fs/promises"
import type { Locator, Page } from "@playwright/test"
import { parseGeometryImport } from "../../packages/formats/src/import"
import { openApplicationMenuItem } from "./application-menu-support"
import { expect, test } from "./fixtures"
import { invokeModelCommand } from "./model-command-support"

async function openPlates(page: Page) {
  await openApplicationMenuItem(page, "Print plates…")
  return page.getByRole("dialog", { name: "Print plates", exact: true })
}

async function assignPart(dialog: Locator, name: string) {
  await dialog.getByLabel("Part to assign", { exact: true }).selectOption({ label: name })
  await dialog.getByRole("button", { name: "Assign part", exact: true }).click()
}

test("preserves two print layouts in a native backup and exports the selected 3MF placement", async ({
  page,
  browser,
}) => {
  test.setTimeout(120_000)
  await page.goto("/")
  for (let index = 1; index <= 2; index += 1) {
    await invokeModelCommand(page, "Primitives", "Box")
    await page.getByRole("combobox", { name: "Width", exact: true }).fill("20 mm")
    await page.getByRole("combobox", { name: "Depth", exact: true }).fill("10 mm")
    await page.getByRole("combobox", { name: "Height", exact: true }).fill("5 mm")
    await page.getByRole("button", { name: "Create box", exact: true }).click()
    await expect(page.getByRole("treeitem", { name: `Box ${index}`, exact: true })).toBeVisible()
  }
  const plates = await openPlates(page)
  await plates.getByRole("button", { name: "Add plate", exact: true }).click()
  await plates.getByLabel("Plate name", { exact: true }).fill("Housing")
  await assignPart(plates, "Box 1")
  await plates.getByLabel("X (mm)", { exact: true }).fill("25")
  await plates.getByLabel("Y (mm)", { exact: true }).fill("-15")
  await plates.getByLabel("Rotate Z (°)", { exact: true }).fill("90")
  await assignPart(plates, "Box 2")
  await plates
    .getByRole("group", { name: "Box 2", exact: true })
    .getByLabel("X (mm)", { exact: true })
    .fill("-25")
  await plates.getByRole("button", { name: "Add plate", exact: true }).click()
  await plates.getByLabel("Plate name", { exact: true }).fill("Spare")
  await plates.getByLabel("Bed width (mm)", { exact: true }).fill("12")
  await assignPart(plates, "Box 2")
  await expect(plates.getByText("Outside the print volume in the preview: Box 2")).toBeVisible()
  await plates.getByRole("button", { name: "Save plates", exact: true }).click()
  const exportPlate = plates.getByRole("button", { name: "Export plate (.3mf)", exact: true })
  await exportPlate.click()
  await expect(plates.getByText(/Box 2 falls outside the saved print bed/)).toBeVisible()
  await plates.getByLabel("Print plate", { exact: true }).selectOption({ label: "Housing" })
  const started = page.waitForEvent("download")
  await exportPlate.click()
  const printed = await started
  const printedPath = test.info().outputPath("housing.3mf")
  await printed.saveAs(printedPath)
  const model = await parseGeometryImport({ format: "3mf", bytes: await readFile(printedPath) })
  if (!model.ok || model.geometry.kind !== "triangle-mesh") throw new Error(JSON.stringify(model))
  expect(model.geometry.meshes).toHaveLength(2)
  const vertices = model.geometry.meshes[0]?.vertices ?? []
  expect(Math.min(...vertices.map(([x]) => x))).toBeCloseTo(130)
  expect(Math.max(...vertices.map(([x]) => x))).toBeCloseTo(140)
  expect(Math.min(...vertices.map(([, y]) => y))).toBeCloseTo(85)
  expect(Math.max(...vertices.map(([, y]) => y))).toBeCloseTo(105)
  expect(Math.min(...vertices.map(([, , z]) => z))).toBeCloseTo(0)
  expect(Math.min(...(model.geometry.meshes[1]?.vertices ?? []).map(([x]) => x))).toBeCloseTo(75)
  await plates.getByRole("button", { name: "Close", exact: true }).last().click()
  const downloadingBackup = page.waitForEvent("download")
  await openApplicationMenuItem(page, "Save project (.vshape)")
  const backupPath = test.info().outputPath("plates.vshape")
  await (await downloadingBackup).saveAs(backupPath)
  const fresh = await browser.newContext()
  try {
    const reopened = await fresh.newPage()
    await reopened.goto(new URL("/", page.url()).href)
    await expect(
      reopened.getByRole("button", { name: "Choose .vshape file", exact: true }),
    ).toBeEnabled()
    await reopened.getByLabel("Choose VibeShape project file").setInputFiles(backupPath)
    await expect(reopened.getByRole("treeitem", { name: "Box 2", exact: true })).toBeVisible({
      timeout: 30_000,
    })
    const restored = await openPlates(reopened)
    await expect(restored.getByLabel("Plate name", { exact: true })).toHaveValue("Housing")
    const box = restored.getByRole("group", { name: "Box 1", exact: true })
    await expect(box.getByLabel("X (mm)", { exact: true })).toHaveValue("25")
    await expect(box.getByLabel("Y (mm)", { exact: true })).toHaveValue("-15")
    await expect(box.getByLabel("Rotate Z (°)", { exact: true })).toHaveValue("90")
    await expect(
      restored
        .getByRole("group", { name: "Box 2", exact: true })
        .getByLabel("X (mm)", { exact: true }),
    ).toHaveValue("-25")
    await restored.getByLabel("Print plate", { exact: true }).selectOption({ label: "Spare" })
    await expect(restored.getByLabel("Bed width (mm)", { exact: true })).toHaveValue("12")
    await expect(restored.getByRole("group", { name: "Box 2", exact: true })).toBeVisible()
    await expect(restored.getByText("Outside the print volume in the preview: Box 2")).toBeVisible()
  } finally {
    await fresh.close()
  }
})
