import type { Page } from "@playwright/test"
import { expect, test } from "./fixtures"
import { expandHistoryDetails, invokeModelCommand, operationChoice } from "./model-command-support"
import { resultOperationLabels } from "./result-operation-helpers"
import {
  clickSavedProfileInViewport,
  confirmSketchPlane,
  fitIsometricView,
  selectSketchTool,
  unobscuredDrawingBounds,
} from "./sketch-helpers"

async function drawProfileAwayFromBothOriginAxes(page: Page) {
  await selectSketchTool(page, "Rectangle tools", "Rectangle G")
  const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
  const bounds = await unobscuredDrawingBounds(page, drawing)

  await page.mouse.click(bounds.x + bounds.width * 0.6, bounds.y + bounds.height * 0.42)
  await page.mouse.click(bounds.x + bounds.width * 0.74, bounds.y + bounds.height * 0.3)
  await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(4)
}

async function drawTwoProfilesAwayFromOriginAxes(page: Page) {
  const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
  const bounds = await unobscuredDrawingBounds(page, drawing)
  const rectangles = [
    [0.18, 0.42, 0.4, 0.28],
    [0.6, 0.42, 0.82, 0.28],
  ] as const
  for (const [startX, startY, endX, endY] of rectangles) {
    await page.keyboard.press("Escape")
    await selectSketchTool(page, "Rectangle tools", "Rectangle G")
    await page.mouse.click(bounds.x + bounds.width * startX, bounds.y + bounds.height * startY)
    await page.mouse.click(bounds.x + bounds.width * endX, bounds.y + bounds.height * endY)
  }
  await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(8)
}

async function drawOverlappingSweepProfilesForModifyingRevolve(page: Page) {
  const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
  const bounds = await drawing.boundingBox()
  if (!bounds) throw new Error("The editable sketch canvas is not visible.")
  const rectangles = [
    [0.6, 0.42, 0.74, 0.3],
    [0.6, 0.68, 0.74, 0.8],
  ] as const
  for (const [startX, startY, endX, endY] of rectangles) {
    await page.keyboard.press("Escape")
    await selectSketchTool(page, "Rectangle tools", "Rectangle G")
    await page.mouse.click(bounds.x + bounds.width * startX, bounds.y + bounds.height * startY)
    await page.mouse.click(bounds.x + bounds.width * endX, bounds.y + bounds.height * endY)
  }
  await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(8)
}

