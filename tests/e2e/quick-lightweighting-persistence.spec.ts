import { createSolids, saved } from "./authored-parts-ui-support"
import { expect, test } from "./fixtures"
import { invokeModelCommand, operationChoice } from "./model-command-support"

for (const hidden of [false, true]) {
  test(`saves an open organic mesh from a ${hidden ? "hidden" : "visible"} source and reopens both Parts`, async ({
    page,
  }) => {
    test.setTimeout(180_000)
    await page.goto("/")
    await invokeModelCommand(page, "Primitives", "Box")
    await page
      .getByRole("form", { name: "Create box", exact: true })
      .getByRole("button", { name: "Create box", exact: true })
      .click()
    const source = page.getByRole("treeitem", { name: "Part Box 1", exact: true })
    await expect(source).toBeVisible()
    if (hidden) await page.getByRole("button", { name: "Hide part Box 1", exact: true }).click()
    await invokeModelCommand(page, "Modify", "Quick lightweighting")
    const panel = page.getByRole("region", { name: "Quick lightweighting", exact: true })
    await panel.getByRole("combobox", { name: "Source Part", exact: true }).click()
    await page.getByRole("option", { name: "Box 1", exact: true }).click()
    await operationChoice(panel, "Outer shape").select("open-organic")
    const apply = panel.getByRole("button", { name: "Apply lightweighting", exact: true })
    await expect(apply).toBeEnabled({ timeout: 120_000 })
    await apply.click()
    await expect(panel).toBeHidden({ timeout: 30_000 })
    const result = page.getByRole("treeitem", {
      name: "Part Box 1 — organic lightweighting",
      exact: true,
    })
    await expect(result).toBeVisible()
    await page.reload()
    // Progressive opening lists the Parts before it has rebuilt the reopened organic mesh; the
    // save status leaves "Opening local document…" only once that rebuild settles (~5 s here).
    await saved(page)
    await expect(source).toBeVisible()
    await expect(result).toBeVisible()
    await expect(page.getByRole("status", { name: "Project save status", exact: true })).toHaveText(
      "Saved",
    )
  })
}

test("picks a solid with no planar faces from the viewport", async ({ page }) => {
  await page.goto("/")
  await invokeModelCommand(page, "Primitives", "Sphere")
  const form = page.getByRole("form", { name: "Create sphere", exact: true })
  await form.getByRole("button", { name: "Create sphere", exact: true }).click()
  await expect(page.getByRole("treeitem", { name: "Part Sphere 1", exact: true })).toBeVisible()
  await saved(page)
  await invokeModelCommand(page, "Modify", "Quick lightweighting")
  const panel = page.getByRole("region", { name: "Quick lightweighting", exact: true })
  const picker = panel.getByRole("button", { name: "Pick source Part in 3D" })
  await picker.click()
  await expect(picker).toHaveAttribute("aria-pressed", "true")
  await page.getByRole("region", { name: "3D viewport", exact: true }).locator("canvas").click()
  await expect(picker).toHaveAttribute("aria-pressed", "false")
  await expect(panel.getByRole("combobox", { name: "Source Part", exact: true })).toContainText(
    "Sphere 1",
  )
})

test("switches the Quick source between two current solids and keeps controls aligned", async ({
  page,
}) => {
  await page.goto("/")
  await createSolids(page)
  const filter = page.getByRole("combobox", { name: "Selection filter", exact: true })
  await filter.selectOption("edges")
  await invokeModelCommand(page, "Modify", "Quick lightweighting")
  const panel = page.getByRole("region", { name: "Quick lightweighting", exact: true })
  const source = panel.getByRole("combobox", { name: "Source Part", exact: true })
  await expect(source).toHaveAccessibleDescription(/exact solid Part/)
  for (const name of ["Box 1", "Cylinder 1", "Box 1"]) {
    await source.click()
    await page.getByRole("option", { name, exact: true }).click()
    await expect(source).toContainText(name)
  }
  const picker = panel.getByRole("button", { name: "Pick source Part in 3D" })
  await picker.click()
  await expect(picker).toHaveAttribute("aria-pressed", "true")
  const help = panel.locator('[data-slot="field-help"]')
  await help.click()
  await expect(page.getByRole("dialog").getByText("Skin thickness", { exact: true })).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(help).toBeFocused()
  await expect(picker).toHaveAttribute("aria-pressed", "true")
  await page.keyboard.press("Escape")
  await expect(picker).toHaveAttribute("aria-pressed", "false")
  await source.click()
  await page.getByRole("option", { name: "Cylinder 1", exact: true }).click()
  await picker.click()
  const canvas = page.getByRole("region", { name: "3D viewport", exact: true }).locator("canvas")
  const box = await canvas.boundingBox()
  if (!box) throw new Error("Missing viewport")
  await canvas.click({ position: { x: box.width * 0.52, y: box.height * 0.1 } })
  await expect(picker).toHaveAttribute("aria-pressed", "true")
  await expect(source).toContainText("Cylinder 1")
  await canvas.click({ position: { x: box.width * 0.5, y: box.height * 0.42 } })
  await expect(picker).toHaveAttribute("aria-pressed", "false")
  await expect(source).toContainText("Box 1")
  await expect(filter).toHaveValue("edges")
  await operationChoice(panel, "Outer shape").select("preserve-exterior")
  await expect(panel.getByRole("button", { name: "Apply lightweighting", exact: true })).toHaveText(
    "Apply",
  )
  await expect(panel.getByRole("spinbutton")).toHaveCount(4)
  await expect(panel.locator('[data-slot="field-help"]')).toHaveCount(1)
  await expect(panel.locator('[data-slot="task-panel-footer"] p')).toHaveCount(0)
  for (const role of ["slider", "spinbutton"] as const) {
    const columns = await panel.getByRole(role).evaluateAll((inputs) =>
      inputs.map((input) => {
        const bounds = input.getBoundingClientRect()
        const style = input.ownerDocument.defaultView?.getComputedStyle(input)
        return {
          x: bounds.x,
          width: bounds.width,
          height: bounds.height,
          left: style?.paddingLeft,
          right: style?.paddingRight,
          align: style?.textAlign,
        }
      }),
    )
    expect(columns).toHaveLength(4)
    if (role === "spinbutton") expect(columns[0]?.align).toBe("left")
    for (const column of columns) expect(column).toEqual(columns[0])
  }
  await panel.screenshot({ path: test.info().outputPath("quick.png") })
  await page.emulateMedia({ colorScheme: "light", reducedMotion: "reduce" })
  await page.locator("html").evaluate((root) => root.classList.remove("dark"))
  await page.setViewportSize({ width: 1600, height: 900 })
  const separator = page.getByRole("separator", { name: "Task panel width", exact: true })
  for (let i = 0; i < 13; i++) await separator.press("ArrowLeft")
  await panel.screenshot({ path: test.info().outputPath("wide.png") })
  await panel.locator('[data-slot="field-help"]').click()
  await expect(page.getByRole("dialog").getByText("Skin thickness", { exact: true })).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(panel).toBeVisible()
  await page.setViewportSize({ width: 1024, height: 768 })
  await page.locator("html").evaluate((root) => {
    root.style.zoom = "2"
  })
  await expect(page.locator("#workspace-task")).toHaveAttribute("data-viewport-area", "bottom")
  await panel.getByRole("spinbutton", { name: "Detail" }).scrollIntoViewIfNeeded()
  await expect(panel.getByRole("spinbutton", { name: "Detail" })).toBeVisible()
  expect(await panel.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true)
  await panel.screenshot({ path: test.info().outputPath("zoom.png") })
})
