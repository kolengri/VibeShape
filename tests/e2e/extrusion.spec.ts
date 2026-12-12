import type { Locator, Page } from "@playwright/test"
import { saved, saveProject } from "./authored-parts-ui-support"
import { expect, test } from "./fixtures"
import { expandHistoryDetails, invokeModelCommand } from "./model-command-support"
import { resultOperationLabels } from "./result-operation-helpers"
import {
  clickSavedProfileInViewport,
  confirmSketchPlane,
  drawRectangle,
  fitIsometricView,
  selectSketchTool,
  unobscuredDrawingBounds,
} from "./sketch-helpers"

function extrudeCommand(page: Page) {
  return page
    .getByRole("toolbar", { name: "Model commands" })
    .getByRole("button", { name: "Extrude", exact: true })
}

type ProfileRectangle = readonly [number, number, number, number]

async function drawProfileRectangles(page: Page, rectangles: readonly ProfileRectangle[]) {
  const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
  for (const [startX, startY, endX, endY] of rectangles) {
    await page.keyboard.press("Escape")
    await selectSketchTool(page, "Rectangle tools", "Rectangle G")
    const bounds = await drawing.boundingBox()
    if (!bounds) throw new Error("The editable sketch canvas is not visible.")
    // Locator clicks verify that the SVG receives each corner through overlaid workspace chrome.
    await drawing.click({ position: { x: bounds.width * startX, y: bounds.height * startY } })
    await drawing.click({ position: { x: bounds.width * endX, y: bounds.height * endY } })
  }
  await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(8)
}

async function drawTwoSeparatedProfiles(page: Page) {
  await drawProfileRectangles(page, [
    [0.28, 0.62, 0.4, 0.38],
    [0.6, 0.62, 0.72, 0.38],
  ])
}

async function drawTwoProfilesForDefaultBox(page: Page) {
  await drawProfileRectangles(page, [
    [0.35, 0.7, 0.65, 0.3],
    [0.66, 0.56, 0.76, 0.44],
  ])
}

async function drawTwoProfilesInsideDefaultBox(page: Page) {
  await drawProfileRectangles(page, [
    [0.455, 0.54, 0.48, 0.46],
    [0.52, 0.54, 0.545, 0.46],
  ])
}

async function clearExtrusionProfiles(form: Locator) {
  const removals = form.getByRole("button", { name: /^Remove Sketch \d+ · Profile \d+$/ })
  while (await removals.count()) await removals.first().click()
}

async function extrusionFormRetention(form: Locator) {
  const node = await form.elementHandle()
  if (!node) throw new Error("The populated extrusion form is not mounted.")
  return async (distance: string) => {
    expect(await form.evaluate((current, original) => current === original, node)).toBe(true)
    await expect(form.getByRole("combobox", { name: "Distance", exact: true })).toHaveValue(
      distance,
    )
  }
}

async function closeVariablesDialog(page: Page) {
  const dialog = page.getByRole("dialog", { name: "Variables", exact: true })
  await dialog.getByRole("button", { name: "Done", exact: true }).last().click()
  await expect(dialog).not.toBeVisible()
}

