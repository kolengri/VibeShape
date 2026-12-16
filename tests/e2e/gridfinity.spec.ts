import { openApplicationMenuItem } from "./application-menu-support"
import { saved, saveProject } from "./authored-parts-ui-support"
import { expect, test } from "./fixtures"

for (const kind of ["Open bin", "Divided tray", "Baseplate"]) {
  test(`Gridfinity builds an editable ${kind} and undoes the entire template`, async ({ page }) => {
    test.setTimeout(120000)
    await page.goto("/")
    await saved(page)
    await openApplicationMenuItem(page, "Gridfinity…")
    const dialog = page.getByRole("dialog", { name: "Gridfinity" })
    const apply = dialog.getByRole("button", { name: "Add to project" })
    if (kind !== "Open bin") {
      await dialog.getByRole("combobox", { name: "Template" }).click()
      await page.getByRole("option", { name: kind }).click()
    }
    const columns = dialog.getByRole("spinbutton", { name: "Columns" })
    await columns.fill("2")
    await expect(apply).toBeDisabled()
    await dialog.getByRole("button", { name: "Preview geometry" }).click()
    await expect(dialog.getByText(/editable features/).or(dialog.getByRole("alert"))).toBeVisible({
      timeout: 60000,
    })
    await expect(dialog.getByRole("alert")).toHaveCount(0, { timeout: 1000 })
    const expectedVolume =
      kind === "Baseplate" ? "2,845" : kind === "Divided tray" ? "28,916" : "25,674"
    await expect(dialog.getByText(/editable features/)).toContainText(expectedVolume)
    await expect(apply).toBeEnabled({ timeout: 15000 })
    await apply.click()
    await expect(dialog).not.toBeVisible({ timeout: 30000 })
    await saved(page)
    const {
      project: { snapshot },
    } = await saveProject(page)
    expect(snapshot.parts).toHaveLength(1)
    expect(snapshot.features.length).toBeGreaterThan(6)
    if (kind !== "Baseplate")
      expect(snapshot.variables.find((v) => v.name === "gridHeight")?.expression).toBe("28 mm")
    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await saved(page)
    expect((await saveProject(page)).project.snapshot.features).toHaveLength(0)
  })
}