async function startRevolveWithOccludedProfile(page: Page) {
  await page
    .getByRole("toolbar", { name: "Model commands" })
    .getByRole("button", { name: "Revolve", exact: true })
    .click()
  const form = page.getByRole("form", { name: "Revolve profile" })
  await expect(form).toBeVisible()
  const viewport = page.getByRole("region", { name: "3D viewport" })
  await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
  const selectProfile = form.getByRole("button", { name: "Select a profile in the 3D viewport" })
  await selectProfile.click()
  await expect(selectProfile).toHaveAttribute("aria-pressed", "true")
  const remove = form.getByRole("button", { name: /^Remove Sketch 1 · Profile \d+$/ })
  const selected = await remove.count()
  expect(selected).toBeGreaterThan(0)
  for (let index = 0; index < selected; index += 1) await remove.first().click()
  await expect(form).toHaveCount(0)
  const savedProfile = viewport.getByRole("combobox", { name: "Select saved profile" })
  await expect(savedProfile).toBeVisible()
  await savedProfile.selectOption({ label: "Sketch 1 · Profile 1" })
  await expect(form.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
  await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
}

test.describe("selector-backed revolve", () => {
  test("keeps the curved angle handle synchronized with the exact field", async ({ page }) => {
    test.setTimeout(180_000)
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
    for (const dimension of ["Width", "Depth", "Height"] as const) {
      await boxForm.getByRole("combobox", { name: dimension }).fill("500 mm")
    }
    await boxForm.getByRole("button", { name: "Create box", exact: true }).click()
    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawProfileAwayFromBothOriginAxes(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()

    await fitIsometricView(page)
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-sketch-profile-count", "1", {
      timeout: 120_000,
    })
    await startRevolveWithOccludedProfile(page)

    const form = page.getByRole("form", { name: "Revolve profile" })
    const angle = form.getByRole("combobox", { name: "Angle" })
    const canvas = viewport.locator("canvas")
    await angle.fill("270 deg")
    await expect(viewport).toHaveAttribute("data-angular-gizmo-angle", (Math.PI * 1.5).toString(), {
      timeout: 120_000,
    })
    await expect(canvas).toHaveAttribute("data-angular-gizmo-handle", /.+/)
    const bounds = await canvas.boundingBox()
    const handleAttribute = await canvas.getAttribute("data-angular-gizmo-handle")
    if (!bounds || !handleAttribute) throw new Error("The angular handle is not measurable.")
    const [localX = Number.NaN, localY = Number.NaN] = handleAttribute.split(",").map(Number)
    if (!Number.isFinite(localX) || !Number.isFinite(localY)) {
      throw new Error("The angular handle position is invalid.")
    }
    const handle = { x: bounds.x + localX, y: bounds.y + localY }
    await page.mouse.move(handle.x, handle.y)
    await page.mouse.down()
    await page.mouse.move(handle.x - 70, handle.y + 70, { steps: 10 })
    await page.mouse.up()

    await expect(angle).not.toHaveValue("270 deg")
    await expect(angle).toHaveValue(/^\d+(?:\.\d+)? deg$/)
    await form.getByRole("button", { name: "Cancel" }).click()
    await expect(viewport).not.toHaveAttribute("data-angular-gizmo-feature")
  })

  test("starts from an open sketch with every closed profile selected", async ({ page }) => {
    test.setTimeout(120_000)
    await page.setViewportSize({ width: 1024, height: 768 })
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
    await drawTwoProfilesAwayFromOriginAxes(page)

    const toolbar = page.getByRole("toolbar", { name: "Model commands" })
    const viewport = page.getByRole("region", { name: "3D viewport" })
    const revolve = toolbar.getByRole("button", { name: "Revolve", exact: true })
    await expect(revolve).toBeEnabled({
      timeout: 120_000,
    })
    await revolve.click()
    const form = page.getByRole("form", { name: "Revolve profile" })

    await expect(form.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
    await expect(form.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
    await expect
      .poll(() => form.evaluate((element) => element.scrollWidth <= element.clientWidth))
      .toBe(true)
    await expect(viewport).toHaveAttribute("data-selected-sketch-profile-count", "2")
    await expect(form.getByRole("radio", { name: "New body", exact: true })).toBeEnabled()
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
    await form.getByRole("button", { name: "Create revolve", exact: true }).click()
    await expect(form).toHaveCount(0, { timeout: 30_000 })

    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible({
      timeout: 30_000,
    })
    await expect(page.getByRole("treeitem", { name: "Revolve 1", exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    // Revolve v8 publishes each separate profile solid as its own targetable body.
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "2", {
      timeout: 120_000,
    })
    await page.getByRole("treeitem", { name: "Revolve 1", exact: true }).click()
    const editForm = page.getByRole("form", { name: "Edit revolve" })
    await expect(editForm.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
    await expect(editForm.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-selected-sketch-profile-count", "2")
  })

  for (const operation of ["add", "remove", "intersect"] as const) {
    test(`applies multi-profile revolve ${operation} to one explicit target and reopens the intent`, async ({
      page,
    }) => {
      test.setTimeout(180_000)
      await page.setViewportSize({ width: 1440, height: 1000 })
      await page.goto("/")
      await expect(
        page
          .getByRole("status", { name: "Project save status", exact: true })
          .filter({ hasText: /^Saved$/ }),
      ).toBeVisible({
        timeout: 120_000,
      })
      const toolbar = page.getByRole("toolbar", { name: "Model commands" })
      await invokeModelCommand(page, "Primitives", "Box")
      const boxForm = page.getByRole("form", { name: "Create box" })
      for (const dimension of ["Width", "Depth", "Height"] as const) {
        await boxForm.getByRole("combobox", { name: dimension }).fill("500 mm")
      }
      await boxForm.getByRole("button", { name: "Create box", exact: true }).click()

      await invokeModelCommand(page, "Create", "Create sketch")
      await confirmSketchPlane(page, "xy")
      await drawOverlappingSweepProfilesForModifyingRevolve(page)
      await page.getByRole("button", { name: "Finish sketch" }).click()

      const viewport = page.getByRole("region", { name: "3D viewport" })
      await expect(viewport).toHaveAttribute("data-rendered-sketch-profile-count", "2", {
        timeout: 120_000,
      })
      await startRevolveWithOccludedProfile(page)
      const form = page.getByRole("form", { name: "Revolve profile" })
      await form.getByRole("button", { name: "Select a profile in the 3D viewport" }).click()
      await expandHistoryDetails(page)
      await page.getByRole("button", { name: "Hide Box 1" }).click()
      await clickSavedProfileInViewport(page, "Sketch 1 · Profile 2", true)
      await expandHistoryDetails(page)
      await page.getByRole("button", { name: "Show Box 1" }).click()
      await expect(form.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
      await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
      await form.getByRole("radio", { name: resultOperationLabels[operation], exact: true }).check()
      await expect(
        form.getByRole("button", { name: "Select Target body in 3D", exact: true }),
      ).toHaveText("Box 1")
      await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
      await form.getByRole("button", { name: "Create revolve", exact: true }).click()
      await expect(form).toHaveCount(0, { timeout: 30_000 })

      const revolveRow = page.getByRole("treeitem", { name: "Revolve 1", exact: true })
      await expect(revolveRow).toBeVisible()
      const revolveId = await revolveRow.evaluate((row) =>
        row.closest("[data-history-id]")?.getAttribute("data-history-id"),
      )
      expect(revolveId).toBeTruthy()
      await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
      await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
      await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
        timeout: 120_000,
      })
      await page.getByRole("treeitem", { name: "Revolve 1", exact: true }).click()
      const editForm = page.getByRole("form", { name: "Edit revolve" })
      await expect(
        editForm.getByRole("radio", { name: resultOperationLabels[operation], exact: true }),
      ).toBeChecked()
      await expect(editForm.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
      await expect(editForm.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
      await expect(
        editForm.getByRole("button", { name: "Select Target body in 3D", exact: true }),
      ).toHaveText("Box 1")

      await editForm.getByRole("button", { name: "Cancel" }).click()
      await toolbar.getByRole("button", { name: "Revolve", exact: true }).click()
      const downstreamForm = page.getByRole("form", { name: "Revolve profile" })
      await expect(
        page.getByRole("heading", { name: "Revolve profile", exact: true }),
      ).toBeVisible()
      await expect(downstreamForm).toHaveCount(0)
      await viewport
        .getByRole("combobox", { name: "Select saved profile" })
        .selectOption({ label: "Sketch 1 · Profile 1" })
      await expect(downstreamForm.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
      await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
      const downstreamProfileSelector = downstreamForm.getByRole("button", {
        name: "Select a profile in the 3D viewport",
      })
      await downstreamProfileSelector.click()
      await expect(downstreamProfileSelector).toHaveAttribute("aria-pressed", "true")
      await expandHistoryDetails(page)
      await page.getByRole("button", { name: "Hide Revolve 1" }).click()
      await clickSavedProfileInViewport(page, "Sketch 1 · Profile 2", true)
      await expandHistoryDetails(page)
      await page.getByRole("button", { name: "Show Revolve 1" }).click()
      await expect(downstreamForm.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
      await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
      await downstreamForm
        .getByRole("radio", { name: resultOperationLabels[operation], exact: true })
        .check()
      const downstreamTarget = downstreamForm.getByRole("button", {
        name: "Select Target body in 3D",
        exact: true,
      })
      await expect(downstreamTarget).toHaveText("Box 1")
      await expect(downstreamForm.locator('select[name="targetFeatureId"]')).toHaveValue(
        JSON.stringify([revolveId, "result"]),
      )
      await downstreamForm.getByRole("button", { name: "Cancel" }).click()
    })
  }

  test("blocks saving while the exact multi-profile preview has failed", async ({ page }) => {
    test.setTimeout(180_000)
    await page.setViewportSize({ width: 1440, height: 1000 })
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible({
      timeout: 120_000,
    })
    const toolbar = page.getByRole("toolbar", { name: "Model commands" })
    await invokeModelCommand(page, "Primitives", "Box")
    const boxForm = page.getByRole("form", { name: "Create box" })
    for (const dimension of ["Width", "Depth", "Height"] as const) {
      await boxForm.getByRole("combobox", { name: dimension }).fill("1 mm")
    }
    await expect(boxForm.getByRole("button", { name: "Create box", exact: true })).toBeEnabled({
      timeout: 120_000,
    })
    await boxForm.getByRole("button", { name: "Create box", exact: true }).click()

    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawTwoProfilesAwayFromOriginAxes(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()

    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-sketch-profile-count", "2", {
      timeout: 120_000,
    })
    await clickSavedProfileInViewport(page, "Sketch 1 · Profile 1")
    await toolbar.getByRole("button", { name: "Revolve", exact: true }).click()
    const form = page.getByRole("form", { name: "Revolve profile" })
    await form.getByRole("button", { name: "Select a profile in the 3D viewport" }).click()
    await clickSavedProfileInViewport(page, "Sketch 1 · Profile 2", true)
    await form.getByRole("radio", { name: resultOperationLabels.intersect, exact: true }).check()

    await expect(viewport).toHaveAttribute("data-preview-status", "error", {
      timeout: 120_000,
    })
    const submit = form.getByRole("button", { name: "Create revolve", exact: true })
    await expect(submit).toBeDisabled()
    await submit.click({ force: true })
    await expect(page.getByRole("treeitem", { name: "Revolve 1", exact: true })).toHaveCount(0)
  })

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
    await drawTwoProfilesAwayFromOriginAxes(page)
    await page.getByRole("button", { name: "Finish sketch" }).click()

    const toolbar = page.getByRole("toolbar", { name: "Model commands" })
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-sketch-profile-count", "2", {
      timeout: 120_000,
    })
    const profilePicker = viewport.getByRole("combobox", { name: "Select saved profile" })
    await clickSavedProfileInViewport(page, "Sketch 1 · Profile 1")
    await toolbar.getByRole("button", { name: "Revolve", exact: true }).click()
    let form = page.getByRole("form", { name: "Revolve profile" })
    await expect(form.getByText("Sketch 1 · Profile 2", { exact: true })).toHaveCount(0)
    await form.getByRole("button", { name: "Select a profile in the 3D viewport" }).click()
    await profilePicker.selectOption({ label: "Sketch 1 · Profile 2" })
    await form.getByRole("button", { name: "Remove Sketch 1 · Profile 1", exact: true }).click()
    await expect(form.getByText("Sketch 1 · Profile 1", { exact: true })).toHaveCount(0)
    await expect(form).toBeVisible()
    await expect(form.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
    await form.getByRole("button", { name: "Create revolve", exact: true }).click()
    await expect(form).toHaveCount(0, { timeout: 30_000 })

    await page.getByRole("treeitem", { name: "Revolve 1", exact: true }).click()
    const editForm = page.getByRole("form", { name: "Edit revolve" })
    await expect(editForm.getByText("Sketch 1 · Profile 2", { exact: true })).toBeVisible()
    await editForm.getByRole("button", { name: "Select a profile in the 3D viewport" }).click()
    await profilePicker.selectOption({ label: "Sketch 1 · Profile 1" })
    await editForm.getByRole("button", { name: "Remove Sketch 1 · Profile 2", exact: true }).click()
    await expect(editForm.getByText("Sketch 1 · Profile 2", { exact: true })).toHaveCount(0)
    await expect(editForm).toBeVisible()
    await expect(editForm.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
    await editForm.getByRole("button", { name: "Update revolve", exact: true }).click()
    await expect(editForm).toHaveCount(0, { timeout: 30_000 })

    await page.getByRole("treeitem", { name: "Variables", exact: true }).click()
    const variables = page.getByRole("dialog", { name: "Variables", exact: true })
    await variables
      .getByRole("button", { name: "Done", exact: true })
      .filter({ hasText: "Done" })
      .click()
    await expect(variables).toHaveCount(0)
    await page.getByRole("treeitem", { name: "Revolve 1", exact: true }).click()
    form = page.getByRole("form", { name: "Edit revolve" })
    await expect(form.getByText("Sketch 1 · Profile 1", { exact: true })).toBeVisible()
  })

  test("creates, previews, edits, and reopens a graphical sketch-line-axis solid", async ({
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
    const boxForm = page.getByRole("form", { name: "Create box" })
    for (const dimension of ["Width", "Depth", "Height"] as const) {
      await boxForm.getByRole("combobox", { name: dimension }).fill("500 mm")
    }
    await boxForm.getByRole("button", { name: "Create box", exact: true }).click()

    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawProfileAwayFromBothOriginAxes(page)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    const viewport = page.getByRole("region", { name: "3D viewport" })
    await startRevolveWithOccludedProfile(page)
    const form = page.getByRole("form", { name: "Revolve profile" })
    await expect(form.getByRole("combobox", { name: "Angle" })).toHaveValue("360 deg")
    await expect(viewport).toHaveAttribute("data-sketch-reference-candidate-count", "8")
    await viewport
      .getByRole("combobox", { name: "Select a Revolve axis with the keyboard" })
      .selectOption({ label: "Sketch 1 · Line 1" })
    await expect(form.getByText("Sketch 1 · Line 1")).toBeVisible()

    await form.getByRole("button", { name: "Cancel" }).click()
    await startRevolveWithOccludedProfile(page)
    const reopenedCreateForm = page.getByRole("form", { name: "Revolve profile" })
    await expect(
      reopenedCreateForm.getByText(
        "Click a highlighted sketch line or straight model edge in the 3D viewport, or use X/Y above.",
      ),
    ).toBeVisible()
    await expect(
      reopenedCreateForm.getByRole("button", { name: "Horizontal sketch axis (X)" }),
    ).toHaveAttribute("aria-pressed", "true")
    await viewport
      .getByRole("combobox", { name: "Select a Revolve axis with the keyboard" })
      .selectOption({ label: "Sketch 1 · Line 1" })
    await expect(reopenedCreateForm.getByText("Sketch 1 · Line 1")).toBeVisible()
    await reopenedCreateForm.getByRole("combobox", { name: "Angle" }).fill("180 deg")
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", {
      timeout: 120_000,
    })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "1")
    await reopenedCreateForm.getByRole("button", { name: "Create revolve", exact: true }).dblclick()
    await expect(reopenedCreateForm).toHaveCount(0, { timeout: 30_000 })

    await expect(page.getByRole("treeitem", { name: "Revolve 1", exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "2", {
      timeout: 120_000,
    })
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    await page.getByRole("treeitem", { name: "Revolve 1", exact: true }).click()
    const editForm = page.getByRole("form", { name: "Edit revolve" })
    await expect(editForm.getByText("Sketch 1 · Line 1")).toBeVisible()
    await expect(editForm.getByRole("combobox", { name: "Angle" })).toHaveValue("180 deg")
    await editForm.getByRole("combobox", { name: "Angle" }).fill("270 deg")
    await editForm.getByRole("radio", { name: resultOperationLabels.remove, exact: true }).check()
    await editForm.getByRole("combobox", { name: "Target body", exact: true }).click()
    await page.getByRole("combobox", { name: "Search options…", exact: true }).fill("Box 1")
    await page.getByRole("option", { name: "Box 1", exact: true }).click()
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", {
      timeout: 120_000,
    })
    await editForm.getByRole("button", { name: "Update revolve", exact: true }).click()
    await expect(editForm).toHaveCount(0, { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    await page.reload()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible({
      timeout: 30_000,
    })
    await expect(page.getByRole("treeitem", { name: "Revolve 1", exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-preview-status", "idle", { timeout: 30_000 })
    await expect(viewport).toHaveAttribute("data-preview-feature-count", "0")
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
      timeout: 120_000,
    })
    await page.getByRole("treeitem", { name: "Revolve 1", exact: true }).click()
    const reopenedForm = page.getByRole("form", { name: "Edit revolve" })
    await expect(reopenedForm.getByRole("combobox", { name: "Angle" })).toHaveValue("270 deg")
    await expect(reopenedForm.getByText("Sketch 1 · Line 1")).toBeVisible()
    await expect(
      reopenedForm.getByRole("radio", { name: resultOperationLabels.remove, exact: true }),
    ).toBeChecked()
    await expect(
      reopenedForm.getByRole("button", { name: "Select Target body in 3D", exact: true }),
    ).toHaveText("Box 1")
  })

  test("persists a stable straight model-edge axis selected from the viewport", async ({
    page,
  }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    const toolbar = page.getByRole("toolbar", { name: "Model commands" })
    await invokeModelCommand(page, "Primitives", "Box")
    await page
      .getByRole("form", { name: "Create box" })
      .getByRole("button", { name: "Create box", exact: true })
      .click()
    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawProfileAwayFromBothOriginAxes(page)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await clickSavedProfileInViewport(page, "Sketch 1 · Profile 1")
    await toolbar.getByRole("button", { name: "Revolve", exact: true }).click()

    const form = page.getByRole("form", { name: "Revolve profile" })
    const picker = viewport.getByRole("combobox", {
      name: "Select a Revolve axis with the keyboard",
    })
    const modelEdgeOption = picker
      .locator("option")
      .filter({ hasText: /^Box 1 · Edge \d+$/ })
      .first()
    await expect(modelEdgeOption).toBeAttached()
    const optionValue = await modelEdgeOption.getAttribute("value")
    if (!optionValue) throw new Error("The model-edge axis option has no value.")
    const selectedLabel = await modelEdgeOption.textContent()
    if (!selectedLabel) throw new Error("The model-edge axis option has no readable label.")
    await picker.selectOption(optionValue)
    await expect(form.getByText(selectedLabel, { exact: true })).toBeVisible()
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
    await form.getByRole("button", { name: "Create revolve", exact: true }).click()
    await expect(form).toHaveCount(0, { timeout: 30_000 })

    await expect(page.getByRole("treeitem", { name: "Revolve 1", exact: true })).toBeVisible()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page.reload()
    await page.getByRole("treeitem", { name: "Revolve 1", exact: true }).click()
    await expect(
      page.getByRole("form", { name: "Edit revolve" }).getByText(selectedLabel, { exact: true }),
    ).toBeVisible()
  })

  test("authors symmetric and two-sided extents and restores them after reload", async ({
    page,
  }) => {
    test.setTimeout(180_000)
    await page.setViewportSize({ width: 1440, height: 1000 })
    await page.goto("/")
    const saved = page
      .getByRole("status", { name: "Project save status", exact: true })
      .filter({ hasText: /^Saved$/ })
    await expect(saved).toBeVisible({ timeout: 120_000 })
    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawProfileAwayFromBothOriginAxes(page)
    const toolbar = page.getByRole("toolbar", { name: "Model commands" })
    await toolbar.getByRole("button", { name: "Revolve", exact: true }).click()
    const form = page.getByRole("form", { name: "Revolve profile" })
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })

    await operationChoice(form, "Extent").select("symmetric")
    await form.getByRole("combobox", { name: "Total angle" }).fill("90 deg")
    await expect(form.getByRole("checkbox", { name: "Reverse direction" })).toBeDisabled()
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
    await form.getByRole("button", { name: "Create revolve", exact: true }).click()
    await expect(form).toHaveCount(0, { timeout: 30_000 })
    const revolveRow = page.getByRole("treeitem", { name: "Revolve 1", exact: true })
    await toolbar.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(revolveRow).toHaveCount(0)
    await toolbar.getByRole("button", { name: "Redo", exact: true }).click()
    await expect(revolveRow).toHaveCount(1)
    await expect(saved).toBeVisible({ timeout: 30_000 })

    await page.reload()
    await page.getByRole("treeitem", { name: "Revolve 1", exact: true }).click()
    const editForm = page.getByRole("form", { name: "Edit revolve" })
    await operationChoice(editForm, "Extent").expectValue("symmetric")
    await expect(editForm.getByRole("combobox", { name: "Total angle" })).toHaveValue("90 deg")

    await operationChoice(editForm, "Extent").select("two-sided")
    await editForm.getByRole("combobox", { name: "First angle" }).fill("300 deg")
    await editForm.getByRole("combobox", { name: "Second angle" }).fill("61 deg")
    // More than one turn has no valid preview, so Apply stays blocked.
    const update = editForm.getByRole("button", { name: "Update revolve", exact: true })
    await expect(update).toBeDisabled()
    await editForm.getByRole("combobox", { name: "Second angle" }).fill("45 deg")
    await editForm.getByRole("checkbox", { name: "Reverse direction" }).check()
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
    await editForm.getByRole("button", { name: "Update revolve", exact: true }).click()
    await expect(editForm).toHaveCount(0, { timeout: 30_000 })
    await expect(saved).toBeVisible({ timeout: 30_000 })

    await page.reload()
    await page.getByRole("treeitem", { name: "Revolve 1", exact: true }).click()
    const reopened = page.getByRole("form", { name: "Edit revolve" })
    await operationChoice(reopened, "Extent").expectValue("two-sided")
    await expect(reopened.getByRole("combobox", { name: "Second angle" })).toHaveValue("45 deg")
    await expect(reopened.getByRole("checkbox", { name: "Reverse direction" })).toBeChecked()
  })

  test("stops at the first contact with an exact end body", async ({ page }) => {
    test.setTimeout(180_000)
    await page.setViewportSize({ width: 1440, height: 1000 })
    await page.goto("/")
    const saved = page
      .getByRole("status", { name: "Project save status", exact: true })
      .filter({ hasText: /^Saved$/ })
    await expect(saved).toBeVisible({ timeout: 120_000 })
    // A blocker below the sketch plane on the negative X side: a profile in +X revolving about
    // +Y first meets its x = 0 face after a quarter turn.
    await invokeModelCommand(page, "Primitives", "Box")
    const boxForm = page.getByRole("form", { name: "Create box" })
    await boxForm.getByRole("combobox", { name: "Width", exact: true }).fill("2000 mm")
    await boxForm.getByRole("combobox", { name: "Depth", exact: true }).fill("4000 mm")
    await boxForm.getByRole("combobox", { name: "Height", exact: true }).fill("1999.5 mm")
    await boxForm.getByRole("combobox", { name: "Origin X", exact: true }).fill("-1000 mm")
    await boxForm.getByRole("combobox", { name: "Origin Z", exact: true }).fill("-2000 mm")
    await boxForm.getByRole("button", { name: "Create box", exact: true }).click()
    await expect(page.getByRole("treeitem", { name: "Box 1", exact: true })).toBeVisible()

    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xy")
    await drawProfileAwayFromBothOriginAxes(page)
    const toolbar = page.getByRole("toolbar", { name: "Model commands" })
    await toolbar.getByRole("button", { name: "Revolve", exact: true }).click()
    const form = page.getByRole("form", { name: "Revolve profile" })
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await form.getByRole("button", { name: "Vertical sketch axis (Y)" }).click()
    await operationChoice(form, "End condition").select("up-to-body")
    await expect(operationChoice(form, "Extent").control).toHaveCount(0)
    await form.getByRole("combobox", { name: "End body" }).click()
    await page.getByRole("combobox", { name: "Search options…" }).fill("Box 1")
    await page.getByRole("option", { name: "Box 1 · result" }).click()
    await expect(viewport).toHaveAttribute("data-preview-status", "ready", { timeout: 120_000 })
    await form.getByRole("button", { name: "Create revolve", exact: true }).click()
    await expect(form).toHaveCount(0, { timeout: 30_000 })
    await expect(saved).toBeVisible({ timeout: 30_000 })

    await page.reload()
    await page.getByRole("treeitem", { name: "Revolve 1", exact: true }).click()
    const editForm = page.getByRole("form", { name: "Edit revolve" })
    await operationChoice(editForm, "End condition").expectValue("up-to-body")
    await expect(
      editForm.getByRole("button", { name: "Select End body in 3D", exact: true }),
    ).toHaveText("Box 1 · result")
  })
})