test.describe("selector-backed extrusion", () => {
  test("keeps the 3D depth handle synchronized with exact and symmetric distances", async ({
    page,
  }) => {
    test.setTimeout(120_000)
    await page.setViewportSize({ width: 1440, height: 1000 })
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible({
      timeout: 120_000,
    })
    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawRectangle(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()

    await fitIsometricView(page)
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-sketch-profile-count", "1", {
      timeout: 120_000,
    })
    await clickSavedProfileInViewport(page, "Sketch 1 · Profile 1")
    await extrudeCommand(page).click()

    const form = page.getByRole("form", { name: "Extrude profile" })
    const distance = form.getByRole("combobox", { name: "Distance" })
    await expect(viewport).toHaveAttribute("data-axial-gizmo-feature", /.+/, {
      timeout: 120_000,
    })
    await expect(viewport).toHaveAttribute("data-axial-gizmo-distance", "10")

    const canvas = viewport.locator("canvas")
    const bounds = await canvas.boundingBox()
    if (!bounds) throw new Error("The geometry canvas has no measurable bounds.")
    const handle = {
      x: bounds.x + bounds.width / 2,
      y: bounds.y + bounds.height / 2 - 175,
    }
    await page.mouse.move(handle.x, handle.y)
    await page.mouse.down()
    await page.mouse.move(handle.x, handle.y - 80, { steps: 10 })
    await page.mouse.up()
    await expect(distance).not.toHaveValue("10 mm")
    await expect(distance).toHaveValue(/^[1-9]\d*(?:\.\d)? mm$/)

    await distance.fill("28 mm")
    await expect(viewport).toHaveAttribute("data-axial-gizmo-distance", "28")
    const symmetric = form.getByRole("checkbox", { name: "Extrude symmetrically" })
    await page.emulateMedia({ reducedMotion: "reduce" })
    await expect(symmetric).toHaveCSS("border-radius", "999px")
    const thumb = () =>
      symmetric.evaluate((control) => {
        const view = control.ownerDocument.defaultView
        if (!view) throw new Error("Missing extrusion view")
        const style = view.getComputedStyle(control, "::before")
        return [
          style.borderRadius,
          style.width,
          style.height,
          style.transform,
          style.transitionDuration,
        ]
      })
    expect(await thumb()).toEqual(["50%", "18px", "18px", "none", "0s"])
    await symmetric.press("Space")
    await expect(symmetric).toBeChecked()
    expect(await thumb()).toEqual(["50%", "18px", "18px", "matrix(1, 0, 0, 1, 18, 0)", "0s"])
    await expect(form.getByRole("checkbox", { name: "Reverse first direction" })).toBeDisabled()
    await expect(form.getByRole("button", { name: "Create extrusion", exact: true })).toBeEnabled()
    await symmetric.blur()
    for (const theme of ["light", "dark"]) {
      await page
        .locator("html")
        .evaluate((root, dark) => root.classList.toggle("dark", dark), theme === "dark")
      await form.screenshot({
        animations: "disabled",
        path: test.info().outputPath(`extrude-${theme}.png`),
      })
    }
    await expect(viewport).toHaveAttribute("data-axial-gizmo-distance", "14")

    await form.getByRole("button", { name: "Cancel" }).click()
    await expect(viewport).not.toHaveAttribute("data-axial-gizmo-feature")
  })

  test("starts from an open sketch with every closed profile selected", async ({ page }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible({
      timeout: 120_000,
    })
    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawTwoSeparatedProfiles(page)

    await expect(
      page
        .getByRole("img", { name: "Editable sketch geometry" })
        .locator("[data-sketch-profile-index]"),
    ).toHaveCount(2)

    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(extrudeCommand(page)).toBeEnabled({ timeout: 120_000 })
    await extrudeCommand(page).click()
    const form = page.getByRole("form", { name: "Extrude profile" })

    await expect(form.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
    await expect(form.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-selected-sketch-profile-count", "2")
    await expect(form.getByRole("radio", { name: "New body", exact: true })).toBeEnabled()
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
    await form.getByRole("button", { name: "Create extrusion", exact: true }).click()
    await expect(form).toHaveCount(0, { timeout: 30_000 })

    await expect(page.getByRole("treeitem", { name: "Extrusion 1", exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
      timeout: 120_000,
    })
    await page.getByRole("treeitem", { name: "Extrusion 1", exact: true }).click()
    const editForm = page.getByRole("form", { name: "Edit extrusion" })
    await expect(editForm.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
    await expect(editForm.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-selected-sketch-profile-count", "2")
  })

  for (const operation of ["add", "remove", "intersect"] as const) {
    test(`applies multi-profile ${operation} to one explicit target and reopens the intent`, async ({
      page,
    }) => {
      test.setTimeout(120_000)
      await page.setViewportSize({ width: 1440, height: 1000 })
      await page.goto("/")
      await expect(
        page
          .getByRole("status", { name: "Project save status", exact: true })
          .filter({ hasText: /^Saved$/ }),
      ).toBeVisible({
        timeout: 120_000,
      })
      await invokeModelCommand(page, "Primitives", "Box")
      const boxForm = page.getByRole("form", { name: "Create box" })
      if (operation === "add") {
        await boxForm.getByRole("combobox", { name: "Origin Z" }).fill("-20 mm")
      }
      await boxForm.getByRole("button", { name: "Create box", exact: true }).click()
      await expect(page.getByRole("treeitem", { name: "Box 1", exact: true })).toBeVisible()

      await invokeModelCommand(page, "Create", "Create sketch")
      await confirmSketchPlane(page, "xy")
      if (operation === "add") await drawTwoProfilesInsideDefaultBox(page)
      else await drawTwoProfilesForDefaultBox(page)
      await page.getByRole("button", { name: "Finish sketch" }).click()

      await fitIsometricView(page)
      const viewport = page.getByRole("region", { name: "3D viewport" })
      await expect(viewport).toHaveAttribute("data-rendered-sketch-profile-count", "2", {
        timeout: 120_000,
      })
      await clickSavedProfileInViewport(page, "Sketch 1 · Profile 1")
      await extrudeCommand(page).click()
      const form = page.getByRole("form", { name: "Extrude profile" })
      await clickSavedProfileInViewport(page, "Sketch 1 · Profile 2", true)
      await expect(form.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
      await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
      await form.getByRole("radio", { name: resultOperationLabels[operation], exact: true }).check()
      await expect(form.locator('select[name="targetFeatureId"]')).toHaveValue(/.+/)
      await expect(
        form.getByRole("button", { name: "Select Target body in 3D", exact: true }),
      ).toHaveText("Box 1 · result")
      await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
      await form.getByRole("button", { name: "Create extrusion", exact: true }).click()
      await expect(form).toHaveCount(0, { timeout: 30_000 })

      await expect(page.getByRole("treeitem", { name: "Extrusion 1", exact: true })).toBeVisible()
      await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
      await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
      await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
        timeout: 120_000,
      })
      await page.getByRole("treeitem", { name: "Extrusion 1", exact: true }).click()
      const editForm = page.getByRole("form", { name: "Edit extrusion" })
      await expect(
        editForm.getByRole("radio", { name: resultOperationLabels[operation], exact: true }),
      ).toBeChecked()
      await expect(editForm.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
      await expect(editForm.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
      await expect(
        editForm.getByRole("button", { name: "Select Target body in 3D", exact: true }),
      ).toHaveText("Box 1 · result")

      await editForm.getByRole("button", { name: "Cancel" }).click()
      await page
        .getByRole("complementary", { name: "Model tree", exact: true })
        .getByRole("button", { name: "Show Sketch 1", exact: true })
        .click()
      await expandHistoryDetails(page)
      await page.getByRole("button", { name: "Hide Extrusion 1", exact: true }).click()
      await clickSavedProfileInViewport(page, "Sketch 1 · Profile 1")
      await extrudeCommand(page).click()
      const downstreamForm = page.getByRole("form", { name: "Extrude profile" })
      await clickSavedProfileInViewport(page, "Sketch 1 · Profile 2", true)
      await expandHistoryDetails(page)
      await page.getByRole("button", { name: "Show Extrusion 1", exact: true }).click()
      await expect(downstreamForm.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
      await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
      await downstreamForm
        .getByRole("radio", { name: resultOperationLabels[operation], exact: true })
        .check()
      await expect(
        downstreamForm.getByRole("button", { name: "Select Target body in 3D", exact: true }),
      ).toHaveText("Extrusion 1 · result")
      await downstreamForm.getByRole("button", { name: "Cancel" }).click()
    })
  }

  test("reselects a profile without closing create or edit", async ({ page }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible({
      timeout: 120_000,
    })
    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawTwoSeparatedProfiles(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()

    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-sketch-profile-count", "2", {
      timeout: 120_000,
    })
    const profilePicker = viewport.getByRole("combobox", { name: "Select saved profile" })
    await clickSavedProfileInViewport(page, "Sketch 1 · Profile 1")
    await expect(viewport).toHaveAttribute("data-selected-sketch-profile", /.+/)
    const selectedBeforeCreate = await viewport.getAttribute("data-selected-sketch-profile")
    await extrudeCommand(page).click()
    let form = page.getByRole("form", { name: "Extrude profile" })
    await expect(form.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
    await expect(form.getByText("Sketch 1 · Profile 2", { exact: true })).toHaveCount(0)
    const expectFirstCreateRetained = await extrusionFormRetention(form)
    const initialDistance = await form.getByRole("combobox", { name: "Distance" }).inputValue()
    await form.getByRole("combobox", { name: "Distance" }).fill("18 mm")

    await clickSavedProfileInViewport(page, "Sketch 1 · Profile 2")
    await expect(form).toBeVisible()
    await expect(form.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
    await expect(form.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
    await expectFirstCreateRetained("18 mm")
    await form.getByRole("button", { name: "Remove Sketch 1 · Profile 1", exact: true }).click()
    await expect(form.getByText("Sketch 1 · Profile 1", { exact: true })).toHaveCount(0)
    await expectFirstCreateRetained("18 mm")
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
    await form.getByRole("button", { name: "Cancel" }).click()
    await expect(profilePicker).toHaveCount(0)
    await expect
      .poll(() => viewport.getAttribute("data-selected-sketch-profile"))
      .toBe(selectedBeforeCreate)

    await clickSavedProfileInViewport(page, "Sketch 1 · Profile 1")
    await extrudeCommand(page).click()
    form = page.getByRole("form", { name: "Extrude profile" })
    await expect(form.getByRole("combobox", { name: "Distance" })).toHaveValue(initialDistance)
    const expectSecondCreateRetained = await extrusionFormRetention(form)
    await form.getByRole("combobox", { name: "Distance" }).fill("24 mm")
    await profilePicker.selectOption({ label: "Sketch 1 · Profile 2" })
    await expect(form.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
    await expect(form.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
    await expectSecondCreateRetained("24 mm")
    await form.getByRole("button", { name: "Remove Sketch 1 · Profile 1", exact: true }).click()
    await expect(form.getByText("Sketch 1 · Profile 1", { exact: true })).toHaveCount(0)
    await expectSecondCreateRetained("24 mm")
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
    await form.getByRole("button", { name: "Create extrusion", exact: true }).click()
    await expect(form).toHaveCount(0, { timeout: 30_000 })
    await expect(page.getByRole("treeitem", { name: "Extrusion 1", exact: true })).toBeVisible()

    await page.getByRole("treeitem", { name: "Extrusion 1", exact: true }).click()
    const editForm = page.getByRole("form", { name: "Edit extrusion" })
    await expect(editForm.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
    await expect(editForm.getByRole("combobox", { name: "Distance" })).toHaveValue("24 mm")
    const expectEditRetained = await extrusionFormRetention(editForm)
    await editForm.getByRole("combobox", { name: "Distance" }).fill("26 mm")
    await profilePicker.selectOption({ label: "Sketch 1 · Profile 1" })
    await expect(editForm).toBeVisible()
    await expect(editForm.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
    await expect(editForm.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
    await expectEditRetained("26 mm")
    await editForm.getByRole("button", { name: "Remove Sketch 1 · Profile 2", exact: true }).click()
    await expect(editForm.getByText("Sketch 1 · Profile 2", { exact: true })).toHaveCount(0)
    await expectEditRetained("26 mm")
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
    await editForm.getByRole("button", { name: "Update extrusion", exact: true }).click()
    await expect(editForm).toHaveCount(0, { timeout: 30_000 })

    await page.getByRole("treeitem", { name: "Variables", exact: true }).click()
    await closeVariablesDialog(page)
    await page.getByRole("treeitem", { name: "Extrusion 1", exact: true }).click()
    await expect(
      page
        .getByRole("form", { name: "Edit extrusion" })
        .getByText("Sketch 1 · Profile 1", { exact: true }),
    ).toBeVisible()
    await expect(
      page
        .getByRole("form", { name: "Edit extrusion" })
        .getByRole("combobox", { name: "Distance" }),
    ).toHaveValue("26 mm")
  })

  test("selects a saved profile through the compact picker after reload", async ({ page }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawRectangle(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()
    await expect(page.getByRole("treeitem", { name: "Sketch 1", exact: true })).toBeVisible()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    await page.reload()
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-sketch-profile-count", "1", {
      timeout: 120_000,
    })
    await expect(extrudeCommand(page)).toBeEnabled()
    await extrudeCommand(page).click()
    const form = page.getByRole("form", { name: "Extrude profile" })
    await clearExtrusionProfiles(form)
    const profile = page.getByRole("combobox", { name: "Select saved profile" })
    await profile.focus()
    await expect(profile).toBeFocused()
    await profile.selectOption({ label: "Sketch 1 · Profile 1" })

    await expect(
      form.getByRole("button", { name: "Remove Sketch 1 · Profile 1", exact: true }),
    ).toBeVisible()
    await expect(viewport).toHaveAttribute("data-selected-sketch-profile", /.+/)
    await expect(page.getByRole("img", { name: "Editable sketch geometry" })).toHaveCount(0)
    await expect(extrudeCommand(page)).toHaveAttribute("aria-pressed", "true")
    await expect(form.getByRole("button", { name: "Create extrusion", exact: true })).toBeEnabled()
  })

  test("selects a saved profile directly in the 3D viewport after reload", async ({ page }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawRectangle(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()
    await expect(page.getByRole("treeitem", { name: "Sketch 1", exact: true })).toBeVisible()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    await page.reload()
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-sketch-profile-count", "1", {
      timeout: 120_000,
    })
    const extrudeCommand = page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Extrude", exact: true })
    await expect(extrudeCommand).toBeEnabled()
    const canvas = viewport.locator("canvas")
    const bounds = await canvas.boundingBox()
    if (!bounds) throw new Error("The geometry canvas has no measurable bounds.")
    const samples = [
      { x: bounds.width * 0.5, y: bounds.height * 0.5 },
      { x: bounds.width * 0.45, y: bounds.height * 0.5 },
      { x: bounds.width * 0.55, y: bounds.height * 0.5 },
      { x: bounds.width * 0.5, y: bounds.height * 0.45 },
      { x: bounds.width * 0.5, y: bounds.height * 0.55 },
    ]
    let activeSample = samples[0]
    let sampleIndex = 0
    await expect
      .poll(async () => {
        activeSample = samples[sampleIndex % samples.length]
        sampleIndex += 1
        if (activeSample) await canvas.hover({ position: activeSample })
        return viewport.getAttribute("data-preselected-sketch-profile")
      })
      .not.toBeNull()
    if (!activeSample) throw new Error("The saved profile has no hover sample.")
    await expect(viewport.getByText("Select profile: Sketch 1 · Profile 1")).toBeVisible()
    await canvas.click({ position: activeSample })

    await expect(viewport).toHaveAttribute("data-selected-sketch-profile", /.+/)
    await expect(page.getByRole("img", { name: "Editable sketch geometry" })).toHaveCount(0)
    await expect(page.getByRole("button", { name: "Extrude selected profile" })).toHaveCount(0)
    await expect(extrudeCommand).toBeEnabled()
    await extrudeCommand.click()
    await expect(page.getByRole("form", { name: "Extrude profile" })).toBeVisible()
  })

  test("creates, rebuilds, edits, and reopens a variable-driven solid", async ({ page }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await expect(page.getByRole("heading", { name: "Start with a sketch" })).toHaveCount(0)

    await page.getByRole("treeitem", { name: "Variables", exact: true }).click()
    await page.getByRole("button", { name: "Add variable" }).click()
    await page.getByRole("textbox", { name: "Variable name" }).fill("depth")
    await page.getByRole("combobox", { name: "Variable expression" }).fill("18 mm")
    await page.getByRole("button", { name: "Apply variables" }).dblclick()

    await closeVariablesDialog(page)
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xz")
    await drawRectangle(page)
    await page.getByRole("button", { name: "Finish sketch" }).dblclick()

    await expect(page.getByRole("treeitem", { name: "Sketch 1", exact: true })).toBeVisible()
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-sketch-count", "1", {
      timeout: 120_000,
    })
    await expect(viewport).toHaveAttribute("data-origin-plane-visibility", "xy,xz,yz")
    await expect(
      viewport.getByRole("group", { name: "Origin plane visibility", exact: true }),
    ).toHaveCount(0)
    await page
      .getByRole("complementary", { name: "Model tree", exact: true })
      .getByRole("button", { name: "Hide Sketch 1" })
      .click()
    await expect(viewport).toHaveAttribute("data-rendered-sketch-count", "0")
    await page
      .getByRole("complementary", { name: "Model tree", exact: true })
      .getByRole("button", { name: "Show Sketch 1" })
      .click()
    await expect(viewport).toHaveAttribute("data-rendered-sketch-count", "1")
    await clickSavedProfileInViewport(page, "Sketch 1 · Profile 1")
    await expect(page.getByRole("button", { name: "Extrude selected profile" })).toHaveCount(0)
    await expect(extrudeCommand(page)).toBeEnabled()
    await extrudeCommand(page).click()
    const createForm = page.getByRole("form", { name: "Extrude profile" })
    await expect(createForm.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
    await createForm.getByRole("combobox", { name: "Distance" }).fill("#depth")
    await createForm.getByRole("checkbox", { name: "Extrude symmetrically" }).check()
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", {
      timeout: 120_000,
    })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "1")
    await expect(page.getByText("Unsaved feature preview", { exact: true })).toBeVisible()
    await expect(page.getByRole("treeitem", { name: "Extrusion 1", exact: true })).not.toBeVisible()
    await createForm.getByRole("button", { name: "Create extrusion", exact: true }).dblclick()
    await expect(createForm).toHaveCount(0, { timeout: 30_000 })

    await expect(page.getByRole("treeitem", { name: "Extrusion 1", exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
      timeout: 120_000,
    })
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await expect(page.locator("section[data-sketch-context-mode='orbit']")).toBeVisible()
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    const normalSketchViewport = page.locator("section[data-sketch-context-mode='normal']")
    await expect(normalSketchViewport).toHaveAttribute("data-rendered-feature-count", "0")
    await expect(normalSketchViewport).toHaveAttribute("data-rendered-sketch-count", "0")
    const rollbackGuidance = page.getByTestId("sketch-rollback-guidance")
    const expectNoticeSafe = async (notice: Locator) => {
      await expect(notice).toBeInViewport({ ratio: 1 })
      const bounds = await notice.boundingBox()
      const viewportBounds = await normalSketchViewport.boundingBox()
      if (!bounds || !viewportBounds) throw new Error("The sketch notice has no visible bounds.")
      expect(bounds.x).toBeGreaterThanOrEqual(viewportBounds.x)
      expect(bounds.y).toBeGreaterThanOrEqual(viewportBounds.y)
      expect(bounds.x + bounds.width).toBeLessThanOrEqual(viewportBounds.x + viewportBounds.width)
      expect(bounds.y + bounds.height).toBeLessThanOrEqual(viewportBounds.y + viewportBounds.height)
      const obstacles = page
        .getByRole("toolbar")
        .or(page.getByRole("complementary", { name: "Task panel", exact: true }))
        .or(page.getByRole("img", { name: "World axes", exact: true }))
      for (const obstacle of await obstacles.all()) {
        if (!(await obstacle.isVisible())) continue
        const obstacleBounds = await obstacle.boundingBox()
        if (!obstacleBounds) continue
        const separated =
          bounds.x + bounds.width <= obstacleBounds.x ||
          obstacleBounds.x + obstacleBounds.width <= bounds.x ||
          bounds.y + bounds.height <= obstacleBounds.y ||
          obstacleBounds.y + obstacleBounds.height <= bounds.y
        expect(
          separated,
          "The sketch notice must not cover toolbars, task controls, or axes.",
        ).toBe(true)
      }
      return {
        bottom: viewportBounds.y + viewportBounds.height - bounds.y - bounds.height,
        center: bounds.x + bounds.width / 2,
      }
    }
    await expect(rollbackGuidance).toContainText(
      "No earlier solid exists at this point in History.",
    )
    const guidancePosition = await expectNoticeSafe(rollbackGuidance)
    const showFinalResult = rollbackGuidance.getByRole("button", { name: "Show final result" })
    await showFinalResult.focus()
    await page.keyboard.press("Enter")
    await expect(rollbackGuidance).toHaveCount(0)
    await expect(
      page.getByTestId("sketch-final-context-status").getByRole("button", {
        name: "Hide final result",
      }),
    ).toBeFocused()
    await expect(page.getByTestId("sketch-final-context-status")).toContainText(
      "Final result · display only",
    )
    const finalNotice = page.getByTestId("sketch-final-context-status")
    const finalPosition = await expectNoticeSafe(finalNotice)
    expect(Math.abs(finalPosition.bottom - guidancePosition.bottom)).toBeLessThan(1)
    expect(Math.abs(finalPosition.center - guidancePosition.center)).toBeLessThan(1)

    const originalViewportSize = page.viewportSize()
    if (!originalViewportSize) throw new Error("This layout scenario requires a browser viewport.")
    await page.setViewportSize({ width: 800, height: 1000 })
    const narrowFinalPosition = await expectNoticeSafe(finalNotice)
    await finalNotice.getByRole("button", { name: "Hide final result" }).click()
    const narrowGuidancePosition = await expectNoticeSafe(rollbackGuidance)
    expect(Math.abs(narrowGuidancePosition.bottom - narrowFinalPosition.bottom)).toBeLessThan(1)
    expect(Math.abs(narrowGuidancePosition.center - narrowFinalPosition.center)).toBeLessThan(1)
    await rollbackGuidance.getByRole("button", { name: "Show final result" }).click()
    await expectNoticeSafe(finalNotice)
    await page.setViewportSize(originalViewportSize)
    await expectNoticeSafe(finalNotice)
    await expect(normalSketchViewport).toHaveAttribute("data-rendered-feature-count", "1")
    await expect(normalSketchViewport).toHaveAttribute("data-sketch-reference-candidate-count", "0")
    await expect(
      page.getByRole("button", { name: "Use external geometry", exact: true }),
    ).toBeDisabled()
    await page.getByRole("button", { name: "Replace support" }).click()
    await expect(page.getByRole("heading", { name: "Replace sketch support" })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "0")
    await page.getByRole("button", { name: "Cancel" }).click()
    await expect(page.getByTestId("sketch-final-context-status")).toContainText(
      "Final result · display only",
    )
    await expect(page.locator("section[data-sketch-context-mode='orbit']")).toBeVisible()
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await expect(normalSketchViewport).toHaveAttribute("data-rendered-feature-count", "1")
    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()
    const orbitSketchViewport = page.locator("section[data-sketch-context-mode='orbit']")
    await expect(orbitSketchViewport).toHaveAttribute("data-rendered-feature-count", "1")
    await expect(orbitSketchViewport).toHaveAttribute("data-rendered-sketch-count", "0")
    const spatialDraft = page.getByRole("img", { name: "Editable sketch geometry" })
    await expect(spatialDraft).toHaveAttribute("data-sketch-spatial", "true")
    await expect(spatialDraft.locator('[data-sketch-entity-type="line"]')).toHaveCount(4)
    await page.getByRole("button", { name: "Show final result", exact: true }).click()
    await expect(page.getByTestId("sketch-final-context-status")).toHaveCount(0)
    await expect(orbitSketchViewport).toHaveAttribute("data-rendered-feature-count", "0")
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Extrusion 1", exact: true }).click()
    const editForm = page.getByRole("form", { name: "Edit extrusion" })
    await expect(editForm.getByRole("combobox", { name: "Distance" })).toHaveValue("#depth")
    await expect(editForm.getByRole("checkbox", { name: "Extrude symmetrically" })).toBeChecked()
    await editForm.getByRole("combobox", { name: "Distance" }).fill("21 mm")
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", {
      timeout: 120_000,
    })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "1")
    await editForm.getByRole("button", { name: "Cancel" }).click()
    await expect(viewport).toHaveAttribute("data-preview-status", "idle")

    await page.getByRole("treeitem", { name: "Variables", exact: true }).click()
    const expression = page.getByRole("combobox", { name: "Variable expression" })
    await expression.fill("24 mm")
    await page.getByRole("button", { name: "Apply variables" }).dblclick()
    await closeVariablesDialog(page)
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
      timeout: 120_000,
    })

    await page.reload()
    await saved(page)
    await expect(page.getByRole("treeitem", { name: "Extrusion 1", exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
      timeout: 120_000,
    })
    await page.getByRole("treeitem", { name: "Variables", exact: true }).click()
    await expect(page.getByRole("combobox", { name: "Variable expression" })).toHaveValue("24 mm")
    await closeVariablesDialog(page)
    await page.getByRole("treeitem", { name: "Extrusion 1", exact: true }).click()
    const reopenedForm = page.getByRole("form", { name: "Edit extrusion" })
    await expect(reopenedForm.getByRole("combobox", { name: "Distance" })).toHaveValue("#depth")
    await expect(
      reopenedForm.getByRole("checkbox", { name: "Extrude symmetrically" }),
    ).toBeChecked()
  })

  test("creates a separate colored body from a selected planar model face", async ({ page }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await invokeModelCommand(page, "Primitives", "Box")
    const boxForm = page.getByRole("form", { name: "Create box" })
    await boxForm.getByRole("button", { name: "Create box", exact: true }).click()

    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(boxForm).toHaveCount(0)
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1")
    const canvas = viewport.locator("canvas")
    const bounds = await canvas.boundingBox()
    if (!bounds) throw new Error("The geometry canvas has no measurable bounds.")
    const statusBar = page
      .locator("footer")
      .getByRole("status")
      .filter({ hasText: /^Selection:/ })
    const faceSamples = [
      { x: bounds.width * 0.4, y: bounds.height * 0.55 },
      { x: bounds.width * 0.6, y: bounds.height * 0.55 },
      { x: bounds.width * 0.5, y: bounds.height * 0.3 },
    ]
    let sampleIndex = 0
    await expect
      .poll(async () => {
        await canvas.click({
          position: faceSamples[sampleIndex % faceSamples.length] as (typeof faceSamples)[number],
        })
        sampleIndex += 1
        return statusBar.textContent()
      })
      .toMatch(/Selection: Box 1 · Face \d+/)

    await invokeModelCommand(page, "Create", "Create sketch")
    await expect(page.getByRole("img", { name: "Editable sketch geometry" })).toBeVisible()
    await expect(page.getByRole("combobox", { name: "Support plane" })).toHaveValue("feature-face")
    await expect(page.getByRole("combobox", { name: "Support plane" })).toBeDisabled()

    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await drawRectangle(page)
    await page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Extrude", exact: true })
      .click()
    const extrusionForm = page.getByRole("form", { name: "Extrude profile" })
    await expect(extrusionForm).toBeVisible()
    await extrusionForm.getByRole("button", { name: "Create extrusion", exact: true }).click()
    await expect(extrusionForm).toHaveCount(0, { timeout: 30_000 })

    await expect(page.getByRole("treeitem", { name: "Box 1", exact: true })).toBeVisible()
    await expect(page.getByRole("treeitem", { name: "Extrusion 1", exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "2", {
      timeout: 120_000,
    })

    await expandHistoryDetails(page)
    await page.getByRole("button", { name: "Hide Box 1" }).click()
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1")
    await expandHistoryDetails(page)
    await page.getByRole("button", { name: "Show Box 1" }).click()
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "2")

    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await expect(page.locator("section[data-sketch-context-mode='orbit']")).toBeVisible()
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    const sketchContext = page.locator("section[data-sketch-context-mode='normal']")
    await expect(sketchContext).toHaveAttribute("data-rendered-feature-count", "1")
    await expect(page.getByTestId("sketch-rollback-guidance")).toHaveCount(0)
    await expandHistoryDetails(page)
    await page.getByRole("button", { name: "Hide Box 1" }).click()
    await expect(sketchContext).toHaveAttribute("data-rendered-feature-count", "0")
    await expandHistoryDetails(page)
    await page.getByRole("button", { name: "Show Box 1" }).click()
    await expect(sketchContext).toHaveAttribute("data-rendered-feature-count", "1")
    await page.getByRole("button", { name: "Use external geometry", exact: true }).click()
    const normalCandidateCount = await sketchContext.getAttribute(
      "data-sketch-reference-candidate-count",
    )
    expect(Number(normalCandidateCount)).toBeGreaterThan(0)
    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()
    const orbitContext = page.locator("section[data-sketch-context-mode='orbit']")
    await expect(orbitContext).toHaveAttribute("data-rendered-feature-count", "1")
    const referenceSelect = page.getByRole("combobox", {
      name: "Select a reference with the keyboard",
    })
    const rollbackCandidateLabels = await referenceSelect.locator("option").allTextContents()
    await page.getByRole("button", { name: "Show final result", exact: true }).click()
    await expect(orbitContext).toHaveAttribute("data-rendered-feature-count", "2")
    await expect(orbitContext).toHaveAttribute(
      "data-sketch-reference-candidate-count",
      normalCandidateCount ?? "0",
    )
    await expect(referenceSelect.locator("option")).toHaveText(rollbackCandidateLabels)
    await page.getByRole("button", { name: "Show final result", exact: true }).click()
    await expect(orbitContext).toHaveAttribute("data-rendered-feature-count", "1")
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
  })

  test("starts a sketch from an extrusion cap during support selection", async ({ page }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawRectangle(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()
    await extrudeCommand(page).click()
    const extrusion = page.getByRole("form", { name: "Extrude profile" })
    await extrusion.getByRole("button", { name: "Create extrusion", exact: true }).click()
    await expect(extrusion).toHaveCount(0, { timeout: 30_000 })

    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
      timeout: 120_000,
    })
    const canvas = viewport.locator("canvas")
    const bounds = await canvas.boundingBox()
    if (!bounds) throw new Error("The geometry canvas has no measurable bounds.")
    await canvas.click({ position: { x: bounds.width * 0.5, y: bounds.height * 0.5 } })
    const statusBar = page
      .locator("footer")
      .getByRole("status")
      .filter({ hasText: /^Selection:/ })
    await expect(statusBar).toContainText(/Selection: Extrusion 1 · Face \d+/)
    const selectedFaceLabel = (await statusBar.textContent())?.match(/Extrusion 1 · Face \d+/)?.[0]
    if (!selectedFaceLabel) throw new Error("The selected extrusion face has no readable label.")

    await invokeModelCommand(page, "Create", "Create sketch")

    const support = page.getByRole("combobox", { name: "Support plane" })
    await expect(support).toHaveValue("feature-face")
    await expect(support).toBeDisabled()
    await expect(support).toContainText(selectedFaceLabel)
    await expect(page.getByRole("img", { name: "Editable sketch geometry" })).toBeVisible()
    const supportLabel = await support.locator("option:checked").textContent()
    await drawRectangle(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()
    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    await expect(
      page.getByRole("combobox", { name: "Support plane" }).locator("option:checked"),
    ).toHaveText(supportLabel ?? "")
  })

  test("creates and rebuilds a sketch on a planar extrusion side", async ({ page }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawRectangle(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()
    await extrudeCommand(page).click()
    await page
      .getByRole("form", { name: "Extrude profile" })
      .getByRole("button", { name: "Create extrusion", exact: true })
      .click()
    await expect(page.getByRole("form", { name: "Extrude profile" })).toHaveCount(0, {
      timeout: 30_000,
    })

    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
      timeout: 120_000,
    })
    await fitIsometricView(page)
    await page
      .getByRole("complementary", { name: "Model tree", exact: true })
      .getByRole("button", { name: "Show Sketch 1", exact: true })
      .click()
    await invokeModelCommand(page, "Create", "Create sketch")
    const canvas = viewport.locator("canvas")
    const bounds = await canvas.boundingBox()
    if (!bounds) throw new Error("The geometry canvas has no measurable bounds.")
    const { x: left, y: top, width, height } = await unobscuredDrawingBounds(page, canvas)
    expect(width).toBeGreaterThan(0)
    expect(height).toBeGreaterThan(0)
    const sidePosition = {
      x: left - bounds.x + width * 0.72,
      y: top - bounds.y + height * 0.65,
    }
    await canvas.hover({ position: sidePosition })
    const faceHint = viewport.getByText(/^Click to sketch on Extrusion 1 · Face \d+$/)
    await expect(faceHint).toBeVisible()
    const hoveredFace = await faceHint.innerText()
    await canvas.click({ position: sidePosition })

    const support = page.getByRole("combobox", { name: "Support plane" })
    await expect(support).toHaveValue("feature-face")
    const sideLabel = await support.locator("option:checked").textContent()
    if (!sideLabel) throw new Error("The planar extrusion side has no readable label.")
    expect(hoveredFace).toBe(`Click to sketch on ${sideLabel}`)
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await drawRectangle(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()
    const saved = await saveProject(page)
    const source = saved.project.snapshot.features.find(({ label }) => label === "Extrusion 1")
    const side = saved.project.snapshot.sketches.find(({ label }) => label === "Sketch 2")
    if (!source || !side?.support) throw new Error("The authored planar-side support is missing.")
    const normal = side.support.reference.signature.direction
    if (!normal) throw new Error("The authored planar-side support has no normal.")
    expect(side.support.reference.featureId).toBe(source.id)
    expect(Math.abs(normal[2])).toBeLessThan(0.000001)
    expect(Math.hypot(normal[0], normal[1])).toBeCloseTo(1, 6)
    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    await expect(support.locator("option:checked")).toHaveText(sideLabel)
    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()
    await expect(page.locator("section[data-sketch-context-mode='orbit']")).toHaveAttribute(
      "data-rendered-sketch-count",
      "1",
    )
    await expect(page.getByRole("img", { name: "Editable sketch geometry" })).toHaveAttribute(
      "data-sketch-spatial",
      "true",
    )
    await expect(
      page
        .getByRole("img", { name: "Editable sketch geometry" })
        .locator('[data-sketch-entity-type="line"]'),
    ).toHaveCount(4)
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await page.getByRole("button", { name: "Finish sketch" }).click()

    await extrudeCommand(page).click()
    await page
      .getByRole("form", { name: "Extrude profile" })
      .getByRole("button", { name: "Create extrusion", exact: true })
      .click()
    await expect(page.getByRole("form", { name: "Extrude profile" })).toHaveCount(0, {
      timeout: 30_000,
    })
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "2", {
      timeout: 120_000,
    })

    await page.getByRole("treeitem", { name: "Extrusion 1", exact: true }).click()
    const editForm = page.getByRole("form", { name: "Edit extrusion" })
    await editForm.getByRole("combobox", { name: "Distance" }).fill("20 mm")
    await editForm.getByRole("button", { name: "Update extrusion", exact: true }).click()
    await expect(editForm).toHaveCount(0, { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "2", {
      timeout: 120_000,
    })
    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    await expect(support.locator("option:checked")).toHaveText(sideLabel)
    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()
    await expect(page.locator("section[data-sketch-context-mode='orbit']")).toHaveAttribute(
      "data-rendered-sketch-count",
      "1",
    )
    await expect(page.getByRole("img", { name: "Editable sketch geometry" })).toHaveAttribute(
      "data-sketch-spatial",
      "true",
    )
    await expect(
      page
        .getByRole("img", { name: "Editable sketch geometry" })
        .locator('[data-sketch-entity-type="line"]'),
    ).toHaveCount(4)
  })

  test("chooses an exact sketch support when model faces overlap", async ({ page }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await invokeModelCommand(page, "Primitives", "Box")
    await page
      .getByRole("form", { name: "Create box" })
      .getByRole("button", { name: "Create box", exact: true })
      .click()
    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawRectangle(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()
    await extrudeCommand(page).click()
    await page
      .getByRole("form", { name: "Extrude profile" })
      .getByRole("button", { name: "Create extrusion", exact: true })
      .click()
    await expect(page.getByRole("form", { name: "Extrude profile" })).toHaveCount(0, {
      timeout: 30_000,
    })

    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "2", {
      timeout: 120_000,
    })
    await invokeModelCommand(page, "Create", "Create sketch")
    const canvas = viewport.locator("canvas")
    const bounds = await canvas.boundingBox()
    if (!bounds) throw new Error("The geometry canvas has no measurable bounds.")
    const chooser = page.getByRole("listbox", { name: "Select sketch support" })
    let foundOverlap = false
    for (let row = 3; row < 15 && !foundOverlap; row += 1) {
      for (let column = 4; column < 20 && !foundOverlap; column += 1) {
        await page.mouse.move(
          bounds.x + (bounds.width * column) / 24,
          bounds.y + (bounds.height * row) / 18,
        )
        await page.evaluate("new Promise((resolve) => requestAnimationFrame(() => resolve()))")
        await page.keyboard.press("Backquote")
        foundOverlap = await chooser.isVisible()
      }
    }
    expect(foundOverlap).toBe(true)

    const extrusionFace = chooser.getByRole("option", { name: /Extrusion 1 · Face \d+/ }).first()
    await expect(extrusionFace).toBeVisible()
    await extrusionFace.hover()
    await expect(page.getByText(/Click to sketch on Extrusion 1 · Face \d+/)).toBeVisible()
    await extrusionFace.click()

    const support = page.getByRole("combobox", { name: "Support plane" })
    await expect(support.locator("option:checked")).toHaveText(/Extrusion 1 · Face \d+/)
    await drawRectangle(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()
    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    await expect(support.locator("option:checked")).toHaveText(/Extrusion 1 · Face \d+/)
  })

  test("replaces an existing sketch support graphically without recreating its geometry", async ({
    page,
  }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    await invokeModelCommand(page, "Primitives", "Box")
    await page
      .getByRole("form", { name: "Create box" })
      .getByRole("button", { name: "Create box", exact: true })
      .click()
    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawRectangle(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(4)
    await page.getByRole("button", { name: "Finish sketch" }).click()
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1")
    await invokeModelCommand(page, "Primitives", "Cylinder")
    await page
      .getByRole("form", { name: "Create cylinder" })
      .getByRole("button", { name: "Create cylinder", exact: true })
      .click()
    await expect(page.getByRole("form", { name: "Create cylinder" })).toHaveCount(0)
    await expect(page.getByRole("treeitem", { name: "Part Cylinder 1", exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "2")
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()

    const support = page.getByRole("combobox", { name: "Support plane" })
    await expect(support).toHaveValue("xy")
    await page.getByRole("button", { name: "Replace support" }).click()
    await expect(page.getByRole("heading", { name: "Replace sketch support" })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1")
    await expect(page.getByRole("img", { name: "Editable sketch geometry" })).toHaveCount(0)

    await page.getByRole("button", { name: "Cancel" }).click()
    await expect(support).toHaveValue("xy")
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(4)

    await page.getByRole("button", { name: "Replace support" }).click()
    const canvas = viewport.locator("canvas")
    const bounds = await canvas.boundingBox()
    if (!bounds) throw new Error("The geometry canvas has no measurable bounds.")
    const samples = [
      { x: bounds.width * 0.5, y: bounds.height * 0.5 },
      { x: bounds.width * 0.45, y: bounds.height * 0.55 },
      { x: bounds.width * 0.55, y: bounds.height * 0.55 },
    ]
    let sampleIndex = 0
    await expect
      .poll(async () => {
        const sample = samples[sampleIndex % samples.length]
        if (!sample) throw new Error("A support-selection sample must be available.")
        await canvas.click({ position: sample })
        sampleIndex += 1
        return support.count()
      })
      .toBe(1)

    await expect(support).toHaveValue("feature-face")
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(4)
    await page.getByRole("button", { name: "Finish sketch" }).click()
    await expect(page.getByRole("button", { name: "Finish sketch", exact: true })).toHaveCount(0)
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await expect(support).toHaveValue("feature-face")
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(4)
  })
})
