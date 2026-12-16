import { readFile } from "node:fs/promises"
import { readAuthoredVShape } from "../../packages/formats/src/vshape"
import { openApplicationMenuItem } from "./application-menu-support"
import { createEditorProject, expect, test } from "./fixtures"
import { invokeModelCommand, operationChoice } from "./model-command-support"
import { confirmSketchPlane, drawRectangle } from "./sketch-helpers"
import { closeVariablesDialog } from "./variables-ui-support"

test("edits a variable-driven hole pattern through preview, undo, and native reopen", async ({
  page,
  browser,
}) => {
  test.setTimeout(180_000)
  await page.setViewportSize({ width: 1024, height: 900 })
  await page.goto("/")
  const saved = page.getByRole("status", { name: "Project save status", exact: true })
  await expect(saved).toHaveText("Saved")
  const variableTree = page.getByRole("treeitem", { name: "Variables", exact: true })
  await variableTree.click()
  await page.getByRole("button", { name: "Add variable", exact: true }).click()
  await page.getByRole("textbox", { name: "Variable name", exact: true }).fill("pitch")
  const expression = page.getByRole("combobox", { name: "Variable expression", exact: true })
  const saveVariables = page.getByRole("button", { name: "Apply variables", exact: true })
  await expression.fill("20 mm")
  await saveVariables.click()
  await closeVariablesDialog(page)

  const toolbar = page.getByRole("toolbar", { name: "Model commands" })
  const viewport = page.getByRole("region", { name: "3D viewport" })
  await invokeModelCommand(page, "Primitives", "Box")
  const box = page.getByRole("form", { name: "Create box" })
  for (const name of ["Width", "Depth"])
    await box.getByRole("combobox", { name, exact: true }).fill("300 mm")
  await box.getByRole("combobox", { name: "Height", exact: true }).fill("20 mm")
  await box.getByRole("button", { name: "Create box", exact: true }).click()
  await expect(box).toHaveCount(0)
  await toolbar.getByRole("button", { name: "Create sketch", exact: true }).click()
  await confirmSketchPlane(page)
  await drawRectangle(page)
  await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

  await invokeModelCommand(page, "Modify", "Hole")
  const form = page.getByRole("form", { name: "Hole", exact: true })
  const create = form.getByRole("button", { name: "Create hole", exact: true })
  await form.getByRole("checkbox", { name: "Linear pattern", exact: true }).check()
  await expect(create).toBeDisabled()
  await form.getByRole("checkbox", { name: "Point 1", exact: true }).check()
  await form.getByRole("checkbox", { name: "Point 2", exact: true }).check()
  await expect(create).toBeDisabled()
  await form.getByRole("checkbox", { name: "Point 2", exact: true }).uncheck()
  await operationChoice(form, "End condition").select("through-all")
  const pitch = form.getByRole("combobox", { name: "Pitch", exact: true })
  await pitch.fill("1000 mm")
  await expect(viewport).toHaveAttribute("data-preview-status", "error", { timeout: 30_000 })
  await expect(create).toBeDisabled()
  await pitch.fill("#pitch")
  await expect(form.getByText("3 holes · 40 mm center-to-center span")).toBeVisible()
  await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 30_000 })
  await form.getByRole("checkbox", { name: "Second pattern direction", exact: true }).check()
  const secondAngle = form.getByRole("combobox", { name: "Second pattern angle", exact: true })
  await secondAngle.fill("0 deg")
  await expect(create).toBeDisabled()
  await secondAngle.fill("90 deg")
  await form.getByRole("combobox", { name: "Second pitch", exact: true }).fill("15 mm")
  await expect(form.getByText("6 holes · 40 mm by 15 mm center-to-center spans")).toBeVisible()
  await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 30_000 })
  await create.click()
  await expect(form).toHaveCount(0)
  await invokeModelCommand(page, "Inspect", "Measure")
  const metrics = page.getByRole("complementary", { name: "Measure", exact: true })
  const metric = (name: string) =>
    metrics.getByText(name, { exact: true }).locator("..").locator("dd")
  const volume = 300 * 300 * 20 - 6 * Math.PI * 2.5 ** 2 * 20
  await expect(metric("Volume")).toHaveText(
    `${new Intl.NumberFormat("en-US", { maximumFractionDigits: 4 }).format(volume)} mm³`,
  )
  await expect(metric("Solids")).toHaveText("1")
  await metrics.getByRole("button", { name: "Close", exact: true }).click()

  const hole = page.getByRole("treeitem", { name: "Hole 1", exact: true })
  const edit = page.getByRole("form", { name: "Edit hole", exact: true })
  const editPitch = edit.getByRole("combobox", { name: "Pitch", exact: true })
  await hole.click()
  await expect(editPitch).toHaveValue("#pitch")
  await editPitch.fill("#pitch + 5 mm")
  await expect(edit.getByText("6 holes · 50 mm by 15 mm center-to-center spans")).toBeVisible()
  await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 30_000 })
  await edit.getByRole("button", { name: "Update hole", exact: true }).click()
  await expect(edit).toHaveCount(0)
  await toolbar.getByRole("button", { name: "Undo", exact: true }).click()
  await hole.click()
  await expect(editPitch).toHaveValue("#pitch")
  await edit.getByRole("button", { name: "Cancel", exact: true }).click()

  await variableTree.click()
  await expression.fill("16 mm")
  await saveVariables.click()
  await closeVariablesDialog(page)
  await expect(saved).toHaveText("Saved")
  await hole.click()
  await expect(edit.getByText("6 holes · 32 mm by 15 mm center-to-center spans")).toBeVisible()
  await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 30_000 })
  await edit.getByRole("button", { name: "Cancel", exact: true }).click()

  const downloading = page.waitForEvent("download")
  await openApplicationMenuItem(page, "Save project (.vshape)")
  const download = await downloading
  const file = await download.path()
  if (!file) throw new Error("Expected the native hole pattern backup.")
  const buffer = await readFile(file)
  const archive = await readAuthoredVShape(new Uint8Array(buffer))
  if (!archive.ok || archive.value.version !== 3)
    throw new Error("Expected replay-proven Hole pattern history.")
  const feature = archive.value.project.snapshot.features.find(({ label }) => label === "Hole 1")
  expect(feature).toMatchObject({
    type: { schemaVersion: 5 },
    parameters: {
      pointIds: [expect.any(String)],
      pattern: { first: { pitch: { source: { expression: "#pitch" } } } },
    },
  })

  const reopened = await browser.newContext()
  try {
    const restored = await reopened.newPage()
    await restored.goto(new URL(page.url()).origin)
    await createEditorProject(restored)
    await openApplicationMenuItem(restored, "Projects")
    await restored.getByLabel("Choose VibeShape project file").setInputFiles({
      name: download.suggestedFilename(),
      mimeType: "application/octet-stream",
      buffer,
    })
    const restoredHole = restored.getByRole("treeitem", { name: "Hole 1", exact: true })
    await expect(restoredHole).toBeVisible({ timeout: 30_000 })
    await restoredHole.click()
    const restoredEdit = restored.getByRole("form", { name: "Edit hole", exact: true })
    await expect(restoredEdit.getByRole("combobox", { name: "Pitch", exact: true })).toHaveValue(
      "#pitch",
    )
    await expect(
      restoredEdit.getByText("6 holes · 32 mm by 15 mm center-to-center spans"),
    ).toBeVisible()
    await expect(restored.getByRole("region", { name: "3D viewport" })).toHaveAttribute(
      "data-preview-status",
      "ready",
      { timeout: 30_000 },
    )
  } finally {
    await reopened.close()
  }
})
