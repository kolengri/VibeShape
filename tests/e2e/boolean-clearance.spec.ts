import { openProject, saved, saveProject } from "./authored-parts-ui-support"
import { expect, test } from "./fixtures"
import { invokeModelCommand } from "./model-command-support"

test("previews an editable fit gap and retains the original tool through undo and native reopen", async ({
  page,
}) => {
  test.setTimeout(90_000)
  await page.goto("/")
  await saved(page)
  const viewport = page.getByRole("region", { name: "3D viewport" })
  const toolbar = page.getByRole("toolbar", { name: "Model commands" })

  await invokeModelCommand(page, "Primitives", "Box")
  await page
    .getByRole("form", { name: "Create box" })
    .getByRole("button", { name: "Create box", exact: true })
    .click()
  await expect(page.getByRole("treeitem", { name: "Box 1", exact: true })).toBeVisible({
    timeout: 20_000,
  })
  await invokeModelCommand(page, "Primitives", "Cylinder")
  const cylinder = page.getByRole("form", { name: "Create cylinder" })
  await cylinder.getByRole("combobox", { name: "Radius" }).fill("5 mm")
  await cylinder.getByRole("combobox", { name: "Height" }).fill("60 mm")
  await cylinder.getByRole("checkbox", { name: "Center height about placement origin" }).check()
  await cylinder.getByRole("button", { name: "Create cylinder", exact: true }).click()
  await expect(page.getByRole("treeitem", { name: "Cylinder 1", exact: true })).toBeVisible()
  const baseline = (await saveProject(page)).project.snapshot
  const originalTool = baseline.features.find(({ label }) => label === "Cylinder 1")
  expect(originalTool).toBeDefined()

  await invokeModelCommand(page, "Modify", "Subtract")
  const create = page.getByRole("form", { name: "Subtract solids" })
  const createGap = create.getByRole("spinbutton", { name: "Fit clearance (mm)" })
  const apply = create.getByRole("button", { name: "Subtract", exact: true })
  await expect(createGap).toHaveValue("0")
  await createGap.fill("100")
  await expect(viewport).toHaveAttribute("data-preview-status", "error", { timeout: 20_000 })
  await expect(apply).toBeDisabled()
  await expect(page.getByRole("treeitem", { name: "Subtract 1", exact: true })).toHaveCount(0)
  await create.getByRole("checkbox", { name: "Keep tool solid" }).check()
  await createGap.fill("0.2")
  await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 20_000 })
  await apply.click()
  const subtraction = page.getByRole("treeitem", { name: "Subtract 1", exact: true })
  await expect(subtraction).toBeVisible()
  await expect(viewport).toHaveAttribute("data-rendered-feature-count", "2")

  const readGap = async () => {
    await subtraction.click()
    return page.getByRole("form", { name: "Edit subtraction" })
  }
  const edit = await readGap()
  const editGap = edit.getByRole("spinbutton", { name: "Fit clearance (mm)" })
  await expect(editGap).toHaveValue("0.2")
  await editGap.fill("0.45")
  await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 20_000 })
  await edit.getByRole("button", { name: "Update subtraction", exact: true }).click()
  await expect(edit).not.toBeVisible()
  await toolbar.getByRole("button", { name: "Undo", exact: true }).click()
  await readGap()
  await expect(editGap).toHaveValue("0.2")
  await edit.getByRole("button", { name: "Cancel", exact: true }).click()
  await toolbar.getByRole("button", { name: "Redo", exact: true }).click()

  const archive = await saveProject(page)
  expect(archive.project.snapshot.features.find(({ label }) => label === "Cylinder 1")).toEqual(
    originalTool,
  )
  expect(
    archive.project.snapshot.features.find(({ label }) => label === "Subtract 1"),
  ).toMatchObject({
    type: { schemaVersion: 3 },
    parameters: { clearanceMm: 0.45, keepTools: true },
  })
  await openProject(page, archive)
  await expect(viewport).toHaveAttribute("data-rendered-feature-count", "2", { timeout: 20_000 })
  await readGap()
  await expect(editGap).toHaveValue("0.45")
  await expect(edit.getByRole("checkbox", { name: "Keep tool solid" })).toBeChecked()
  await editGap.fill("0")
  await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 20_000 })
  await edit.getByRole("button", { name: "Update subtraction", exact: true }).click()
  await expect(edit).not.toBeVisible()
  const nominal = (await saveProject(page)).project.snapshot.features.find(
    ({ label }) => label === "Subtract 1",
  )
  expect(nominal).toMatchObject({ type: { schemaVersion: 2 } })
  expect(nominal?.parameters).not.toHaveProperty("clearanceMm")
})
