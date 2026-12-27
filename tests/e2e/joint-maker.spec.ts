import { saved, saveProject } from "./authored-parts-ui-support"
import { expect, test } from "./fixtures"
import { invokeModelCommand, operationChoice } from "./model-command-support"

test("creates an editable connector from an empty project and seeds the BESO interfaces", async ({
  page,
}) => {
  test.setTimeout(180000)
  await page.goto("/")
  await saved(page)
  await invokeModelCommand(page, "Modify", "Generative Design")
  const panel = page.getByRole("region", { name: "Generative Design", exact: true })
  await panel.getByRole("button", { name: "Joint Maker" }).click({ timeout: 10000 })
  const dialog = page.getByRole("dialog", { name: "Joint Maker" })
  const apply = dialog.getByRole("button", { name: "Add to project" })
  const width = dialog.getByLabel("Bridge width")
  await width.fill("-1")
  await expect(dialog.getByRole("button", { name: "Preview geometry" })).toBeDisabled()
  await width.fill("22")
  await dialog.getByRole("button", { name: "Preview geometry" }).click()
  await expect(apply).toBeEnabled({ timeout: 30000 })
  await apply.click()
  await expect(dialog).not.toBeVisible({ timeout: 30000 })
  await saved(page)
  await expect(panel.getByText(/Check the highlighted interfaces/)).toBeVisible()
  await operationChoice(panel, "Optimization method").expectValue("beso")
  await panel.getByRole("combobox", { name: "Material preset" }).click()
  await page.getByRole("option", { name: "PLA — Prusament" }).click()
  const generate = panel.getByRole("button", { name: "Generate alternatives", exact: true })
  await expect(generate).toBeEnabled()
  await generate.click()
  await expect(panel.getByText("Pareto candidate", { exact: true })).toBeVisible({
    timeout: 120000,
  })
  await panel.getByRole("button", { name: "Close", exact: true }).click()
  const {
    project: { snapshot },
  } = await saveProject(page)
  expect(snapshot.parts.filter((part) => !part.consumedBy)).toHaveLength(1)
  expect(snapshot.features.length).toBeGreaterThan(6)
  await page.getByRole("button", { name: "Undo", exact: true }).click()
  await saved(page)
  expect((await saveProject(page)).project.snapshot.features).toHaveLength(0)
})
