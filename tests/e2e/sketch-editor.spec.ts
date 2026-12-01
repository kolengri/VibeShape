import type { Locator } from "@playwright/test"
import { expect, test } from "./fixtures"
import { expandHistoryDetails, invokeModelCommand } from "./model-command-support"
import {
  addDimension,
  clickSketchEntity,
  clickSketchEntityAt,
  confirmSketchPlane,
  constraintManager,
  drawRectangle,
  expectUncoveredControl,
  openConstraintManager,
  selectModelEdgeInViewport,
  selectOriginPlaneInViewport,
  selectSketchEntities,
  selectSketchTool,
  sketchScreenPoint,
  unobscuredDrawingBounds,
} from "./sketch-helpers"

/** The first row from `y` toward the canvas center where a pointer reaches the drawing itself. */
async function freeDrawingRow(drawing: Locator, x: number, y: number, direction: 1 | -1) {
  for (let offset = 0; offset <= 160; offset += 4) {
    const row = y + direction * offset
    const free = await drawing.evaluate(
      (element, [pointX, pointY]) => {
        const target = element.ownerDocument.elementFromPoint(pointX ?? 0, pointY ?? 0)
        return target !== null && element.contains(target)
      },
      [x, row],
    )
    if (free) return row
  }
  throw new Error("No free drawing row near the requested edge.")
}

test.describe("full sketch editor", () => {
  test("applies a preselected constraint once and keeps the repeatable tool active", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await page.getByRole("button", { name: "Point", exact: true }).click()
    await page.keyboard.down("Shift")
    await page.mouse.click(bounds.x + bounds.width * 0.62, bounds.y + bounds.height * 0.62)
    await page.keyboard.up("Shift")
    await selectSketchEntities(page, drawing, "point", [0])
    await expect(page.getByRole("toolbar", { name: "Sketch precision tools" })).toBeVisible()

    await selectSketchTool(page, "Constraint tools", "Fix")
    const modelToolbar = page.getByRole("toolbar", { name: "Model commands" })
    await expect(modelToolbar.getByRole("button", { name: "Fix", exact: true })).toHaveAttribute(
      "aria-pressed",
      "true",
    )
    await expect(page.getByRole("toolbar", { name: "Sketch precision tools" })).toHaveCount(0)

    await openConstraintManager(page)
    const manager = page.getByRole("dialog", { name: /^Constraint manager \(\d+\)$/ })
    const fixedConstraint = manager.getByRole("listitem").filter({ hasText: "Fix point" })
    await expect(fixedConstraint).toHaveCount(1)

    await modelToolbar.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(fixedConstraint).toHaveCount(0)
    await expect(modelToolbar.getByRole("button", { name: "Fix", exact: true })).toHaveAttribute(
      "aria-pressed",
      "true",
    )
  })

  test("uses an exact elliptical edge from a rebuilt extrusion", async ({ page }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    await selectSketchTool(page, "Circle tools", "Center-point ellipse")
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.7, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.35)
    await expect(drawing.locator('[data-sketch-entity-type="ellipse"]')).toHaveCount(1)

    await page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Extrude", exact: true })
      .click()
    const extrusionForm = page.getByRole("form", { name: "Extrude profile" })
    await expect(extrusionForm).toBeVisible()
    await extrusionForm.getByRole("button", { name: "Create extrusion", exact: true }).click()
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
      timeout: 120_000,
    })

    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Use external geometry", exact: true }).click()
    const ellipseEdge = page
      .getByRole("button", { name: /Extrusion 1 · Elliptical edge \d+/ })
      .first()
    await expect(ellipseEdge).toBeVisible({ timeout: 120_000 })
    const sourceLabel = await ellipseEdge.getAttribute("aria-label")
    if (!sourceLabel) throw new Error("The exact model ellipse edge must expose a source label.")
    await ellipseEdge.focus()
    await page.keyboard.press("Enter")

    const sketchPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    await expect(sketchPanel.getByText(sourceLabel, { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    await expect(sketchPanel.getByText(sourceLabel, { exact: true })).toBeVisible()
  })

  test("wakes a coplanar circular model edge without activating Use", async ({ page }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    await invokeModelCommand(page, "Primitives", "Cylinder")
    const createCylinderForm = page.getByRole("form", { name: "Create cylinder" })
    const cylinderRadius = Number.parseFloat(
      await createCylinderForm.getByRole("combobox", { name: "Radius" }).inputValue(),
    )
    expect(cylinderRadius).toBeGreaterThan(0)
    await createCylinderForm.getByRole("button", { name: "Create cylinder", exact: true }).click()
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
      timeout: 120_000,
    })

    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const sourcePoint = await drawing.evaluate((element, radius) => {
      const svg = element as unknown as {
        getBoundingClientRect(): { height: number; left: number; top: number; width: number }
        viewBox: {
          baseVal: { height: number; width: number; x: number; y: number }
        }
      }
      const bounds = svg.getBoundingClientRect()
      const viewBox = svg.viewBox.baseVal
      if (!(bounds.width > 0 && bounds.height > 0 && viewBox.width > 0 && viewBox.height > 0)) {
        throw new Error("The sketch viewport requires a measurable coordinate system.")
      }
      const sketchPoint = { x: 0, y: radius }
      return {
        x: bounds.left + ((sketchPoint.x - viewBox.x) / viewBox.width) * bounds.width,
        y: bounds.top + ((-sketchPoint.y - viewBox.y) / viewBox.height) * bounds.height,
      }
    }, cylinderRadius)
    await page.getByRole("button", { name: "Point", exact: true }).click()
    await page.keyboard.down("Shift")
    await page.mouse.move(sourcePoint.x, sourcePoint.y)
    await expect(drawing.locator("[data-sketch-inference]")).toHaveCount(0)
    await page.keyboard.up("Shift")
    await page.mouse.move(sourcePoint.x + 2, sourcePoint.y)

    await expect(drawing.locator('[data-sketch-inference="quadrant"]')).toBeVisible()
    const inferenceStatus = page.locator("[data-sketch-external-inference-label]")
    await expect(inferenceStatus).toContainText(/Cylinder 1 · Circular edge \d+/)
    const sourceLabel = (await inferenceStatus.textContent())?.replace("External inference · ", "")
    if (!sourceLabel)
      throw new Error("Model-curve inference must expose its resolved source label.")
    await expect(page.locator("[data-sketch-model-inference-highlight]")).toBeVisible()
    await page.mouse.click(sourcePoint.x + 2, sourcePoint.y)

    const sketchPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    await expect(sketchPanel.getByText(sourceLabel, { exact: true })).toBeVisible()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Point on curve", { exact: true })).toBeVisible()
    await expect(constraintManager(page).getByText("Vertical", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await expect(sketchPanel.getByText(sourceLabel, { exact: true })).toBeVisible()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Point on curve", { exact: true })).toBeVisible()
    await expect(constraintManager(page).getByText("Vertical", { exact: true })).toBeVisible()
  })

  test("wakes an offset model-circle center without activating Use", async ({ page }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    await invokeModelCommand(page, "Primitives", "Cylinder")
    const createCylinderForm = page.getByRole("form", { name: "Create cylinder" })
    await createCylinderForm.getByRole("combobox", { name: "Origin X" }).fill("30 mm")
    await createCylinderForm.getByRole("combobox", { name: "Origin Y" }).fill("20 mm")
    await createCylinderForm.getByRole("button", { name: "Create cylinder", exact: true }).click()
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
      timeout: 120_000,
    })

    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    // The drawing renders through its plane projection, so the SVG viewBox is not sketch space.
    const center = await sketchScreenPoint(drawing, 30, 20)
    await page.getByRole("button", { name: "Point", exact: true }).click()

    await page.keyboard.down("Shift")
    await page.mouse.move(center.x, center.y)
    await expect(drawing.locator('[data-sketch-inference="coincident"]')).toHaveCount(0)
    await page.keyboard.up("Shift")
    await page.mouse.move(center.x + 2, center.y)

    await expect(drawing.locator('[data-sketch-inference="coincident"]')).toBeVisible()
    const inferenceStatus = page.locator("[data-sketch-external-inference-label]")
    await expect(inferenceStatus).toContainText(/Cylinder 1 · Circular edge \d+/)
    const sourceLabel = (await inferenceStatus.textContent())?.replace("External inference · ", "")
    if (!sourceLabel) {
      throw new Error("Model-curve center inference must expose its resolved source label.")
    }
    await expect(page.locator("[data-sketch-model-inference-highlight]")).toBeVisible()
    await page.mouse.click(center.x + 2, center.y)

    const sketchPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    await expect(sketchPanel.getByText(sourceLabel, { exact: true })).toBeVisible()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Coincident", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await expect(sketchPanel.getByText(sourceLabel, { exact: true })).toBeVisible()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Coincident", { exact: true })).toBeVisible()
  })

  test("wakes a coplanar model vertex without activating Use and preserves the reference", async ({
    page,
  }) => {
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
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")

    await page.getByRole("button", { name: "Use external geometry", exact: true }).click()
    const vertexCandidate = page.getByRole("button", { name: /Box 1 · Vertex \d+/ }).first()
    const candidateBounds = await vertexCandidate.boundingBox()
    if (!candidateBounds) throw new Error("A projected Box vertex must be measurable.")
    await page.getByRole("button", { name: "Point", exact: true }).click()

    const pointer = {
      x: candidateBounds.x + candidateBounds.width / 2,
      y: candidateBounds.y + candidateBounds.height / 2,
    }
    await page.mouse.move(pointer.x, pointer.y)
    const inferenceStatus = page.locator("[data-sketch-external-inference-label]")
    await expect(inferenceStatus).toContainText(/External inference · Box 1 · Vertex \d+/)
    const sourceLabel = (await inferenceStatus.textContent())?.replace("External inference · ", "")
    if (!sourceLabel) throw new Error("Model inference must expose its resolved source label.")
    await expect(page.locator("[data-sketch-model-inference-highlight]")).toBeVisible()
    await page.mouse.click(pointer.x, pointer.y)

    const sketchPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    await expect(sketchPanel.getByText(sourceLabel, { exact: true })).toBeVisible()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Coincident", { exact: true })).toBeVisible()
    const externalRelation = page.getByRole("button", {
      name: "Select external relation Coincident",
    })
    await expect(externalRelation).toHaveAttribute("data-sketch-constraint-source", "external")
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await expect(sketchPanel.getByText(sourceLabel, { exact: true })).toBeVisible()
    await expect(externalRelation).toHaveAttribute("data-sketch-constraint-source", "external")
  })

  test("keeps the external reference actions clear of the viewport view controls", async ({
    page,
  }) => {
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
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")
    await expectUncoveredControl(
      page.getByRole("button", { name: "Intersect planar face", exact: true }),
    )
    await expectUncoveredControl(
      page.getByRole("button", { name: "Show all point dimensions", exact: true }),
    )
    // Pierce needs one selected sketch point; the Box supplies linear model-edge candidates.
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const free = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Point", exact: true }).click()
    await page.keyboard.down("Shift")
    await page.mouse.click(free.x + free.width * 0.2, free.y + free.height * 0.3)
    await page.keyboard.up("Shift")
    await selectSketchEntities(page, drawing, "point", [0])
    const pierce = page.getByRole("button", { name: "Pierce to external line", exact: true })
    await expect(pierce).toBeEnabled()
    await expectUncoveredControl(pierce)
  })

  test("intersects a planar model face through the real OCCT worker and rebuilds the saved sketch", async ({
    page,
  }) => {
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
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")

    const noReferences = page.getByText("No external geometry is in use.", { exact: true })
    await expect(noReferences).toBeVisible()
    const intersection = page.getByRole("button", { name: "Intersect planar face", exact: true })
    await intersection.click()

    const viewport = page.locator("section[data-sketch-context-mode='orbit']")
    await expect(viewport).toBeVisible()
    await expect(
      viewport.getByText("Intersection · Select one planar model face", { exact: true }),
    ).toBeVisible()
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await expect(intersection).toHaveAttribute("aria-pressed", "false")
    await intersection.click()
    await expect(viewport).toBeVisible()
    const canvasBounds = await viewport.locator("canvas").boundingBox()
    if (!canvasBounds) throw new Error("The 3D intersection-selection canvas is not visible.")

    const centerX = canvasBounds.x + canvasBounds.width / 2
    const centerY = canvasBounds.y + canvasBounds.height / 2
    await page.mouse.move(centerX, centerY)
    await page.mouse.down({ button: "middle" })
    await page.mouse.move(centerX + 100, centerY - 60, { steps: 8 })
    await page.mouse.up({ button: "middle" })

    let selected = false
    for (let offsetY = -120; offsetY <= 120 && !selected; offsetY += 16) {
      for (let offsetX = -180; offsetX <= 180; offsetX += 16) {
        await page.mouse.click(centerX + offsetX, centerY + offsetY)
        if (!(await noReferences.isVisible())) {
          selected = true
          break
        }
      }
    }
    expect(selected).toBe(true)

    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    await expect(drawing.locator("[data-sketch-external-line-id]")).toHaveCount(1)
    await expect(drawing.getByText("Empty sketch", { exact: true })).toHaveCount(0)

    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await expect(page.getByRole("region", { name: "3D viewport" })).toHaveAttribute(
      "data-rendered-sketch-count",
      "1",
    )
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await expect(drawing.locator("[data-sketch-external-line-id]")).toHaveCount(1)
    await expect(
      page.getByRole("complementary", { name: "Task panel" }).getByText(/^Box 1 · Face \d+$/),
    ).toBeVisible()
  })

  test("keeps and repairs a model edge across source-feature deletion", async ({ page }) => {
    test.setTimeout(45_000)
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
    await invokeModelCommand(page, "Primitives", "Box")
    await page
      .getByRole("form", { name: "Create box" })
      .getByRole("button", { name: "Create box", exact: true })
      .click()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")

    await page.getByRole("button", { name: "Use external geometry", exact: true }).click()
    await expect(
      page.getByText("Use · Select sketch geometry, a model vertex, or a model edge", {
        exact: true,
      }),
    ).toBeVisible()
    const normalEdgeCandidate = page.getByRole("button", { name: /Box 1 · Edge \d+/ }).first()
    const normalEdgeLabel = await normalEdgeCandidate.getAttribute("aria-label")
    if (!normalEdgeLabel) throw new Error("A labeled normal-view Box edge must be available.")
    await normalEdgeCandidate.focus()
    await expect(page.getByText(`Use reference: ${normalEdgeLabel}`, { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()
    const referenceSelect = page.getByRole("combobox", {
      name: "Select a reference with the keyboard",
    })
    await referenceSelect.focus()
    const edgeOption = referenceSelect
      .locator("option")
      .filter({ hasText: /Box 1 · Edge \d+/ })
      .first()
    const edgeLabel = await edgeOption.textContent()
    const edgeValue = await edgeOption.getAttribute("value")
    if (!edgeLabel || !edgeValue) throw new Error("The Box edge option must be available.")
    await referenceSelect.selectOption(edgeValue)

    const taskPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    await expect(taskPanel.getByText(edgeLabel, { exact: true })).toBeVisible()
    await expect(taskPanel.getByText(/primitive\.box\.edge/)).toHaveCount(0)
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()

    await expect(taskPanel.getByText(edgeLabel, { exact: true })).toBeVisible()
    await expect(taskPanel.getByText(/primitive\.box\.edge/)).toHaveCount(0)

    await taskPanel.getByRole("button", { name: "Replace reference" }).click()
    const cancelReplacement = taskPanel.getByRole("button", {
      name: "Cancel reference replacement",
    })
    await expect(cancelReplacement).toHaveAttribute("aria-pressed", "true")
    await cancelReplacement.click()
    await expect(taskPanel.getByText(edgeLabel, { exact: true })).toBeVisible()
    await expect(taskPanel.getByRole("button", { name: "Replace reference" })).toHaveAttribute(
      "aria-pressed",
      "false",
    )

    await taskPanel.getByRole("button", { name: "Replace reference" }).click()
    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()
    const replacementSelect = page.getByRole("combobox", {
      name: "Select a reference with the keyboard",
    })
    const replacementOptions = replacementSelect
      .locator("option")
      .filter({ hasText: /Box 1 · Edge \d+/ })
    const replacementLabels = await replacementOptions.allTextContents()
    const replacementIndex = replacementLabels.findIndex((label) => label !== edgeLabel)
    if (replacementIndex < 0) {
      throw new Error("A different Box edge replacement must be available.")
    }
    const replacementOption = replacementOptions.nth(replacementIndex)
    const replacementLabel = replacementLabels[replacementIndex]
    const replacementValue = await replacementOption.getAttribute("value")
    if (!replacementLabel || !replacementValue) {
      throw new Error("The replacement Box edge option must be valid.")
    }
    await replacementSelect.selectOption(replacementValue)
    await expect(taskPanel.getByText(replacementLabel, { exact: true })).toBeVisible()
    await expect(taskPanel.getByText(edgeLabel, { exact: true })).toHaveCount(0)

    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await expect(taskPanel.getByText(replacementLabel, { exact: true })).toBeVisible()

    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await expandHistoryDetails(page)
    await page.getByRole("button", { name: "Actions for Box 1", exact: true }).click()
    await expect(page.getByRole("menuitem", { name: "Delete Box 1…", exact: true })).toBeEnabled()
    const preserveDelete = page.getByRole("menuitem", { name: "Delete and keep references" })
    await expect(preserveDelete).toBeEnabled()
    await preserveDelete.click()
    const preserveDialog = page.getByRole("alertdialog")
    await expect(
      preserveDialog.getByRole("heading", {
        name: "Delete Box 1 and keep sketch references?",
      }),
    ).toBeVisible()
    await expect(
      preserveDialog.getByText(`Sketch 1 — ${replacementLabel}`, { exact: true }),
    ).toBeVisible()
    await preserveDialog
      .getByRole("button", { name: "Delete and keep references", exact: true })
      .dblclick()

    await expect(page.getByRole("treeitem", { name: "Box 1", exact: true })).toHaveCount(0)
    // ADR-0103: the retained sketch becomes a typed repair intent shown on its History item.
    const history = page.getByRole("region", { name: "Feature history" })
    const repairSketch = history
      .locator("[data-history-id]")
      .filter({ has: page.getByRole("treeitem", { name: "Edit Sketch 1", exact: true }) })
      .getByRole("alert")
      .filter({ hasText: "Missing references — open this item to select replacement inputs." })
    await expect(repairSketch).toBeVisible()
    // The model browser flags the same repair intent instead of leaving the sketch looking healthy.
    const browserRepairCue = page
      .getByRole("complementary", { name: "Model tree", exact: true })
      .getByRole("button", { name: "Open Sketch 1 to select replacement references", exact: true })
    await expect(browserRepairCue).toBeVisible()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page.reload()
    await expandHistoryDetails(page)
    await expect(repairSketch).toBeVisible()
    await history.getByRole("treeitem", { name: "Edit Sketch 1", exact: true }).click()
    await taskPanel.getByRole("button", { name: "Replace reference" }).click()
    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()
    const orphanReplacementLabel = await selectModelEdgeInViewport(page, "Box 2")

    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await expect(repairSketch).toHaveCount(0)
    await expect(browserRepairCue).toHaveCount(0)

    await page.reload()
    await expect(repairSketch).toHaveCount(0)
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await expect(taskPanel.getByText(orphanReplacementLabel, { exact: true })).toBeVisible()
  })

  test("keeps one 3D canvas while switching between normal sketch edit and orbit context", async ({
    page,
  }) => {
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

    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1")
    const canvas = viewport.locator("canvas")
    await canvas.evaluate((element) => {
      element.dataset.testViewportIdentity = "persistent"
    })

    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)

    const passiveViewport = page.locator("section[data-passive='true']")
    // The passive section hosts the view controls, so only its canvas is hidden from assistive tech.
    await expect(passiveViewport.locator("canvas")).toHaveAttribute("aria-hidden", "true")
    await expect(passiveViewport).toHaveAttribute("data-rendered-feature-count", "1")
    await expect(passiveViewport.locator("canvas")).toHaveAttribute(
      "data-test-viewport-identity",
      "persistent",
    )

    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.mouse.click(bounds.x + bounds.width * 0.4, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.6, bounds.y + bounds.height * 0.45)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(1)

    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()
    const orbitViewport = page.locator("section[data-sketch-context-mode='orbit']")
    await expect(orbitViewport).toHaveAttribute("data-rendered-feature-count", "1")
    await expect(orbitViewport).toHaveAttribute("data-rendered-sketch-count", "0")
    await expect(orbitViewport.locator("canvas")).toHaveAttribute(
      "data-test-viewport-identity",
      "persistent",
    )
    await expect(drawing).toBeVisible()
    await expect(drawing).toHaveAttribute("data-sketch-spatial", "true")
    const orbitBounds = await orbitViewport.locator("canvas").boundingBox()
    if (!orbitBounds) throw new Error("The orbit context canvas is not visible.")
    await page.mouse.move(
      orbitBounds.x + orbitBounds.width / 2,
      orbitBounds.y + orbitBounds.height / 2,
    )
    await page.mouse.down({ button: "middle" })
    await page.mouse.move(
      orbitBounds.x + orbitBounds.width / 2 + 80,
      orbitBounds.y + orbitBounds.height / 2 - 40,
      { steps: 8 },
    )
    await page.mouse.up({ button: "middle" })

    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await expect(passiveViewport).toHaveAttribute("data-sketch-context-mode", "normal")
    await expect(drawing).toBeVisible()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(1)

    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    const restoredViewport = page.getByRole("region", { name: "3D viewport" })
    await expect(restoredViewport.locator("canvas")).toHaveAttribute(
      "data-test-viewport-identity",
      "persistent",
    )
    await expect(restoredViewport).toHaveAttribute("data-rendered-sketch-count", "1")
  })

  test("reopens a saved later sketch with earlier sketch and upstream body context", async ({
    page,
  }) => {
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

    const createSketch = toolbar.getByRole("button", { name: "Create sketch", exact: true })
    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    const firstStart = { x: bounds.x + bounds.width * 0.42, y: bounds.y + bounds.height * 0.5 }
    const firstEnd = { x: bounds.x + bounds.width * 0.62, y: bounds.y + bounds.height * 0.5 }
    await page.getByRole("button", { name: "Line", exact: true }).click()
    // Suppress inference so the line does not snap to the Box and add model references.
    await page.keyboard.down("Shift")
    await page.mouse.click(firstStart.x, firstStart.y)
    await page.mouse.click(firstEnd.x, firstEnd.y)
    await page.keyboard.up("Shift")
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await createSketch.click()
    await confirmSketchPlane(page, "xz")
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.keyboard.down("Shift")
    await page.mouse.click(bounds.x + bounds.width * 0.46, bounds.y + bounds.height * 0.58)
    await page.mouse.click(bounds.x + bounds.width * 0.66, bounds.y + bounds.height * 0.44)
    await page.keyboard.up("Shift")
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    const orbitSketch = page.getByRole("button", { name: "Orbit 3D view", exact: true })
    // A reopened saved sketch starts in the orbit context; switch to the normal view.
    await expect(orbitSketch).toHaveAttribute("aria-pressed", "true")
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await expect(drawing).toBeVisible()
    const normalContext = page.locator("section[data-sketch-context-mode='normal']")
    await expect(normalContext).toHaveAttribute("data-rendered-feature-count", "1")
    await expect(normalContext).toHaveAttribute("data-rendered-sketch-count", "0")
    await expect(drawing.locator("[data-sketch-context-geometry-count='3']")).toHaveCount(1)
    await expect(page.getByRole("group", { name: "Reference context" })).toContainText(
      "Sketch 1 · 3 entities",
    )
    await expect(page.getByText(/Edit point in History: later items are rolled back/)).toHaveCount(
      0,
    )
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(1)
    const earlierLine = drawing.locator("line[data-sketch-context-source-sketch-id]")
    await expect(earlierLine).toHaveCount(1)
    await expect(earlierLine).toHaveAttribute("stroke-dasharray", "5 4")

    await drawing.focus()
    await page.keyboard.press("Shift+H")
    await expect(drawing.locator("[data-sketch-context-geometry-count]")).toHaveCount(0)
    // Earlier sketches are hidden while the edited sketch stays visible: a mixed group state.
    const sketchVisibility = page.getByRole("button", { name: "Hide all sketches" })
    await expect(sketchVisibility).toHaveAttribute("aria-pressed", "mixed")

    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()
    const orbitContext = page.locator("section[data-sketch-context-mode='orbit']")
    await expect(orbitContext).toHaveAttribute("data-rendered-feature-count", "1")
    await expect(orbitContext).toHaveAttribute("data-rendered-sketch-count", "0")

    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await expect(normalContext).toHaveAttribute("data-rendered-sketch-count", "0")
    await expect(drawing.locator("[data-sketch-context-geometry-count]")).toHaveCount(0)

    await drawing.focus()
    await page.keyboard.press("Shift+H")
    await expect(sketchVisibility).toHaveAttribute("aria-pressed", "true")
    await expect(drawing.locator("[data-sketch-context-geometry-count='3']")).toHaveCount(1)

    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()
    await expect(orbitContext).toHaveAttribute("data-rendered-sketch-count", "1")
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await expect(drawing.locator("[data-sketch-context-geometry-count='3']")).toHaveCount(1)

    await page.getByRole("button", { name: "Hide Sketch 1" }).click()
    await expect(drawing.locator("[data-sketch-context-geometry-count]")).toHaveCount(0)
    await page.getByRole("button", { name: "Show Sketch 1" }).click()
    await expect(drawing.locator("[data-sketch-context-geometry-count='3']")).toHaveCount(1)

    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await expect(page.getByText(/Edit point in History: later items are rolled back/)).toBeVisible()
    await expect(orbitSketch).toHaveAttribute("aria-pressed", "true")
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await expect(normalContext).toHaveAttribute("data-rendered-feature-count", "1")
    await expect(normalContext).toHaveAttribute("data-rendered-sketch-count", "0")
    await expect(drawing.locator("[data-sketch-context-geometry-count]")).toHaveCount(0)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(1)
  })

  test("selects an earlier sketch line graphically in 3D across support frames", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")

    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const drawingBounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.mouse.click(
      drawingBounds.x + drawingBounds.width * 0.48,
      drawingBounds.y + drawingBounds.height * 0.46,
    )
    await page.mouse.click(
      drawingBounds.x + drawingBounds.width * 0.64,
      drawingBounds.y + drawingBounds.height * 0.46,
    )
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xz")
    await expect(drawing.locator("[data-sketch-context-geometry-count='3']")).toHaveCount(1)
    await page.getByRole("button", { name: "Hide Sketch 1" }).click()
    await expect(drawing.locator("[data-sketch-context-geometry-count]")).toHaveCount(0)
    await page.getByRole("button", { name: "Show Sketch 1" }).click()
    await expect(drawing.locator("[data-sketch-context-geometry-count='3']")).toHaveCount(1)
    await page.getByRole("button", { name: "Use external geometry", exact: true }).click()
    await expect(drawing.locator("[data-sketch-context-geometry-count='3']")).toHaveCount(1)
    await expect(
      drawing.locator("[data-sketch-available-external-geometry-count='3']"),
    ).toHaveCount(1)
    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()

    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-sketch-reference-candidate-count", "3")
    const canvasBounds = await viewport.locator("canvas").boundingBox()
    if (!canvasBounds) throw new Error("The 3D reference-selection canvas is not visible.")
    const referenceStatus = page.getByRole("status").filter({ hasText: "Use reference:" })
    const selectOther = page.getByRole("listbox", { name: "Select other reference" })
    let selected = false
    const centerX = canvasBounds.x + canvasBounds.width / 2
    const centerY = canvasBounds.y + canvasBounds.height / 2
    for (let offsetY = -48; offsetY <= 48 && !selected; offsetY += 8) {
      for (let offsetX = -320; offsetX <= 320; offsetX += 8) {
        const x = centerX + offsetX
        const y = centerY + offsetY
        await page.mouse.move(x, y)
        await page.evaluate("new Promise((resolve) => requestAnimationFrame(() => resolve()))")
        if (await referenceStatus.isVisible()) {
          await page.keyboard.press("Backquote")
          if (await selectOther.isVisible()) {
            await selectOther.getByRole("option", { name: /Line/ }).click()
            selected = true
            break
          }
        }
      }
    }
    expect(selected).toBe(true)

    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await expect(drawing.locator("[data-sketch-external-line-count='1']")).toHaveCount(1)

    await page.getByRole("button", { name: "Point", exact: true }).click()
    const externalLine = drawing.locator("[data-sketch-external-line-id] line").last()
    const snapPoint = await externalLine.evaluate((element) => {
      const line = element as unknown as {
        getAttribute(name: string): string | null
        getScreenCTM(): { a: number; b: number; c: number; d: number; e: number; f: number } | null
      }
      const matrix = line.getScreenCTM()
      if (!matrix) throw new Error("The external line requires a screen transform.")
      const x = Number(line.getAttribute("x1")) * 0.7 + Number(line.getAttribute("x2")) * 0.3
      const y = Number(line.getAttribute("y1")) * 0.7 + Number(line.getAttribute("y2")) * 0.3
      return {
        x: matrix.a * x + matrix.c * y + matrix.e,
        y: matrix.b * x + matrix.d * y + matrix.f,
      }
    })
    await page.mouse.move(snapPoint.x, snapPoint.y)
    await expect(drawing.locator('[data-sketch-inference="point-on-line"]')).toBeVisible()
    await page.mouse.click(snapPoint.x, snapPoint.y)
    await openConstraintManager(page)
    await expect(page.getByText("Point on line", { exact: true })).toBeVisible()
  })

  test("pierces an earlier-sketch line across support planes and reopens the relation", async ({
    page,
  }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xz")

    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const sourceBounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.mouse.click(
      sourceBounds.x + sourceBounds.width * 0.62,
      sourceBounds.y + sourceBounds.height * 0.68,
    )
    await page.mouse.click(
      sourceBounds.x + sourceBounds.width * 0.62,
      sourceBounds.y + sourceBounds.height * 0.32,
    )
    await page.keyboard.press("Escape")
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")
    const targetBounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Point", exact: true }).click()
    await page.mouse.click(
      targetBounds.x + targetBounds.width * 0.42,
      targetBounds.y + targetBounds.height * 0.54,
    )
    await page.getByRole("button", { name: "Select", exact: true }).click()
    await clickSketchEntity(page, drawing.locator('[data-sketch-entity-type="point"]').first())

    const pierce = page.getByRole("button", { name: "Pierce to external line", exact: true })
    await expect(pierce).toBeEnabled({ timeout: 120_000 })
    await pierce.click()
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-sketch-reference-candidate-count", "1")
    await expect(
      page.getByText(
        "Pierce · Select an earlier-sketch line or model edge that crosses the active plane",
        {
          exact: true,
        },
      ),
    ).toBeVisible()
    const canvasBounds = await viewport.locator("canvas").boundingBox()
    if (!canvasBounds) throw new Error("The 3D Pierce-selection canvas is not visible.")
    const pierceStatus = page.getByRole("status").filter({ hasText: "Pierce through:" })
    let selected = false
    const centerX = canvasBounds.x + canvasBounds.width / 2
    const centerY = canvasBounds.y + canvasBounds.height / 2
    // confirmSketchPlane opens Sketch 2 normal to XY, where the XZ source line is seen end-on and
    // is not offered. Middle drag orbits while Pierce owns the pointer.
    await page.mouse.move(centerX, centerY)
    await page.mouse.down({ button: "middle" })
    await page.mouse.move(centerX + 100, centerY - 60, { steps: 8 })
    await page.mouse.up({ button: "middle" })
    await expect(
      page.getByText(
        "Pierce · Select an earlier-sketch line or model edge that crosses the active plane",
        { exact: true },
      ),
    ).toBeVisible()
    const centeredOffsets = (maximum: number) =>
      Array.from({ length: maximum / 4 + 1 }, (_, index) =>
        index === 0 ? 0 : Math.ceil(index / 2) * 8 * (index % 2 === 0 ? -1 : 1),
      )
    for (const offsetY of centeredOffsets(96)) {
      if (selected) break
      for (const offsetX of centeredOffsets(320)) {
        const x = centerX + offsetX
        const y = centerY + offsetY
        await page.mouse.move(x, y)
        await page.evaluate("new Promise((resolve) => requestAnimationFrame(() => resolve()))")
        if (!(await pierceStatus.isVisible())) continue
        await page.mouse.click(x, y)
        selected = true
        break
      }
    }
    expect(selected).toBe(true)

    const sketchPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    await expect(sketchPanel.getByText("Pierce · Sketch 1 · Line 1", { exact: true })).toBeVisible()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Coincident", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await expect(drawing.locator("[data-sketch-external-point-id]")).toHaveCount(1)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    await expect(sketchPanel.getByText("Pierce · Sketch 1 · Line 1", { exact: true })).toBeVisible()
    await expect(drawing.locator("[data-sketch-external-point-id]")).toHaveCount(1)
  })

  test("pierces a stable linear model edge and reopens the associative point", async ({ page }) => {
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
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-rendered-feature-count", "1", {
      timeout: 120_000,
    })

    await toolbar.getByRole("button", { name: "Create sketch", exact: true }).click()
    await confirmSketchPlane(page, "xy")
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Point", exact: true }).click()
    await page.mouse.click(bounds.x + bounds.width * 0.42, bounds.y + bounds.height * 0.54)
    await page.getByRole("button", { name: "Select", exact: true }).click()
    await clickSketchEntity(page, drawing.locator('[data-sketch-entity-type="point"]').first())

    await page.getByRole("button", { name: "Pierce to external line", exact: true }).click()
    await expect(viewport).toHaveAttribute("data-sketch-reference-candidate-count", "4")
    const keyboardPicker = page.getByRole("combobox", {
      name: "Select a Pierce source with the keyboard",
    })
    const edgeLabel = await keyboardPicker.locator("option").nth(1).textContent()
    if (!edgeLabel) throw new Error("A stable model-edge Pierce candidate is required.")
    expect(edgeLabel).toMatch(/^Box 1 · Edge \d+$/)
    await keyboardPicker.selectOption({ index: 1 })

    const sketchPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    await expect(sketchPanel.getByText(`Pierce · ${edgeLabel}`, { exact: true })).toBeVisible()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Coincident", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await expect(drawing.locator("[data-sketch-external-point-id]")).toHaveCount(1)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await expect(sketchPanel.getByText(`Pierce · ${edgeLabel}`, { exact: true })).toBeVisible()
    await expect(drawing.locator("[data-sketch-external-point-id]")).toHaveCount(1)
  })

  test("wakes an earlier sketch line while placing geometry without activating Use", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")

    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const drawingBounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.mouse.click(
      drawingBounds.x + drawingBounds.width * 0.42,
      drawingBounds.y + drawingBounds.height * 0.5,
    )
    await page.mouse.click(
      drawingBounds.x + drawingBounds.width * 0.64,
      drawingBounds.y + drawingBounds.height * 0.5,
    )
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Point", exact: true }).click()
    const contextLine = drawing.locator("[data-sketch-context-geometry-count] line").first()
    await expect(contextLine).toHaveCount(1)
    const wakeupPoint = await contextLine.evaluate((element) => {
      const line = element as unknown as {
        getAttribute(name: string): string | null
        getScreenCTM(): { a: number; b: number; c: number; d: number; e: number; f: number } | null
      }
      const matrix = line.getScreenCTM()
      if (!matrix) throw new Error("The earlier sketch line requires a screen transform.")
      const x = Number(line.getAttribute("x1")) * 0.7 + Number(line.getAttribute("x2")) * 0.3
      const y = Number(line.getAttribute("y1")) * 0.7 + Number(line.getAttribute("y2")) * 0.3
      return {
        x: matrix.a * x + matrix.c * y + matrix.e,
        y: matrix.b * x + matrix.d * y + matrix.f,
      }
    })

    await page.mouse.move(wakeupPoint.x, wakeupPoint.y)

    await expect(drawing.locator('[data-sketch-inference="point-on-line"]')).toBeVisible()
    await expect(page.locator("[data-sketch-external-inference-label]")).toContainText(
      "Sketch 1 · Line",
    )
    await expect(drawing.locator("[data-sketch-external-inference-source]")).toHaveAttribute(
      "data-sketch-external-inference-source",
      /Sketch 1 · Line/,
    )

    await page.mouse.click(wakeupPoint.x, wakeupPoint.y)

    await expect(drawing.locator("[data-sketch-external-line-count='1']")).toHaveCount(1)
    await openConstraintManager(page)
    await expect(page.getByText("Point on line", { exact: true })).toBeVisible()
  })

  test("drags an existing point onto an earlier sketch line and reopens the association", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    const createSketch = page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Create sketch", exact: true })
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    const bounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.mouse.click(bounds.x + bounds.width * 0.38, bounds.y + bounds.height * 0.44)
    await page.mouse.click(bounds.x + bounds.width * 0.64, bounds.y + bounds.height * 0.44)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.keyboard.down("Shift")
    await page.mouse.click(bounds.x + bounds.width * 0.44, bounds.y + bounds.height * 0.66)
    await page.mouse.click(bounds.x + bounds.width * 0.58, bounds.y + bounds.height * 0.7)
    await page.keyboard.up("Shift")
    await page.getByRole("button", { name: "Select", exact: true }).click()

    const contextLine = drawing.locator("[data-sketch-context-geometry-count] line").first()
    await expect(contextLine).toHaveCount(1)
    const wakeupPoint = await contextLine.evaluate((element) => {
      const line = element as unknown as {
        getAttribute(name: string): string | null
        getScreenCTM(): { a: number; b: number; c: number; d: number; e: number; f: number } | null
      }
      const matrix = line.getScreenCTM()
      if (!matrix) throw new Error("The earlier sketch line requires a screen transform.")
      const x = Number(line.getAttribute("x1")) * 0.7 + Number(line.getAttribute("x2")) * 0.3
      const y = Number(line.getAttribute("y1")) * 0.7 + Number(line.getAttribute("y2")) * 0.3
      return {
        x: matrix.a * x + matrix.c * y + matrix.e,
        y: matrix.b * x + matrix.d * y + matrix.f,
      }
    })
    const localPoint = drawing.locator('[data-sketch-entity-type="point"]').last()
    const localPointBounds = await localPoint.boundingBox()
    if (!localPointBounds) throw new Error("The local sketch point is not visible.")

    await page.mouse.move(
      localPointBounds.x + localPointBounds.width / 2,
      localPointBounds.y + localPointBounds.height / 2,
    )
    await page.mouse.down()
    await page.mouse.move(wakeupPoint.x, wakeupPoint.y, { steps: 8 })
    await expect(drawing.locator('[data-sketch-inference="point-on-line"]')).toBeVisible()
    await expect(page.locator("[data-sketch-external-inference-label]")).toContainText(
      "Sketch 1 · Line",
    )
    await page.mouse.up()

    await expect(drawing.locator("[data-sketch-external-line-count='1']")).toHaveCount(1)
    const sketchPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    await expect(sketchPanel.getByText(/Sketch 1 · Line/)).toBeVisible()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Point on line", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    await expect(sketchPanel.getByText(/Sketch 1 · Line/)).toBeVisible()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Point on line", { exact: true })).toBeVisible()
    await expect(drawing.locator("[data-sketch-external-line-count='1']")).toHaveCount(1)
  })

  test("chooses one overlapping earlier-sketch line directly in Select", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const createSketch = page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Create sketch", exact: true })

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    const drawingBounds = await unobscuredDrawingBounds(page, drawing)
    const start = {
      x: drawingBounds.x + drawingBounds.width * 0.42,
      y: drawingBounds.y + drawingBounds.height * 0.5,
    }
    const end = {
      x: drawingBounds.x + drawingBounds.width * 0.64,
      y: drawingBounds.y + drawingBounds.height * 0.5,
    }
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.mouse.click(start.x, start.y)
    await page.mouse.click(end.x, end.y)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.keyboard.down("Shift")
    await page.mouse.click(start.x, start.y)
    await page.mouse.click(end.x, end.y)
    await page.keyboard.up("Shift")
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Select", exact: true }).click()
    await expect(
      page.getByRole("button", { name: "Use external geometry", exact: true }),
    ).toHaveAttribute("aria-pressed", "false")
    const availableLines = drawing.locator(
      "[data-sketch-available-external-geometry-id]:has(line.stroke-transparent)",
    )
    await expect(availableLines).toHaveCount(2)
    const overlapPoint = await availableLines
      .last()
      .locator("line.stroke-transparent")
      .evaluate((element) => {
        const line = element as unknown as {
          getAttribute(name: string): string | null
          getScreenCTM(): {
            a: number
            b: number
            c: number
            d: number
            e: number
            f: number
          } | null
        }
        const matrix = line.getScreenCTM()
        if (!matrix) throw new Error("The overlapping line requires a screen transform.")
        const x = (Number(line.getAttribute("x1")) + Number(line.getAttribute("x2"))) / 2
        const y = (Number(line.getAttribute("y1")) + Number(line.getAttribute("y2"))) / 2
        return {
          x: matrix.a * x + matrix.c * y + matrix.e,
          y: matrix.b * x + matrix.d * y + matrix.f,
        }
      })
    await page.mouse.click(overlapPoint.x, overlapPoint.y)

    const chooser = page.getByRole("dialog", { name: "Choose overlapping geometry" })
    await expect(chooser).toBeVisible()
    await expect(chooser.getByRole("button")).toHaveCount(2)
    const initialChoice = chooser.locator("[data-sketch-external-overlap-active='true']")
    await expect(initialChoice).toHaveCount(1)
    const initialLabel = await initialChoice.textContent()
    if (!initialLabel)
      throw new Error("The initial overlap choice requires a visible source label.")
    await page.keyboard.press("Backquote")
    const cycledChoice = chooser.locator("[data-sketch-external-overlap-active='true']")
    await expect(cycledChoice).toHaveCount(1)
    await expect(cycledChoice).not.toHaveText(initialLabel)
    const cycledLabel = await cycledChoice.textContent()
    if (!cycledLabel) throw new Error("The cycled overlap choice requires a visible source label.")
    await page.keyboard.press("Enter")
    await expect(drawing).toBeFocused()
    await expect(drawing.locator("[data-sketch-external-line-count='1']")).toHaveCount(1)
    await expect(
      page
        .getByRole("complementary", { name: "Sketch task panel" })
        .getByText(cycledLabel.trim(), { exact: true }),
    ).toBeVisible()
    await expect(chooser).toHaveCount(0)
  })

  test("uses a projected line from an intermediate sketch and follows source edits", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const createSketch = page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Create sketch", exact: true })
    const externalLineSpan = async () => {
      const line = drawing.locator("[data-sketch-external-line-id] line").last()
      await expect(line).toHaveCount(1)
      return line.evaluate((element) => {
        const x1 = Number(element.getAttribute("x1"))
        const y1 = Number(element.getAttribute("y1"))
        const x2 = Number(element.getAttribute("x2"))
        const y2 = Number(element.getAttribute("y2"))
        return Math.hypot(x2 - x1, y2 - y1)
      })
    }
    const clickCandidateLine = async (line: ReturnType<typeof drawing.locator>) => {
      const point = await line.locator("line.stroke-transparent").evaluate((element) => {
        const candidate = element as unknown as {
          getAttribute(name: string): string | null
          getScreenCTM(): {
            a: number
            b: number
            c: number
            d: number
            e: number
            f: number
          } | null
        }
        const matrix = candidate.getScreenCTM()
        if (!matrix) throw new Error("The projected line requires a screen transform.")
        const x = (Number(candidate.getAttribute("x1")) + Number(candidate.getAttribute("x2"))) / 2
        const y = (Number(candidate.getAttribute("y1")) + Number(candidate.getAttribute("y2"))) / 2
        return {
          x: matrix.a * x + matrix.c * y + matrix.e,
          y: matrix.b * x + matrix.d * y + matrix.f,
        }
      })
      await page.mouse.click(point.x, point.y)
    }

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    const bounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.mouse.click(bounds.x + bounds.width * 0.42, bounds.y + bounds.height * 0.5)
    await page.mouse.click(bounds.x + bounds.width * 0.62, bounds.y + bounds.height * 0.5)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Use external geometry", exact: true }).click()
    const secondSketchLines = drawing.locator(
      "[data-sketch-available-external-geometry-id]:has(line.stroke-transparent)",
    )
    await expect(secondSketchLines).toHaveCount(1)
    await clickCandidateLine(secondSketchLines.first())
    await expect(drawing.locator("[data-sketch-external-line-count='1']")).toHaveCount(1)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Use external geometry", exact: true }).click()
    const thirdSketchLines = drawing.locator(
      "[data-sketch-available-external-geometry-id]:has(line.stroke-transparent)",
    )
    await expect(thirdSketchLines).toHaveCount(2)
    await clickCandidateLine(thirdSketchLines.last())
    const chooser = page.getByRole("dialog", { name: "Choose overlapping geometry" })
    await expect(chooser).toBeVisible()
    await chooser.getByRole("button", { name: /Sketch 2 · Line 1/ }).click()
    await expect(drawing.locator("[data-sketch-external-line-count='1']")).toHaveCount(1)
    const initialSpan = await externalLineSpan()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await page.getByRole("button", { name: "Select", exact: true }).click()
    const sourceEndpoint = drawing.locator('[data-sketch-entity-type="point"]').last()
    const endpointBounds = await sourceEndpoint.boundingBox()
    if (!endpointBounds) throw new Error("The source endpoint is not visible.")
    const sourceX = endpointBounds.x + endpointBounds.width / 2
    const sourceY = endpointBounds.y + endpointBounds.height / 2
    await page.mouse.move(sourceX, sourceY)
    await page.mouse.down()
    await page.mouse.move(sourceX + 100, sourceY, { steps: 8 })
    await page.mouse.up()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 3", exact: true }).click()
    await expect(drawing.locator("[data-sketch-external-line-count='1']")).toHaveCount(1)
    await expect.poll(externalLineSpan).not.toBeCloseTo(initialSpan, 3)
  })

  test("repairs a broken sketch line reference graphically after a source edit", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const createSketch = page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Create sketch", exact: true })
    const taskPanel = page.getByRole("complementary", { name: "Sketch task panel" })

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    const bounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.mouse.click(bounds.x + bounds.width * 0.38, bounds.y + bounds.height * 0.44)
    await page.mouse.click(bounds.x + bounds.width * 0.58, bounds.y + bounds.height * 0.44)
    await page.keyboard.press("Escape")
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.mouse.click(bounds.x + bounds.width * 0.42, bounds.y + bounds.height * 0.62)
    await page.mouse.click(bounds.x + bounds.width * 0.66, bounds.y + bounds.height * 0.62)
    await page.keyboard.press("Escape")
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.mouse.click(bounds.x + bounds.width * 0.46, bounds.y + bounds.height * 0.76)
    await page.mouse.click(bounds.x + bounds.width * 0.7, bounds.y + bounds.height * 0.76)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(3)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Use external geometry", exact: true }).click()
    const sourceLines = drawing.locator(
      "[data-sketch-available-external-geometry-id]:has(line.stroke-transparent)",
    )
    await expect(sourceLines).toHaveCount(3)
    await sourceLines.first().dispatchEvent("pointerdown")
    await expect(taskPanel.getByText("Sketch 1 · Line 1", { exact: true })).toBeVisible()
    const useExternalGeometry = page.getByRole("button", {
      name: "Use external geometry",
      exact: true,
    })
    await expect(useExternalGeometry).toHaveAttribute("aria-pressed", "true")
    const remainingSourceLines = drawing.locator(
      "[data-sketch-available-external-geometry-id]:has(line.stroke-transparent)",
    )
    await expect(remainingSourceLines).toHaveCount(2)
    await remainingSourceLines.first().dispatchEvent("pointerdown")
    await expect(taskPanel.getByText("Sketch 1 · Line 2", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await selectSketchEntities(page, drawing, "line", [0])
    await page.keyboard.press("Delete")
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(2)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    // Compact History names the diagnostic on an icon; Details shows its text and repair action.
    await expandHistoryDetails(page)
    await expect(
      page.getByText("Needs repair: 1 direct failure; no chained failures.", { exact: true }),
    ).toBeVisible()
    await page
      .getByRole("region", { name: "Feature history" })
      .getByRole("button", { name: "Open Sketch 2 to repair 1 broken reference" })
      .click()
    const brokenReference = taskPanel.getByText("Sketch 1 · Missing line", { exact: true })
    await expect(brokenReference).toBeVisible()
    const brokenReferenceRow = brokenReference.locator("..")
    await expect(brokenReferenceRow).toHaveAttribute("data-external-reference-status", "missing")
    await brokenReferenceRow.getByRole("button", { name: "Replace reference" }).click()
    // The reopened sketch starts in the orbit context; the 2D candidates belong to the normal view.
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    const replacementLines = drawing.locator(
      "[data-sketch-available-external-geometry-id]:has(line.stroke-transparent)",
    )
    await expect(replacementLines).toHaveCount(1)
    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()
    const viewport = page.getByRole("region", { name: "3D viewport" })
    await expect(viewport).toHaveAttribute("data-sketch-reference-candidate-count", "1")
    const replacementSelect = page.getByRole("combobox", {
      name: "Select a reference with the keyboard",
    })
    const replacementOption = replacementSelect.locator("option").filter({
      hasText: "Sketch 1 · Line 2",
    })
    await expect(replacementOption).toHaveCount(1)
    const replacementValue = await replacementOption.getAttribute("value")
    if (!replacementValue) throw new Error("The orbit repair candidate must have a value.")
    await replacementSelect.selectOption(replacementValue)
    await page.getByRole("button", { name: "Normal to sketch", exact: true }).click()
    await expect(taskPanel.getByText("Sketch 1 · Line 2", { exact: true })).toBeVisible()
    await expect(drawing.locator("[data-sketch-external-line-count='2']")).toHaveCount(1)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    await expect(taskPanel.getByText("Sketch 1 · Line 2", { exact: true })).toBeVisible()
    await expect(taskPanel.getByText("Sketch 1 · Missing line", { exact: true })).toHaveCount(0)
    await expect(drawing.locator("[data-sketch-external-line-count='2']")).toHaveCount(1)
  })

  test("propagates an equal constraint between authored and projected sketch lines", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const createSketch = page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Create sketch", exact: true })

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    const bounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.keyboard.down("Shift")
    await page.mouse.click(bounds.x + bounds.width * 0.38, bounds.y + bounds.height * 0.44)
    await page.mouse.click(bounds.x + bounds.width * 0.62, bounds.y + bounds.height * 0.44)
    await page.keyboard.up("Shift")
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Use external geometry", exact: true }).click()
    await page.getByRole("button", { name: "Sketch 1 · Line 1", exact: true }).press("Enter")
    await expect(drawing.locator("[data-sketch-external-line-count='1']")).toHaveCount(1)

    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.keyboard.down("Shift")
    await page.mouse.click(bounds.x + bounds.width * 0.4, bounds.y + bounds.height * 0.62)
    await page.mouse.click(bounds.x + bounds.width * 0.6, bounds.y + bounds.height * 0.68)
    await page.keyboard.up("Shift")
    await selectSketchEntities(page, drawing, "line", [0])
    const projectedLine = drawing
      .locator("[data-sketch-external-line-id] > line:not(.stroke-transparent)")
      .first()
    await clickSketchEntity(page, projectedLine, true)

    const precisionTools = page.getByRole("toolbar", { name: "Sketch precision tools" })
    await expect(precisionTools.getByRole("button", { name: "Parallel" })).toBeVisible()
    await expect(precisionTools.getByRole("button", { name: "Perpendicular" })).toBeVisible()
    await expect(precisionTools.getByRole("button", { name: "Equal" })).toBeVisible()
    await precisionTools.getByRole("button", { name: "Equal" }).click()

    await openConstraintManager(page)
    const equalConstraint = constraintManager(page)
      .getByRole("listitem")
      .filter({ hasText: "Equal" })
    await expect(equalConstraint).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await page.getByRole("button", { name: "Select", exact: true }).click()
    const sourceEndpoint = drawing.locator('[data-sketch-entity-type="point"]').last()
    const endpointBounds = await sourceEndpoint.boundingBox()
    if (!endpointBounds) throw new Error("The source endpoint is not visible.")
    const sourceX = endpointBounds.x + endpointBounds.width / 2
    const sourceY = endpointBounds.y + endpointBounds.height / 2
    await page.mouse.move(sourceX, sourceY)
    await page.mouse.down()
    await page.mouse.move(sourceX + 90, sourceY, { steps: 8 })
    await page.mouse.up()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    await openConstraintManager(page)
    await expect(equalConstraint).toBeVisible()
    const authoredLine = drawing.locator('[data-sketch-entity-type="line"]').first()
    const updatedProjectedLine = drawing
      .locator("[data-sketch-external-line-id] > line:not(.stroke-transparent)")
      .first()
    await expect
      .poll(async () => {
        const [authoredLength, projectedLength] = await Promise.all([
          authoredLine.evaluate((element) =>
            (element as unknown as { getTotalLength(): number }).getTotalLength(),
          ),
          updatedProjectedLine.evaluate((element) =>
            (element as unknown as { getTotalLength(): number }).getTotalLength(),
          ),
        ])
        return Math.abs(authoredLength - projectedLength)
      })
      .toBeLessThan(0.01)
  })

  test("keeps selection actions beside geometry and exposes the same labeled context menu", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")
    const drawing = await drawRectangle(page)
    const precision = page.getByRole("form", { name: "Exact geometry value" })
    if (await precision.isVisible()) {
      await precision.getByRole("button", { name: "Cancel dimension value" }).click()
    }

    await selectSketchEntities(page, drawing, "line", [0])
    const selectedLine = drawing.locator('[data-sketch-entity-type="line"]').first()
    const toolbar = page.getByRole("toolbar", { name: "Sketch precision tools" })
    await expect(toolbar).toBeVisible()
    const lineBounds = await selectedLine.boundingBox()
    const toolbarBounds = await toolbar.boundingBox()
    if (!lineBounds || !toolbarBounds) {
      throw new Error("The selected line and its adjacent action toolbar must be measurable.")
    }
    const toolbarCenterX = toolbarBounds.x + toolbarBounds.width / 2
    const lineCenterX = lineBounds.x + lineBounds.width / 2
    const verticalGap = Math.min(
      Math.abs(toolbarBounds.y + toolbarBounds.height - lineBounds.y),
      Math.abs(toolbarBounds.y - (lineBounds.y + lineBounds.height)),
    )
    expect(Math.abs(toolbarCenterX - lineCenterX)).toBeLessThanOrEqual(lineBounds.width / 2 + 16)
    expect(verticalGap).toBeLessThan(80)

    await clickSketchEntityAt(page, selectedLine, 0.37, false, "right")
    const contextMenu = page.getByRole("menu", { name: "Sketch actions" })
    await expect(contextMenu).toBeVisible()
    await expect(contextMenu.getByRole("menuitem", { name: "Add drawing dimension" })).toBeVisible()
    await expect(contextMenu.getByRole("menuitem", { name: "Delete geometry" })).toBeVisible()
    await page.keyboard.press("Escape")
    await expect(contextMenu).not.toBeVisible()
    await expect(selectedLine).toHaveClass(/stroke-ring/)

    const drawingBounds = await drawing.boundingBox()
    if (!drawingBounds) throw new Error("The sketch canvas must remain measurable while panning.")
    const panStart = {
      x: drawingBounds.x + drawingBounds.width * 0.8,
      y: drawingBounds.y + drawingBounds.height * 0.8,
    }
    const panEnd = { x: panStart.x - 48, y: panStart.y - 36 }
    await page.mouse.move(panStart.x, panStart.y)
    await page.mouse.down({ button: "right" })
    await page.mouse.move(panEnd.x, panEnd.y, { steps: 4 })
    await page.mouse.up({ button: "right" })
    await expect(contextMenu).not.toBeVisible()
    await expect(page.locator('[data-sketch-entity-type="line"].stroke-ring')).toHaveCount(1)
  })

  test("selects a projected point and preserves its manual relation after source edits", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const createSketch = page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Create sketch", exact: true })

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    const bounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Point", exact: true }).click()
    await page.keyboard.down("Shift")
    await page.mouse.click(bounds.x + bounds.width * 0.42, bounds.y + bounds.height * 0.44)
    await page.keyboard.up("Shift")
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Point", exact: true }).click()
    await page.keyboard.down("Shift")
    await page.mouse.click(bounds.x + bounds.width * 0.62, bounds.y + bounds.height * 0.65)
    await page.keyboard.up("Shift")
    await page.getByRole("button", { name: "Use external geometry", exact: true }).click()
    await page.getByRole("button", { name: "Sketch 1 · Point 1", exact: true }).press("Enter")
    await expect(drawing.locator("[data-sketch-external-reference-count='1']")).toHaveCount(1)

    await selectSketchEntities(page, drawing, "point", [0])
    const projectedPoint = drawing.locator("[data-sketch-external-point-id]").first()
    const projectedBounds = await projectedPoint.boundingBox()
    if (!projectedBounds) throw new Error("The projected point is not visible.")
    await page.keyboard.down("Shift")
    await page.mouse.click(
      projectedBounds.x + projectedBounds.width / 2,
      projectedBounds.y + projectedBounds.height / 2,
    )
    await page.keyboard.up("Shift")

    const precisionTools = page.getByRole("toolbar", { name: "Sketch precision tools" })
    await expect(precisionTools.getByRole("button", { name: "Coincident" })).toBeVisible()
    await expect(precisionTools.getByRole("button", { name: "Horizontal" })).toBeVisible()
    await precisionTools.getByRole("button", { name: "Horizontal" }).click()
    await openConstraintManager(page)
    const horizontalConstraint = constraintManager(page)
      .getByRole("listitem")
      .filter({ hasText: "Horizontal" })
    await expect(horizontalConstraint).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await page.getByRole("button", { name: "Select", exact: true }).click()
    const sourcePoint = drawing.locator('[data-sketch-entity-type="point"]').first()
    const sourceBounds = await sourcePoint.boundingBox()
    if (!sourceBounds) throw new Error("The source point is not visible.")
    const sourceX = sourceBounds.x + sourceBounds.width / 2
    const sourceY = sourceBounds.y + sourceBounds.height / 2
    await page.mouse.move(sourceX, sourceY)
    await page.mouse.down()
    await page.mouse.move(sourceX, sourceY - 70, { steps: 8 })
    await page.mouse.up()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    await openConstraintManager(page)
    await expect(horizontalConstraint).toBeVisible()
    await expect
      .poll(async () => {
        const authoredY = Number(
          await drawing.locator('[data-sketch-entity-type="point"]').first().getAttribute("cy"),
        )
        const projectedY = Number(
          await drawing
            .locator("[data-sketch-external-point-id] > line")
            .first()
            .getAttribute("y1"),
        )
        return Math.abs(authoredY - projectedY)
      })
      .toBeLessThan(0.01)
  })

  test("propagates concentric circles through a projected sketch curve", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const createSketch = page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Create sketch", exact: true })

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    const bounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Center-point circle", exact: true }).click()
    await page.mouse.click(bounds.x + bounds.width * 0.42, bounds.y + bounds.height * 0.44)
    await page.mouse.click(bounds.x + bounds.width * 0.52, bounds.y + bounds.height * 0.44)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await createSketch.click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Center-point circle", exact: true }).click()
    await page.mouse.click(bounds.x + bounds.width * 0.62, bounds.y + bounds.height * 0.64)
    await page.mouse.click(bounds.x + bounds.width * 0.7, bounds.y + bounds.height * 0.64)
    await page.getByRole("button", { name: "Use external geometry", exact: true }).click()
    await page.getByRole("button", { name: "Sketch 1 · Circle 1", exact: true }).press("Enter")
    await expect(drawing.locator("[data-sketch-external-curve-count='1']")).toHaveCount(1)

    await page.getByRole("button", { name: "Select", exact: true }).click()
    const authoredCircle = drawing.locator('[data-sketch-entity-type="circle"]').last()
    await clickSketchEntity(page, authoredCircle)
    await expect(authoredCircle).toHaveClass(/stroke-ring/)
    const projectedCircle = drawing
      .locator('[aria-label="External sketch curves"] [data-sketch-entity-type="circle"]')
      .first()
    await clickSketchEntityAt(page, projectedCircle, 0.5, true)
    await expect(projectedCircle).toHaveClass(/stroke-ring/)
    const precisionTools = page.getByRole("toolbar", { name: "Sketch precision tools" })
    await expect(precisionTools.getByRole("button", { name: "Concentric" })).toBeVisible()
    await precisionTools.getByRole("button", { name: "Concentric" }).click()

    await openConstraintManager(page)
    const concentricConstraint = constraintManager(page)
      .getByRole("listitem")
      .filter({ hasText: "Concentric" })
    await expect(concentricConstraint).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await page.getByRole("button", { name: "Select", exact: true }).click()
    const sourceCenter = drawing.locator('[data-sketch-entity-type="point"]').first()
    const centerBounds = await sourceCenter.boundingBox()
    if (!centerBounds) throw new Error("The source circle center is not visible.")
    const centerX = centerBounds.x + centerBounds.width / 2
    const centerY = centerBounds.y + centerBounds.height / 2
    await page.mouse.move(centerX, centerY)
    await page.mouse.down()
    await page.mouse.move(centerX + 60, centerY - 55, { steps: 8 })
    await page.mouse.up()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    await openConstraintManager(page)
    await expect(concentricConstraint).toBeVisible()
    await expect
      .poll(async () => {
        const localCenter = drawing.locator('[data-sketch-entity-type="point"]').first()
        const externalCenter = drawing.locator("[data-sketch-external-point-id]").first()
        const [localX, localY, projectedCenter] = await Promise.all([
          localCenter.getAttribute("cx"),
          localCenter.getAttribute("cy"),
          externalCenter.evaluate((element) => {
            const line = element.querySelector("line")
            if (!line) throw new Error("The projected circle center marker is missing.")
            return {
              x: (Number(line.getAttribute("x1")) + Number(line.getAttribute("x2"))) / 2,
              y: Number(line.getAttribute("y1")),
            }
          }),
        ])
        return Math.hypot(Number(localX) - projectedCenter.x, Number(localY) - projectedCenter.y)
      })
      .toBeLessThan(0.01)
  })

  test("uses an earlier analytical circle directly from the sketch viewport", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")

    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Center-point circle", exact: true }).click()
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5)
    await page.mouse.click(bounds.x + bounds.width * 0.62, bounds.y + bounds.height * 0.5)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("button", { name: "Create sketch", exact: true }).click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Use external geometry", exact: true }).click()
    const curveCandidate = drawing.locator(
      "[data-sketch-available-external-geometry-count] > g:has(polyline)",
    )
    await expect(curveCandidate).toHaveCount(1)
    const preselection = curveCandidate.locator("polyline").nth(1)
    await expect(preselection).toHaveCSS("opacity", "0")
    await curveCandidate.focus()
    await expect(preselection).toHaveCSS("opacity", "1")

    await curveCandidate.dispatchEvent("pointerdown")

    await expect(drawing.locator("[data-sketch-external-curve-count='1']")).toHaveCount(1)
    await expect(
      page.getByRole("complementary", { name: "Sketch task panel" }).getByText(/Circle 1/),
    ).toBeVisible()
  })

  test("wakes an earlier circle while placing a point without activating Use", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")

    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    await page.getByRole("button", { name: "Center-point circle", exact: true }).click()
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5)
    await page.mouse.click(bounds.x + bounds.width * 0.62, bounds.y + bounds.height * 0.5)
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page, "xy")
    await page.getByRole("button", { name: "Point", exact: true }).click()
    const contextCircle = drawing.locator('[data-sketch-context-curve-type="circle"]')
    await expect(contextCircle).toHaveCount(1)
    await expect(contextCircle).toHaveAttribute("stroke-dasharray", "5 4")
    const wakeupPoint = await contextCircle.evaluate((element) => {
      const curve = element as unknown as {
        getAttribute(name: string): string | null
        getScreenCTM(): { a: number; b: number; c: number; d: number; e: number; f: number } | null
      }
      const matrix = curve.getScreenCTM()
      const firstPoint = curve
        .getAttribute("points")
        ?.trim()
        .split(/\s+/)[0]
        ?.split(",")
        .map(Number)
      if (!matrix || !firstPoint || firstPoint.length !== 2) {
        throw new Error("The earlier sketch circle requires a screen-space point.")
      }
      const [x = 0, y = 0] = firstPoint
      return {
        x: matrix.a * x + matrix.c * y + matrix.e,
        y: matrix.b * x + matrix.d * y + matrix.f,
      }
    })

    await page.mouse.move(wakeupPoint.x, wakeupPoint.y)

    await expect(drawing.locator('[data-sketch-inference="quadrant"]')).toBeVisible()
    await expect(page.locator("[data-sketch-external-inference-label]")).toContainText(
      "Sketch 1 · Circle 1",
    )
    await expect(contextCircle).toHaveAttribute(
      "data-sketch-external-inference-source",
      "Sketch 1 · Circle 1",
    )
    await expect(drawing.locator("[data-sketch-external-curve-count]")).toHaveCount(0)

    await page.mouse.click(wakeupPoint.x, wakeupPoint.y)

    await expect(drawing.locator("[data-sketch-external-curve-count='1']")).toHaveCount(1)
    await expect(drawing.locator('[data-sketch-context-curve-type="circle"]')).toHaveCount(0)
    const sketchPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    await expect(sketchPanel.getByText("Sketch 1 · Circle 1", { exact: true })).toBeVisible()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Point on curve", { exact: true })).toBeVisible()
    await expect(constraintManager(page).getByText("Horizontal", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()

    await page.getByRole("treeitem", { name: "Sketch 2", exact: true }).click()
    await expect(sketchPanel.getByText("Sketch 1 · Circle 1", { exact: true })).toBeVisible()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Point on curve", { exact: true })).toBeVisible()
    await expect(constraintManager(page).getByText("Horizontal", { exact: true })).toBeVisible()
    await expect(drawing.locator("[data-sketch-external-curve-count='1']")).toHaveCount(1)
  })

  test("keeps the constraint manager behind an explicit sketch diagnostic action", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)

    const sketchPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    const toolbar = page.getByRole("toolbar", { name: "Model commands" })
    const trigger = toolbar.getByRole("button", {
      name: "Open constraint manager",
      exact: true,
    })
    await expect(page.getByRole("dialog", { name: "Constraint manager (0)" })).toHaveCount(0)
    await expect(sketchPanel.getByText("Constraint manager (0)", { exact: true })).toHaveCount(0)

    await trigger.click()
    const manager = page.getByRole("dialog", { name: "Constraint manager (0)" })
    await expect(manager).toBeVisible()
    await expect(manager.getByText("Applied constraints", { exact: true })).toBeVisible()
    await expect(manager.getByRole("button", { name: "Add constraint" })).toHaveCount(0)
    await expect(manager.getByRole("combobox", { name: "Dimension type" })).toHaveCount(0)
    await manager.getByRole("button", { name: "Close constraint manager" }).click()
    await expect(manager).toHaveCount(0)
  })

  test("keeps sketch lifecycle actions in the footer and modeling commands in the toolbar", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1024, height: 768 })
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page)

    const taskPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    const toolbar = page.getByRole("toolbar", { name: "Model commands" })
    const diagnostics = toolbar.getByRole("button", {
      name: "Open constraint manager",
      exact: true,
    })
    const footer = taskPanel.locator('[data-slot="task-panel-footer"]')
    const cancel = footer.getByRole("button", { name: "Cancel", exact: true })
    const finish = footer.getByRole("button", { name: "Finish sketch", exact: true })
    const extrude = toolbar.getByRole("button", { name: "Extrude", exact: true })
    const revolve = toolbar.getByRole("button", { name: "Revolve", exact: true })
    const [
      panelBounds,
      diagnosticsBounds,
      cancelBounds,
      finishBounds,
      extrudeBounds,
      revolveBounds,
    ] = await Promise.all([
      taskPanel.boundingBox(),
      diagnostics.boundingBox(),
      cancel.boundingBox(),
      finish.boundingBox(),
      extrude.boundingBox(),
      revolve.boundingBox(),
    ])
    if (
      !panelBounds ||
      !diagnosticsBounds ||
      !cancelBounds ||
      !finishBounds ||
      !extrudeBounds ||
      !revolveBounds
    ) {
      throw new Error("Sketch lifecycle and profile-feature actions are not visible.")
    }

    expect(Math.abs(cancelBounds.y - finishBounds.y)).toBeLessThanOrEqual(2)
    expect(diagnosticsBounds.width).toBeLessThanOrEqual(36)
    expect(cancelBounds.width).toBeGreaterThanOrEqual(80)
    expect(finishBounds.width).toBeGreaterThanOrEqual(80)
    expect(cancelBounds.height).toBe(32)
    expect(finishBounds.height).toBe(32)
    expect(cancelBounds.x).toBeGreaterThanOrEqual(panelBounds.x)
    expect(finishBounds.x + finishBounds.width).toBeLessThanOrEqual(
      panelBounds.x + panelBounds.width,
    )
    expect(
      panelBounds.y + panelBounds.height - finishBounds.y - finishBounds.height,
    ).toBeLessThanOrEqual(16)
    await expect(cancel).toHaveText("Cancel")
    await expect(finish).toHaveText("Finish sketch")
    expect(extrudeBounds.width).toBeLessThanOrEqual(36)
    expect(revolveBounds.width).toBeLessThanOrEqual(36)
    expect(Math.abs(diagnosticsBounds.y - extrudeBounds.y)).toBeLessThanOrEqual(2)
    expect(Math.abs(extrudeBounds.y - revolveBounds.y)).toBeLessThanOrEqual(2)
    await expect(
      taskPanel.getByRole("button", { name: "Open constraint manager", exact: true }),
    ).toHaveCount(0)
    await expect(toolbar.getByRole("button", { name: "Model", exact: true })).toHaveCount(0)
    await expect(toolbar.getByRole("button", { name: "Sketch", exact: true })).toHaveCount(0)
    await expect(toolbar.getByRole("button", { name: "Create sketch", exact: true })).toHaveCount(0)
    await expect(
      toolbar.getByRole("button", { name: "Create datum plane", exact: true }),
    ).toHaveCount(0)
    await expect(toolbar.getByRole("button", { name: "Dimension", exact: true })).toBeVisible()
    await expect(toolbar.getByRole("button", { name: "Trim", exact: true })).toBeVisible()
    expect(await toolbar.evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(
      true,
    )
    const sketchModificationTools = toolbar.getByRole("button", {
      name: "Sketch modification tools",
      exact: true,
    })
    await expect(sketchModificationTools).toBeVisible()
    await sketchModificationTools.click()
    await expect(page.getByRole("option", { name: /^Extend/ })).toBeVisible()
    await expect(page.getByRole("option", { name: /^Trim/ })).toHaveCount(0)
    await page.keyboard.press("Escape")
    await expect(toolbar.getByRole("button", { name: "Profile features" })).toHaveCount(0)
    await expect(taskPanel.getByRole("button", { name: "Extrude selected profile" })).toHaveCount(0)
    await expect(taskPanel.getByRole("button", { name: "Revolve selected profile" })).toHaveCount(0)
    await expect(taskPanel.getByRole("button", { name: /^Profile \d+$/ })).toHaveCount(0)
  })

  test("opens registered sketch shortcuts beside the pointer at 200 percent zoom", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 512, height: 360 })
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible({
      timeout: 30_000,
    })
    await invokeModelCommand(page, "Create", "Create sketch")
    await selectOriginPlaneInViewport(page, "xy")

    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const drawingBounds = await drawing.boundingBox()
    if (!drawingBounds) throw new Error("The sketch viewport is not visible at 200 percent zoom.")
    await page.mouse.move(
      drawingBounds.x + drawingBounds.width - 4,
      drawingBounds.y + drawingBounds.height - 4,
    )
    await page.keyboard.press("s")

    const shortcuts = page.getByRole("toolbar", { name: "Sketch shortcuts" })
    await expect(shortcuts).toBeVisible()
    await expect(shortcuts.getByRole("button", { name: "Select" })).toBeFocused()
    await page.keyboard.press("ArrowRight")
    await expect(shortcuts.getByRole("button", { name: "Use external geometry" })).toBeFocused()
    await expect(shortcuts.getByRole("button", { name: "Finish sketch" })).toHaveCount(0)
    await expect(shortcuts.getByRole("button", { name: "Cancel" })).toHaveCount(0)
    await expect(shortcuts.getByRole("button", { name: "Extrude" })).toBeDisabled()
    await expect(shortcuts.getByRole("button", { name: "Revolve" })).toBeDisabled()
    const shortcutBounds = await shortcuts.boundingBox()
    if (!shortcutBounds) throw new Error("The sketch shortcut toolbar is not measurable.")
    expect(shortcutBounds.x).toBeGreaterThanOrEqual(0)
    expect(shortcutBounds.y).toBeGreaterThanOrEqual(0)
    expect(shortcutBounds.x + shortcutBounds.width).toBeLessThanOrEqual(512)
    expect(shortcutBounds.y + shortcutBounds.height).toBeLessThanOrEqual(360)

    await page.keyboard.press("Escape")
    await expect(shortcuts).toHaveCount(0)
    await expect(drawing).toBeVisible()

    await page.keyboard.press("s")
    await page
      .getByRole("toolbar", { name: "Sketch shortcuts" })
      .getByRole("button", { name: "Use external geometry" })
      .click()
    await expect(
      page
        .getByRole("toolbar", { name: "Model commands" })
        .getByRole("button", { name: "Use external geometry" }),
    ).toHaveAttribute("aria-pressed", "true")

    await page.getByRole("button", { name: "Orbit 3D view", exact: true }).click()
    const sketchSurface = page.locator("[data-sketch-shortcut-surface]")
    const sketchSurfaceBounds = await unobscuredDrawingBounds(page, sketchSurface)
    await page.mouse.move(
      sketchSurfaceBounds.x + sketchSurfaceBounds.width / 4,
      sketchSurfaceBounds.y + sketchSurfaceBounds.height / 2,
    )
    await page.keyboard.press("s")

    const orbitShortcutBounds = await page
      .getByRole("toolbar", { name: "Sketch shortcuts" })
      .boundingBox()
    if (!orbitShortcutBounds) throw new Error("The orbit shortcut toolbar is not measurable.")
    expect(orbitShortcutBounds.x).toBeLessThan(
      sketchSurfaceBounds.x + sketchSurfaceBounds.width / 2,
    )
  })

  test("keeps the expanded sketch panel inside a compact viewport", async ({ page }) => {
    await page.setViewportSize({ width: 720, height: 500 })
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await selectOriginPlaneInViewport(page, "xy")
    await page.getByRole("button", { name: "Open task panel" }).click()

    const panel = page.locator(".responsive-task-panel")
    const taskPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    const [panelBounds, taskPanelBounds] = await Promise.all([
      panel.boundingBox(),
      taskPanel.boundingBox(),
    ])
    if (!panelBounds || !taskPanelBounds) {
      throw new Error("The expanded compact sketch panel is not measurable.")
    }

    expect(taskPanelBounds.y + taskPanelBounds.height).toBeLessThanOrEqual(
      panelBounds.y + panelBounds.height,
    )
    expect(
      await taskPanel
        .locator("[data-slot='task-panel-content']")
        .evaluate(
          (element) => element.ownerDocument.defaultView?.getComputedStyle(element).overflowY,
        ),
    ).toBe("auto")
  })

  test("adds and edits a driving dimension from a selected line", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = await drawRectangle(page)

    await page.getByRole("button", { name: "Dimension", exact: true }).click()
    const selectedLine = drawing.locator('[data-sketch-entity-type="line"]').first()
    await selectedLine.dispatchEvent("pointerdown")
    await expect(
      page.getByText("Dimension · Move the pointer to place the annotation, then click."),
    ).toBeVisible()
    const lineBounds = await selectedLine.boundingBox()
    if (!lineBounds) throw new Error("The selected line is not visible.")
    await page.mouse.click(lineBounds.x + lineBounds.width / 2, lineBounds.y - 44)
    const inlineExpression = page.getByRole("combobox", {
      name: "Driving dimension expression",
    })
    await expect(inlineExpression).toBeFocused()
    await inlineExpression.fill("30 mm")
    await page.getByRole("button", { name: "Apply dimension" }).click()
    await openConstraintManager(page)
    const distanceConstraint = page.getByRole("listitem").filter({ hasText: "Distance · 30 mm" })
    await expect(distanceConstraint).toBeVisible()

    const dimensionAnnotation = page
      .getByRole("region", { name: "2D sketch workspace" })
      .getByRole("button", { name: "Edit dimension 30 mm" })
    const annotationBeforeDrag = await dimensionAnnotation.boundingBox()
    if (!annotationBeforeDrag) throw new Error("The dimension annotation is not visible.")
    await page.mouse.move(
      annotationBeforeDrag.x + annotationBeforeDrag.width / 2,
      annotationBeforeDrag.y + annotationBeforeDrag.height / 2,
    )
    await page.mouse.down()
    await page.mouse.move(
      annotationBeforeDrag.x + annotationBeforeDrag.width / 2 + 64,
      annotationBeforeDrag.y + annotationBeforeDrag.height / 2 + 32,
      { steps: 4 },
    )
    await page.mouse.up()
    const annotationAfterDrag = await dimensionAnnotation.boundingBox()
    if (!annotationAfterDrag) throw new Error("The moved dimension annotation is not visible.")
    expect(annotationAfterDrag.x).toBeGreaterThan(annotationBeforeDrag.x + 15)
    await dimensionAnnotation.dblclick()
    await inlineExpression.fill("35 mm")
    await page.getByRole("button", { name: "Apply dimension" }).click()
    await expect(dimensionAnnotation).toHaveCount(0)
    await expect(
      page.getByRole("region", { name: "2D sketch workspace" }).getByRole("button", {
        name: "Edit dimension 35 mm",
      }),
    ).toBeVisible()

    // Applying an edited value closes the Constraint manager fallback; reopen it to inspect.
    await openConstraintManager(page)
    const updatedConstraint = page.getByRole("listitem").filter({ hasText: "Distance · 35 mm" })
    await expect(updatedConstraint).toBeVisible()
    await expect(page.getByRole("form", { name: "Dimension value" })).toHaveCount(0)
    await expect(
      updatedConstraint.getByRole("combobox", { name: "Driving expression" }),
    ).toHaveCount(0)

    await updatedConstraint.getByRole("button", { name: "Edit dimension" }).click()
    await expect(
      updatedConstraint.getByRole("combobox", { name: "Driving expression" }),
    ).toHaveValue("35 mm")
  })

  test("sets and persists exact rectangle dimensions during creation", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    await drawRectangle(page)

    await page.getByRole("button", { name: /^Set exact Horizontal:/ }).click()
    const precision = page.getByRole("form", { name: "Exact geometry value" })
    const expression = precision.getByRole("combobox", { name: "Exact geometry expression" })
    await expect(precision.getByText("Horizontal", { exact: true })).toBeVisible()
    await expression.fill("80 mm")
    await precision.getByRole("button", { name: "Apply dimension" }).click()

    await expect(precision.getByText("Vertical", { exact: true })).toBeVisible()
    await expression.fill("30 mm")
    await precision.getByRole("button", { name: "Apply dimension" }).click()
    await expect(precision).toHaveCount(0)

    const taskPanel = page.getByRole("complementary", { name: "Sketch task panel" })
    await openConstraintManager(page)
    await expect(
      constraintManager(page).getByText("Horizontal distance · 80 mm", { exact: true }),
    ).toBeVisible()
    await expect(
      constraintManager(page).getByText("Vertical distance · 30 mm", { exact: true }),
    ).toBeVisible()

    await taskPanel.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await expect(page.getByRole("treeitem", { name: "Sketch 1", exact: true })).toBeVisible()
    await page.reload()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await openConstraintManager(page)
    await expect(
      constraintManager(page).getByText("Horizontal distance · 80 mm", { exact: true }),
    ).toBeVisible()
    await expect(
      constraintManager(page).getByText("Vertical distance · 30 mm", { exact: true }),
    ).toBeVisible()
  })

  test("keeps optional creation precision inside the viewport at both vertical edges", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)

    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    // The vertical edges of the drawing region the floating windows leave free.
    const bounds = await unobscuredDrawingBounds(page, drawing)
    const viewport = page.viewportSize()
    if (!viewport) throw new Error("The sketch viewport is not measurable.")

    await page.getByRole("button", { name: "Line", exact: true }).click()
    // Floating toolbars may overlap the band next to an edge; use the first free canvas row.
    const top = await freeDrawingRow(drawing, bounds.x + bounds.width * 0.45, bounds.y + 8, 1)
    const firstPoint = { x: bounds.x + bounds.width * 0.45, y: top }
    const secondPoint = { x: bounds.x + bounds.width * 0.6, y: top }
    await page.mouse.click(firstPoint.x, firstPoint.y)
    await page.mouse.click(secondPoint.x, secondPoint.y)

    const trigger = page.getByRole("button", { name: /^Set exact Distance:/ })
    await expect(trigger).toBeVisible()
    await expect(page.getByRole("form", { name: "Exact geometry value" })).toHaveCount(0)
    const topBounds = await trigger.boundingBox()
    if (!topBounds) throw new Error("The optional precision control is not visible.")
    expect(topBounds.y).toBeGreaterThanOrEqual(0)
    expect(topBounds.y + topBounds.height).toBeLessThanOrEqual(viewport.height)

    const bottomX = bounds.x + bounds.width * 0.75
    const bottom = await freeDrawingRow(drawing, bottomX, bounds.y + bounds.height - 8, -1)
    await page.mouse.click(bottomX, bottom)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(2)
    const bottomBounds = await trigger.boundingBox()
    if (!bottomBounds) throw new Error("The optional precision control is not visible.")
    expect(bottomBounds.y).toBeGreaterThanOrEqual(0)
    expect(bottomBounds.y + bottomBounds.height).toBeLessThanOrEqual(viewport.height)
  })

  test("persists a reference dimension without driving sketch geometry", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = await drawRectangle(page)

    await page.getByRole("button", { name: "Dimension", exact: true }).click()
    const selectedLine = drawing.locator('[data-sketch-entity-type="line"]').first()
    await selectedLine.dispatchEvent("pointerdown")
    const lineBounds = await selectedLine.boundingBox()
    if (!lineBounds) throw new Error("The selected line is not visible.")
    await page.mouse.click(lineBounds.x + lineBounds.width / 2, lineBounds.y - 44)

    const editor = page.getByRole("form", { name: "Dimension value" })
    await editor.getByRole("button", { name: "Reference", exact: true }).click()
    await expect(
      editor.getByRole("combobox", { name: "Driving dimension expression" }),
    ).toHaveCount(0)
    await editor.getByRole("button", { name: "Apply dimension" }).click()

    await openConstraintManager(page)
    await expect(
      constraintManager(page)
        .getByRole("listitem")
        .filter({ hasText: /Distance · Reference · \(.+ mm\)/ }),
    ).toBeVisible()
    const annotation = page
      .getByRole("region", { name: "2D sketch workspace" })
      .getByRole("button", { name: /Select constraint \(.+ mm\)/ })
    await expect(annotation).toHaveAttribute("data-sketch-dimension-mode", "reference")
    expect(
      await annotation.evaluate((element) => {
        const style = element.ownerDocument.defaultView?.getComputedStyle(element)
        if (!style) throw new Error("The browser must expose computed annotation styles.")
        return { borderStyle: style.borderStyle, borderWidth: style.borderWidth }
      }),
    ).toEqual({ borderStyle: "dashed", borderWidth: "1px" })
    await annotation.dblclick()
    await expect(page.getByRole("form", { name: "Dimension value" })).toHaveCount(0)

    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await page.reload()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await openConstraintManager(page)
    await expect(
      constraintManager(page)
        .getByRole("listitem")
        .filter({ hasText: /Distance · Reference · \(.+ mm\)/ }),
    ).toBeVisible()
    await expect(
      page
        .getByRole("region", { name: "2D sketch workspace" })
        .getByRole("button", { name: /Select constraint \(.+ mm\)/ }),
    ).toHaveAttribute("data-sketch-dimension-mode", "reference")
  })

  test("closes the stale task-panel editor after a canvas dimension edit", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = await drawRectangle(page)

    await page.getByRole("button", { name: "Dimension", exact: true }).click()
    const selectedLine = drawing.locator('[data-sketch-entity-type="line"]').first()
    await selectedLine.dispatchEvent("pointerdown")
    const lineBounds = await selectedLine.boundingBox()
    if (!lineBounds) throw new Error("The selected line is not visible.")
    await page.mouse.click(lineBounds.x + lineBounds.width / 2, lineBounds.y - 44)
    const canvasExpression = page.getByRole("combobox", {
      name: "Driving dimension expression",
    })
    await canvasExpression.fill("30 mm")
    await page.getByRole("button", { name: "Apply dimension" }).click()
    // The fallback dimension editor lives in the Constraint manager. Open it there, then edit
    // the same dimension on the canvas; the manager's stale editor must close.
    const manager = await openConstraintManager(page)
    await manager
      .getByRole("listitem")
      .filter({ hasText: "Distance · 30 mm" })
      .getByRole("button", { name: "Edit dimension" })
      .click()
    const panelExpression = manager.getByRole("combobox", { name: "Driving expression" })
    await expect(panelExpression).toHaveValue("30 mm")

    const dimensionAnnotation = page
      .getByRole("region", { name: "2D sketch workspace" })
      .getByRole("button", { name: "Edit dimension 30 mm" })
    await dimensionAnnotation.dblclick()
    await canvasExpression.fill("35 mm")
    await page.getByRole("button", { name: "Apply dimension" }).click()

    await expect(page.getByRole("form", { name: "Dimension value" })).toHaveCount(0)
    await expect(panelExpression).toHaveCount(0)
    // Reopening the manager reads the committed draft value instead of the stale editor's.
    const updatedConstraint = (await openConstraintManager(page))
      .getByRole("listitem")
      .filter({ hasText: "Distance · 35 mm" })
    await expect(updatedConstraint).toBeVisible()
    await updatedConstraint.getByRole("button", { name: "Edit dimension" }).click()
    await expect(
      updatedConstraint.getByRole("combobox", { name: "Driving expression" }),
    ).toHaveValue("35 mm")
  })

  test("keeps a dragged endpoint responsive while sketch solves are coalesced", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = await drawRectangle(page)
    const bounds = await unobscuredDrawingBounds(page, drawing)
    const initialDrawingBounds = await drawing.boundingBox()
    if (!initialDrawingBounds) throw new Error("The sketch canvas is not visible.")
    // Floating view controls (for example Show all point dimensions) sit inside the free canvas;
    // skip grid cells whose corners would land on them instead of on the drawing. Seven columns
    // keep all 24 rectangles in the upper rows, clear of the orientation inset's orbit handle.
    let drawn = 0
    for (let cell = 0; cell < 28 && drawn < 24; cell += 1) {
      const column = cell % 7
      const row = Math.floor(cell / 7)
      const left = 0.1 + column * 0.13
      const top = 0.12 + row * 0.17
      const corners = [
        [left, top],
        [left + 0.08, top],
        [left + 0.08, top + 0.1],
        [left, top + 0.1],
      ].map(([x = 0, y = 0]) => ({
        x: bounds.x + bounds.width * x,
        y: bounds.y + bounds.height * y,
      }))
      const reachable = await drawing.evaluate(
        (element, points) =>
          points.every(({ x, y }) => {
            const hit = element.ownerDocument.elementFromPoint(x, y)
            return hit !== null && element.contains(hit)
          }),
        corners,
      )
      if (!reachable) continue
      await selectSketchTool(page, "Rectangle tools", "Rectangle G")
      const [first, , second] = corners
      if (!first || !second) throw new Error("A rectangle cell needs two opposite corners.")
      await page.mouse.click(first.x, first.y)
      await page.mouse.click(second.x, second.y)
      drawn += 1
      await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(4 + drawn * 4)
      await page.keyboard.press("Escape")
    }
    expect(drawn).toBe(24)
    await page.getByRole("button", { name: "Select", exact: true }).click()
    const points = drawing.locator('[data-sketch-entity-type="point"]')
    const endpoint = points.last()
    const dependentPoint = points.nth((await points.count()) - 2)
    const endpointBounds = await endpoint.boundingBox()
    if (!endpointBounds) throw new Error("The sketch endpoint is not visible.")
    const initialX = await endpoint.getAttribute("cx")
    const initialY = await endpoint.getAttribute("cy")
    const dependentInitialX = await dependentPoint.getAttribute("cx")
    const dependentInitialY = await dependentPoint.getAttribute("cy")
    const startX = endpointBounds.x + endpointBounds.width / 2
    const startY = endpointBounds.y + endpointBounds.height / 2
    const retainedBounds = await drawing.boundingBox()
    if (!retainedBounds) throw new Error("The heavy sketch canvas is not visible.")
    // The drawing spans the full viewport beneath floating panels; heavy content keeps its size.
    expect(retainedBounds.height).toBeCloseTo(initialDrawingBounds.height, 0)
    expect(startY).toBeGreaterThanOrEqual(retainedBounds.y)
    expect(startY).toBeLessThanOrEqual(retainedBounds.y + retainedBounds.height)

    await page.mouse.move(startX, startY)
    await page.mouse.down()
    await expect(drawing).toHaveAttribute("data-sketch-dragging-point-id", /.+/)
    await page.mouse.move(startX + 90, startY - 60, { steps: 12 })
    await expect
      .poll(async () => [await endpoint.getAttribute("cx"), await endpoint.getAttribute("cy")], {
        timeout: 1_000,
      })
      .not.toEqual([initialX, initialY])
    await expect
      .poll(
        async () => [
          await dependentPoint.getAttribute("cx"),
          await dependentPoint.getAttribute("cy"),
        ],
        { timeout: 1_000 },
      )
      .not.toEqual([dependentInitialX, dependentInitialY])
    await page.mouse.up()

    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
  })

  test("authors every alpha analytical primitive on the canvas", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await selectOriginPlaneInViewport(page, "yz")
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    const clickAt = (horizontal: number, vertical: number) =>
      page.mouse.click(bounds.x + bounds.width * horizontal, bounds.y + bounds.height * vertical)

    await page.getByRole("button", { name: "Point", exact: true }).click()
    await clickAt(0.2, 0.25)
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await clickAt(0.25, 0.7)
    await clickAt(0.45, 0.6)
    const construction = page.getByRole("button", { name: "Construction geometry" })
    await construction.click()
    await expect(construction).toHaveAttribute("aria-pressed", "true")
    await page.getByRole("button", { name: "Center-point circle", exact: true }).click()
    await clickAt(0.65, 0.3)
    await clickAt(0.75, 0.3)
    await construction.click()
    await expect(construction).toHaveAttribute("aria-pressed", "false")
    await selectSketchTool(page, "Arc tools", "Center-point arc")
    await clickAt(0.7, 0.7)
    await clickAt(0.8, 0.7)
    await clickAt(0.7, 0.6)

    await expect(drawing.locator('[data-sketch-entity-type="point"]')).toHaveCount(7)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(1)
    await expect(drawing.locator('[data-sketch-entity-type="circle"]')).toHaveCount(1)
    await expect(drawing.locator('[data-sketch-entity-type="arc"]')).toHaveCount(1)
    const centerMarkers = drawing.locator('g[data-sketch-point-role="center"]')
    await expect(centerMarkers).toHaveCount(2)
    await expect(centerMarkers.locator("line")).toHaveCount(4)
    await expect(
      drawing.locator('[data-sketch-entity-type="circle"][stroke-dasharray]'),
    ).toHaveCount(1)
  })

  test("authors a symmetric center rectangle with preview and local history", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Rectangle tools", "Center rectangle R")
    const origin = await sketchScreenPoint(drawing, 0, 0)
    await page.mouse.move(origin.x + 2, origin.y - 2)
    await expect(drawing.locator('[data-sketch-inference="coincident"]')).toBeVisible()
    await page.mouse.click(origin.x + 2, origin.y - 2)
    await page.mouse.move(bounds.x + bounds.width * 0.7, bounds.y + bounds.height * 0.35)
    await expect(drawing.locator('[data-sketch-preview-tool="center-rectangle"]')).toBeVisible()
    await page.mouse.click(bounds.x + bounds.width * 0.7, bounds.y + bounds.height * 0.35)

    const fixedCenter = drawing.locator('[data-sketch-entity-type="point"][cx="0"][cy="0"]')
    await expect(fixedCenter).toHaveCount(1)
    await expect(
      page.getByRole("button", { name: "Select constraint Fixed", exact: true }),
    ).toBeVisible()
    await expect(drawing.locator('[data-sketch-entity-type="point"]')).toHaveCount(5)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(8)
    await expect(drawing.locator('[data-sketch-entity-type="line"][stroke-dasharray]')).toHaveCount(
      4,
    )
    await expect(page.getByRole("button", { name: /^Set exact Horizontal:/ })).toBeVisible()
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()

    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(0)
    await page.getByRole("button", { name: "Redo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(8)
  })

  test("authors a three-point arc with exact preview and local history", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Arc tools", "Three-point arc A")
    await page.mouse.click(bounds.x + bounds.width * 0.3, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.7, bounds.y + bounds.height * 0.55)
    await page.mouse.move(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.3)
    await expect(
      drawing.locator('[data-sketch-preview-tool="three-point-arc-point"]'),
    ).toBeVisible()
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.3)

    await expect(drawing.locator('[data-sketch-entity-type="point"]')).toHaveCount(3)
    await expect(drawing.locator('[data-sketch-entity-type="arc"]')).toHaveCount(1)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()

    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="arc"]')).toHaveCount(0)
    await page.getByRole("button", { name: "Redo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="arc"]')).toHaveCount(1)
  })

  test("persists the positive-sweep midpoint of an authored arc", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Arc tools", "Center-point arc")
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5)
    await page.mouse.click(bounds.x + bounds.width * 0.7, bounds.y + bounds.height * 0.5)
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.3)
    const arc = drawing.locator('[data-sketch-entity-type="arc"]')
    await expect(arc).toHaveCount(1)
    const midpoint = await arc.evaluate((element) => {
      type ScreenPoint = Readonly<{
        x: number
        y: number
        matrixTransform: (matrix: unknown) => ScreenPoint
      }>
      const geometry = element as unknown as {
        getPointAtLength(length: number): ScreenPoint
        getScreenCTM(): unknown
        getTotalLength(): number
      }
      const matrix = geometry.getScreenCTM()
      if (!matrix) throw new Error("The authored arc is detached from the sketch viewport.")
      const point = geometry.getPointAtLength(geometry.getTotalLength() / 2).matrixTransform(matrix)
      return { x: point.x, y: point.y }
    })

    await page.getByRole("button", { name: "Point", exact: true }).click()
    await page.mouse.move(midpoint.x, midpoint.y)
    await expect(drawing.locator('[data-sketch-inference="midpoint"]')).toBeVisible()
    await page.mouse.click(midpoint.x, midpoint.y)

    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Midpoint", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Midpoint", { exact: true })).toBeVisible()
  })

  test("authors an elliptical arc with construction-ellipse preview and local history", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Arc tools", "Elliptical arc")
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.72, bounds.y + bounds.height * 0.55)
    await page.mouse.move(bounds.x + bounds.width * 0.62, bounds.y + bounds.height * 0.35)
    await expect(
      drawing.locator('[data-sketch-preview-tool="elliptical-arc-start"] ellipse'),
    ).toBeVisible()
    await page.mouse.click(bounds.x + bounds.width * 0.62, bounds.y + bounds.height * 0.35)
    await page.mouse.move(bounds.x + bounds.width * 0.3, bounds.y + bounds.height * 0.55)
    const preview = drawing.locator('[data-sketch-preview-tool="elliptical-arc-end"]')
    await expect(preview.locator("ellipse")).toBeVisible()
    await expect(preview.locator("polyline")).toBeVisible()
    await page.mouse.click(bounds.x + bounds.width * 0.3, bounds.y + bounds.height * 0.55)

    await expect(drawing.locator('[data-sketch-entity-type="point"]')).toHaveCount(5)
    await expect(drawing.locator('[data-sketch-entity-type="elliptical-arc"]')).toHaveCount(1)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()

    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="elliptical-arc"]')).toHaveCount(0)
    await page.getByRole("button", { name: "Redo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="elliptical-arc"]')).toHaveCount(1)
  })

  test("persists an exact point-on-elliptical-arc relation from the canvas", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Arc tools", "Elliptical arc")
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.72, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.62, bounds.y + bounds.height * 0.35)
    await page.mouse.click(bounds.x + bounds.width * 0.3, bounds.y + bounds.height * 0.55)

    const arc = drawing.locator('[data-sketch-entity-type="elliptical-arc"]').first()
    await expect(arc).toBeVisible()
    const arcPoint = await arc.evaluate((element) => {
      const geometry = element as unknown as {
        getPointAtLength(length: number): {
          matrixTransform(matrix: unknown): { x: number; y: number }
        }
        getScreenCTM(): unknown
        getTotalLength(): number
      }
      const matrix = geometry.getScreenCTM()
      if (!matrix) throw new Error("The elliptical arc is detached from the viewport.")
      const point = geometry
        .getPointAtLength(geometry.getTotalLength() * 0.5)
        .matrixTransform(matrix)
      return { x: point.x, y: point.y }
    })
    await page.getByRole("button", { name: "Point", exact: true }).click()
    await page.mouse.move(arcPoint.x, arcPoint.y)
    await expect(drawing.locator('[data-sketch-inference="point-on-curve"]')).toBeVisible()
    await page.mouse.click(arcPoint.x, arcPoint.y)

    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Point on curve", { exact: true })).toBeVisible()
    await expect(
      page.getByRole("button", { name: "Select constraint Point on curve" }),
    ).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Point on curve", { exact: true })).toBeVisible()
  })

  test("drives both stable axes of a selected ellipse by diameter", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Circle tools", "Center-point ellipse")
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.72, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.35)
    await expect(drawing.locator('[data-sketch-entity-type="ellipse"]')).toHaveCount(1)

    await selectSketchEntities(page, drawing, "ellipse", [0])
    await addDimension(page, "Primary axis diameter", "40 mm")
    await expect(
      page.getByRole("listitem").filter({ hasText: "Primary axis diameter · 40 mm" }),
    ).toBeVisible()

    await selectSketchEntities(page, drawing, "ellipse", [0])
    await addDimension(page, "Secondary axis diameter", "18 mm")
    await expect(
      page.getByRole("listitem").filter({ hasText: "Secondary axis diameter · 18 mm" }),
    ).toBeVisible()
    await expect(
      page.locator('[data-sketch-constraint-kind="dimension"]').filter({ hasText: "40 mm" }),
    ).toBeVisible()
    await expect(
      page.locator('[data-sketch-constraint-kind="dimension"]').filter({ hasText: "18 mm" }),
    ).toBeVisible()
  })

  test("persists an exact full-ellipse quadrant from the canvas", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Circle tools", "Center-point ellipse")
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.72, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.35)
    await page.getByRole("button", { name: "Point", exact: true }).click()

    const negativePrimary = {
      x: bounds.x + bounds.width * 0.28,
      y: bounds.y + bounds.height * 0.55,
    }
    await page.mouse.move(negativePrimary.x, negativePrimary.y)
    await expect(drawing.locator('[data-sketch-inference="quadrant"]')).toBeVisible()
    await page.mouse.click(negativePrimary.x, negativePrimary.y)

    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Quadrant", { exact: true })).toBeVisible()
    await expect(page.getByRole("button", { name: "Select constraint Quadrant" })).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Quadrant", { exact: true })).toBeVisible()
    await expect(page.getByRole("button", { name: "Select constraint Quadrant" })).toBeVisible()
  })

  test("persists an exact point-on-ellipse relation from the canvas", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Circle tools", "Center-point ellipse")
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.72, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.35)
    await page.getByRole("button", { name: "Point", exact: true }).click()

    const parameter = Math.PI / 4
    const ellipsePoint = {
      x: bounds.x + bounds.width * (0.5 + 0.22 * Math.cos(parameter)),
      y: bounds.y + bounds.height * (0.55 - 0.2 * Math.sin(parameter)),
    }
    await page.mouse.move(ellipsePoint.x, ellipsePoint.y)
    await expect(drawing.locator('[data-sketch-inference="point-on-curve"]')).toBeVisible()
    await page.mouse.click(ellipsePoint.x, ellipsePoint.y)

    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Point on curve", { exact: true })).toBeVisible()
    await expect(
      page.getByRole("button", { name: "Select constraint Point on curve" }),
    ).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await openConstraintManager(page)
    await expect(constraintManager(page).getByText("Point on curve", { exact: true })).toBeVisible()
    await expect(
      page.getByRole("button", { name: "Select constraint Point on curve" }),
    ).toBeVisible()
  })

  test("constrains a selected point to a selected full ellipse", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Circle tools", "Center-point ellipse")
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.72, bounds.y + bounds.height * 0.55)
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.35)
    await page.getByRole("button", { name: "Point", exact: true }).click()
    await page.keyboard.down("Shift")
    await page.mouse.click(bounds.x + bounds.width * 0.82, bounds.y + bounds.height * 0.28)
    await page.keyboard.up("Shift")

    await selectSketchEntities(page, drawing, "point", [3])
    await clickSketchEntity(
      page,
      drawing.locator('[data-sketch-entity-type="ellipse"]').first(),
      true,
    )
    const precisionTools = page.getByRole("toolbar", { name: "Sketch precision tools" })
    await precisionTools.getByRole("button", { name: "Point on curve" }).click()

    await openConstraintManager(page)
    const constraintRow = constraintManager(page)
      .getByRole("listitem")
      .getByRole("button", { name: "Point on curve" })
    await expect(constraintRow).toBeVisible()
    await expect(
      page.getByRole("button", { name: "Select constraint Point on curve" }),
    ).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await openConstraintManager(page)
    await expect(constraintRow).toBeVisible()
  })

  test("authors midpoint-line and three-point-circle family variants", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Line tools", "Midpoint line")
    await page.mouse.click(bounds.x + bounds.width * 0.3, bounds.y + bounds.height * 0.65)
    await page.mouse.move(bounds.x + bounds.width * 0.45, bounds.y + bounds.height * 0.55)
    await expect(drawing.locator('[data-sketch-preview-tool="midpoint-line"]')).toBeVisible()
    await page.mouse.click(bounds.x + bounds.width * 0.45, bounds.y + bounds.height * 0.55)
    await expect(page.getByRole("button", { name: /^Set exact Distance:/ })).toBeVisible()

    await selectSketchTool(page, "Circle tools", "Three-point circle")
    await page.mouse.click(bounds.x + bounds.width * 0.58, bounds.y + bounds.height * 0.62)
    await page.mouse.click(bounds.x + bounds.width * 0.8, bounds.y + bounds.height * 0.62)
    await page.mouse.move(bounds.x + bounds.width * 0.69, bounds.y + bounds.height * 0.38)
    await expect(
      drawing.locator('[data-sketch-preview-tool="three-point-circle-third"]'),
    ).toBeVisible()
    await page.mouse.click(bounds.x + bounds.width * 0.69, bounds.y + bounds.height * 0.38)

    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(1)
    await expect(drawing.locator('[data-sketch-entity-type="circle"]')).toHaveCount(1)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
  })

  test("authors both regular polygon variants with an explicit side count", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    const clickAt = (horizontal: number, vertical: number) =>
      page.mouse.click(bounds.x + bounds.width * horizontal, bounds.y + bounds.height * vertical)

    await selectSketchTool(page, "Polygon tools", "Circumscribed polygon")
    await clickAt(0.35, 0.5)
    await page.mouse.move(bounds.x + bounds.width * 0.52, bounds.y + bounds.height * 0.5)
    await expect(
      drawing.locator('[data-sketch-preview-tool="regular-polygon-radius"]'),
    ).toBeVisible()
    await clickAt(0.52, 0.5)
    await expect(drawing.locator('[data-sketch-polygon-preview="circumscribed"]')).toBeVisible()
    await page.keyboard.press("8")
    await expect(drawing.locator('[data-sketch-polygon-side-count="8"]')).toHaveText("8")
    await page.keyboard.press("Enter")

    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(8)
    await expect(drawing.locator('[data-sketch-entity-type="circle"]')).toHaveCount(1)
    await expect(page.getByRole("button", { name: /^Set exact Radius:/ })).toBeVisible()
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()

    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(0)
    await selectSketchTool(page, "Polygon tools", "Inscribed polygon")
    await clickAt(0.65, 0.5)
    await page.mouse.move(bounds.x + bounds.width * 0.78, bounds.y + bounds.height * 0.5)
    await clickAt(0.78, 0.5)
    await expect(drawing.locator('[data-sketch-polygon-preview="inscribed"]')).toBeVisible()
    await page.keyboard.press("4")
    await page.keyboard.press("Enter")

    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(4)
    await expect(drawing.locator('[data-sketch-entity-type="circle"]')).toHaveCount(1)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
    await expect(drawing.locator("[data-sketch-profile-index]")).toHaveCount(1)
  })

  test("authors aligned rectangle and tangent arc design intent", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Rectangle tools", "Aligned rectangle")
    await page.mouse.click(bounds.x + bounds.width * 0.25, bounds.y + bounds.height * 0.62)
    await page.mouse.move(bounds.x + bounds.width * 0.58, bounds.y + bounds.height * 0.5)
    await expect(
      drawing.locator('[data-sketch-preview-tool="aligned-rectangle-end"]'),
    ).toBeVisible()
    await page.mouse.click(bounds.x + bounds.width * 0.58, bounds.y + bounds.height * 0.5)
    await page.mouse.move(bounds.x + bounds.width * 0.64, bounds.y + bounds.height * 0.3)
    await expect(
      drawing.locator('[data-sketch-preview-tool="aligned-rectangle-width"] polygon'),
    ).toBeVisible()
    await page.mouse.click(bounds.x + bounds.width * 0.64, bounds.y + bounds.height * 0.3)

    await expect(drawing.locator('[data-sketch-entity-type="point"]')).toHaveCount(4)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(4)
    await expect(page.getByRole("button", { name: /^Set exact Distance:/ })).toBeVisible()
    await openConstraintManager(page)
    await expect(page.getByText("Perpendicular", { exact: true })).toBeVisible()
    await expect(page.getByText("Parallel", { exact: true })).toHaveCount(2)

    await selectSketchTool(page, "Arc tools", /^Tangent arc (?:Shift\+A|⇧A)$/)
    const tangentStart = drawing.locator('[data-sketch-entity-type="point"]').last()
    await tangentStart.dispatchEvent("pointerdown", {
      bubbles: true,
      button: 0,
      buttons: 1,
      pointerId: 1,
    })
    await page.mouse.move(bounds.x + bounds.width * 0.72, bounds.y + bounds.height * 0.5)
    await expect(drawing.locator('[data-sketch-preview-tool="tangent-arc"]')).toBeVisible()
    await page.mouse.click(bounds.x + bounds.width * 0.72, bounds.y + bounds.height * 0.5)

    await expect(drawing.locator('[data-sketch-entity-type="arc"]')).toHaveCount(1)
    await expect(page.getByRole("button", { name: /^Set exact Radius:/ })).toBeVisible()
    // Drawing closes the Constraint manager; reopen it to read the applied relations.
    await expect(
      (await openConstraintManager(page)).getByText("Tangent", { exact: true }),
    ).toBeVisible()
    await expect(page.getByRole("button", { name: "Line", exact: true })).toHaveAttribute(
      "aria-pressed",
      "true",
    )
    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="arc"]')).toHaveCount(0)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(4)
  })

  test("authors a centered aligned rectangle from its center axis", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Rectangle tools", "Centered aligned rectangle")
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.55)
    await page.mouse.move(bounds.x + bounds.width * 0.7, bounds.y + bounds.height * 0.48)
    await expect(
      drawing.locator('[data-sketch-preview-tool="centered-aligned-rectangle-side"]'),
    ).toBeVisible()
    await page.mouse.click(bounds.x + bounds.width * 0.7, bounds.y + bounds.height * 0.48)
    await page.mouse.move(bounds.x + bounds.width * 0.64, bounds.y + bounds.height * 0.3)
    await expect(
      drawing.locator('[data-sketch-preview-tool="centered-aligned-rectangle-width"] polygon'),
    ).toBeVisible()
    await page.mouse.click(bounds.x + bounds.width * 0.64, bounds.y + bounds.height * 0.3)

    await expect(drawing.locator('[data-sketch-entity-type="point"]')).toHaveCount(7)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(5)
    await expect(page.getByRole("button", { name: /^Set exact Distance:/ })).toBeVisible()
    await openConstraintManager(page)
    await expect(page.getByText("Perpendicular", { exact: true })).toBeVisible()
    await expect(page.getByText("Parallel", { exact: true })).toHaveCount(2)
    await expect(page.getByText("Midpoint", { exact: true })).toHaveCount(3)

    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(0)
  })

  test("authors exact straight and centered slots with analytical end caps", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    // The drawing spans the full viewport, so the free region's center is not the sketch origin;
    // place the centered slot at exact sketch coordinates through the plane projection.
    const slotCenter = await sketchScreenPoint(drawing, 0, 0)
    const projectedEnd = await sketchScreenPoint(drawing, 30, 0)
    const slotEnd = { x: Math.round(projectedEnd.x), y: Math.round(projectedEnd.y) }
    const slotWidth = await sketchScreenPoint(drawing, 30, 12)
    await selectSketchTool(page, "Slot tools", "Centered slot")
    await page.mouse.click(slotCenter.x, slotCenter.y)
    await page.mouse.move(slotEnd.x, slotEnd.y)
    // Use a whole CSS pixel so every browser delivers the same pointer position.
    const slotPreview = drawing.locator('[data-sketch-preview-tool="centered-slot-end"] line')
    await expect
      .poll(async () => {
        const end = await sketchScreenPoint(
          drawing,
          Number(await slotPreview.getAttribute("x2")),
          Number(await slotPreview.getAttribute("y2")),
        )
        return Math.hypot(end.x - slotEnd.x, end.y - slotEnd.y)
      })
      .toBeLessThan(0.01)
    await page.mouse.click(slotEnd.x, slotEnd.y)
    await page.mouse.move(slotWidth.x, slotWidth.y)
    await expect(
      drawing.locator('[data-sketch-preview-tool="centered-slot-width"] polyline'),
    ).toHaveCount(2)
    await page.mouse.click(slotWidth.x, slotWidth.y)

    await expect(drawing.locator('[data-sketch-entity-type="point"]')).toHaveCount(7)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(3)
    await expect(drawing.locator('[data-sketch-entity-type="arc"]')).toHaveCount(2)
    await expect(drawing.locator("[data-sketch-profile-index]")).toHaveCount(1)
    await openConstraintManager(page)
    await expect(drawing.locator('[data-sketch-entity-type="line"][stroke-dasharray]')).toHaveCount(
      1,
    )
    await expect(page.getByText("Midpoint", { exact: true })).toBeVisible()
    await expect(page.getByText("Equal", { exact: true })).toHaveCount(2)
    await expect(page.getByText("Tangent", { exact: true })).toHaveCount(3)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()

    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(0)

    await selectSketchTool(page, "Slot tools", "Straight slot")
    await page.mouse.click(bounds.x + bounds.width * 0.3, bounds.y + bounds.height * 0.65)
    await page.mouse.click(bounds.x + bounds.width * 0.6, bounds.y + bounds.height * 0.65)
    await page.mouse.move(bounds.x + bounds.width * 0.6, bounds.y + bounds.height * 0.5)
    await expect(drawing.locator('[data-sketch-preview-tool="slot-width"] polyline')).toHaveCount(2)
    await page.mouse.click(bounds.x + bounds.width * 0.6, bounds.y + bounds.height * 0.5)

    await expect(drawing.locator('[data-sketch-entity-type="point"]')).toHaveCount(6)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(3)
    await expect(drawing.locator('[data-sketch-entity-type="arc"]')).toHaveCount(2)
    await expect(drawing.locator("[data-sketch-profile-index]")).toHaveCount(1)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()

    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(0)
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await page.mouse.click(bounds.x + bounds.width * 0.35, bounds.y + bounds.height * 0.5)
    await page.mouse.click(bounds.x + bounds.width * 0.65, bounds.y + bounds.height * 0.5)
    await page.keyboard.press("Escape")
    await page.getByRole("button", { name: "Select", exact: true }).click()
    await selectSketchEntities(page, drawing, "line", [0])
    await selectSketchTool(page, "Slot tools", "Slot from selected line")
    await page.mouse.move(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.35)
    await expect(
      drawing.locator('[data-sketch-preview-tool="slot-from-selection-width"] polyline'),
    ).toHaveCount(2)
    await page.mouse.click(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.35)

    await expect(drawing.locator('[data-sketch-entity-type="point"]')).toHaveCount(6)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(3)
    await expect(drawing.locator('[data-sketch-entity-type="arc"]')).toHaveCount(2)
    await expect(drawing.locator("[data-sketch-profile-index]")).toHaveCount(1)
    await expect(drawing.locator('[data-sketch-entity-type="line"][stroke-dasharray]')).toHaveCount(
      1,
    )
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
  })

  test("offers non-blocking exact length and width for a new straight slot", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await selectSketchTool(page, "Slot tools", "Straight slot")
    await page.mouse.click(bounds.x + bounds.width * 0.3, bounds.y + bounds.height * 0.6)
    await page.mouse.click(bounds.x + bounds.width * 0.65, bounds.y + bounds.height * 0.6)
    await page.mouse.click(bounds.x + bounds.width * 0.65, bounds.y + bounds.height * 0.42)

    const lengthTrigger = page.getByRole("button", { name: /^Set exact Distance:/ })
    const precision = page.getByRole("form", { name: "Exact geometry value" })
    await expect(drawing.locator("[data-sketch-profile-index]")).toHaveCount(1)
    await expect(lengthTrigger).toBeVisible()
    await expect(precision).toHaveCount(0)
    await lengthTrigger.click()
    await expect(precision.getByText("Distance", { exact: true })).toBeVisible()
    await precision.getByRole("button", { name: "Apply dimension" }).click()
    await expect(precision.getByText("Diameter", { exact: true })).toBeVisible()
  })

  test("mirrors selected or subsequently picked geometry across a sketch line", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    const clickAt = (horizontal: number, vertical: number) =>
      page.mouse.click(bounds.x + bounds.width * horizontal, bounds.y + bounds.height * vertical)
    const construction = page.getByRole("button", { name: "Construction geometry" })

    await construction.click()
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await clickAt(0.5, 0.3)
    await clickAt(0.5, 0.7)
    await page.keyboard.press("Escape")
    await construction.click()
    await page.getByRole("button", { name: "Line", exact: true }).click()
    await clickAt(0.65, 0.42)
    await clickAt(0.78, 0.58)
    await page.keyboard.press("Escape")
    const lines = drawing.locator('[data-sketch-entity-type="line"]')
    await expect(lines).toHaveCount(2)

    await selectSketchEntities(page, drawing, "line", [1])
    await page.getByRole("button", { name: "Mirror", exact: true }).click()
    await expect(page.getByText("Select a mirror line for the selected geometry.")).toBeVisible()
    await clickSketchEntity(page, lines.first())
    await expect(lines).toHaveCount(3)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
    await expect(page.getByRole("button", { name: "Select", exact: true })).toHaveAttribute(
      "aria-pressed",
      "true",
    )

    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(lines).toHaveCount(2)
    await page.getByRole("button", { name: "Mirror", exact: true }).click()
    await clickSketchEntity(page, lines.first())
    await expect(
      page.getByText("Select geometry to mirror. Press Escape when finished."),
    ).toBeVisible()
    await clickSketchEntity(page, lines.nth(1))
    await expect(lines).toHaveCount(3)
    await expect(page.getByRole("button", { name: "Mirror", exact: true })).toHaveAttribute(
      "aria-pressed",
      "true",
    )
    await drawing.press("Escape")
    await expect(page.getByRole("button", { name: "Select", exact: true })).toHaveAttribute(
      "aria-pressed",
      "true",
    )
  })

  for (const { width, height, theme, reducedMotion } of [
    { width: 512, height: 360, theme: "light", reducedMotion: false },
    { width: 512, height: 360, theme: "dark", reducedMotion: true },
    { width: 1024, height: 480, theme: "light", reducedMotion: false },
    { width: 1024, height: 720, theme: "light", reducedMotion: false },
    { width: 1024, height: 720, theme: "dark", reducedMotion: false },
    { width: 1440, height: 900, theme: "light", reducedMotion: true },
    { width: 1440, height: 900, theme: "dark", reducedMotion: false },
  ] as const) {
    test(`keeps the Precise transform panel reachable at ${width}x${height} in ${theme} theme${reducedMotion ? " with reduced motion" : ""}`, async ({
      page,
    }) => {
      await page.emulateMedia({ reducedMotion: reducedMotion ? "reduce" : "no-preference" })
      await page.setViewportSize({ width, height })
      await page.goto("/")
      await expect(
        page
          .getByRole("status", { name: "Project save status", exact: true })
          .filter({ hasText: /^Saved$/ }),
      ).toBeVisible()
      await page
        .locator("html")
        .evaluate((node, dark) => node.classList.toggle("dark", dark), theme === "dark")
      await page
        .getByRole("toolbar", { name: "Model commands", exact: true })
        .getByRole("button", { name: "Create sketch", exact: true })
        .click()
      // The compact layout hides the Sketch task panel, so pick the plane in the viewport.
      if (width < 1024) await selectOriginPlaneInViewport(page, "xy")
      else await confirmSketchPlane(page)
      const drawing = await drawRectangle(page)
      await selectSketchEntities(page, drawing, "line", [0, 1, 2, 3])
      // Narrower toolbars move Transform into the modification-tools menu.
      const transform = page.getByRole("button", { name: "Transform", exact: true })
      if (await transform.isVisible()) await transform.click()
      else {
        await page.getByRole("button", { name: "Sketch modification tools", exact: true }).click()
        await page.getByRole("option", { name: "Transform", exact: true }).click()
      }
      const exactTransform = page.getByRole("form", { name: "Precise transform" })
      await expect(exactTransform).toBeVisible()
      // The panel stays inside the free canvas and scrolls instead of growing above it.
      const canvas = await unobscuredDrawingBounds(page, drawing)
      const panel = await exactTransform.boundingBox()
      if (!panel) throw new Error("The Precise transform panel must be measurable.")
      expect(panel.y).toBeGreaterThanOrEqual(canvas.y)
      expect(panel.y + panel.height).toBeLessThanOrEqual(canvas.y + canvas.height)
      if (width < 1024) {
        expect(
          await exactTransform.evaluate((element) => element.scrollHeight > element.clientHeight),
        ).toBe(true)
      }
      // The operation layer sits above the view controls, so the first field and Apply stay reachable.
      for (const control of [
        exactTransform.getByRole("combobox").first(),
        exactTransform.getByRole("button", { name: "Apply transform" }),
      ]) {
        await control.scrollIntoViewIfNeeded()
        await expectUncoveredControl(control)
      }
      // Rotate view is the view control enabled while the sketch camera is locked. Whenever the
      // canvas can fit both, the panel leaves it clickable; navigating hides the operation layer
      // with the sketch, and resuming restores the panel.
      const rotateView = page.getByRole("button", { name: "Rotate view", exact: true })
      if (height >= 480) {
        await expectUncoveredControl(rotateView)
        await rotateView.click()
        await expect(rotateView).toHaveAttribute("aria-pressed", "true")
        await expect(exactTransform).toBeHidden()
        await rotateView.click()
        await expect(rotateView).toHaveAttribute("aria-pressed", "false")
        await expect(exactTransform).toBeVisible()
      }
      await exactTransform.getByRole("combobox").first().focus()
      await page.keyboard.press("Escape")
      await expect(exactTransform).toBeHidden()
      // The pass-through layer never blocks the view controls once the panel closes.
      await expectUncoveredControl(rotateView)
    })
  }

  test("transforms selected sketch geometry with one preview and undo entry", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = await drawRectangle(page)
    const lines = drawing.locator('[data-sketch-entity-type="line"]')
    const initialFirstLine = await lines.first().evaluate((line) => ({
      x1: line.getAttribute("x1"),
      x2: line.getAttribute("x2"),
      y1: line.getAttribute("y1"),
      y2: line.getAttribute("y2"),
    }))

    await selectSketchEntities(page, drawing, "line", [0, 1, 2, 3])
    await page.getByRole("button", { name: "Transform", exact: true }).click()
    await expect(drawing.locator("[data-sketch-transform-manipulator]")).toBeVisible()
    await expect(page.getByText(/Arrow keys move/)).toBeVisible()

    await drawing.press("ArrowRight")
    await expect(drawing.locator("[data-sketch-transform-preview]")).toBeVisible()
    await expect(drawing.locator("[data-sketch-transform-preview] > g")).toHaveAttribute(
      "transform",
      /translate\(1 0\)/,
    )
    const exactTransform = page.getByRole("form", { name: "Precise transform" })
    await exactTransform.getByRole("combobox", { name: "Translation X" }).fill("5 mm")
    await exactTransform.getByRole("combobox", { name: "Rotation" }).fill("15 deg")
    await exactTransform.getByRole("combobox", { name: "Scale" }).fill("1.1")
    await expectUncoveredControl(exactTransform.getByRole("button", { name: "Apply transform" }))
    await exactTransform.getByRole("button", { name: "Apply transform" }).click()

    await expect(drawing.locator("[data-sketch-transform-manipulator]")).toHaveCount(0)
    await expect(page.getByRole("button", { name: "Select", exact: true })).toHaveAttribute(
      "aria-pressed",
      "true",
    )
    await expect
      .poll(() =>
        lines.first().evaluate((line) => ({
          x1: line.getAttribute("x1"),
          x2: line.getAttribute("x2"),
          y1: line.getAttribute("y1"),
          y2: line.getAttribute("y2"),
        })),
      )
      .not.toEqual(initialFirstLine)

    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect
      .poll(() =>
        lines.first().evaluate((line) => ({
          x1: line.getAttribute("x1"),
          x2: line.getAttribute("x2"),
          y1: line.getAttribute("y1"),
          y2: line.getAttribute("y2"),
        })),
      )
      .toEqual(initialFirstLine)
  })

  test("creates a two-direction linear sketch pattern with one undo entry", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = await drawRectangle(page)
    const lines = drawing.locator('[data-sketch-entity-type="line"]')

    await selectSketchEntities(page, drawing, "line", [0])
    await page.getByRole("button", { name: "Linear pattern", exact: true }).click()
    const pattern = page.getByRole("form", { name: "Linear pattern" })
    await expect(pattern).toBeVisible()
    await expect(drawing.locator("[data-sketch-linear-pattern-preview] > g")).toHaveCount(2)

    await pattern.getByRole("combobox", { name: "First spacing" }).fill("15 mm")
    await pattern.getByRole("checkbox", { name: "Add second direction" }).check()
    await pattern.getByRole("combobox", { name: "Second spacing" }).fill("10 mm")
    await expect(drawing.locator("[data-sketch-linear-pattern-preview] > g")).toHaveCount(5)
    await expectUncoveredControl(pattern.getByRole("button", { name: "Apply linear pattern" }))
    await pattern.getByRole("button", { name: "Apply linear pattern" }).click()

    await expect(lines).toHaveCount(9)
    await expect(page.getByRole("button", { name: "Select", exact: true })).toHaveAttribute(
      "aria-pressed",
      "true",
    )
    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(lines).toHaveCount(4)
  })

  test("creates a center-based circular sketch pattern with one undo entry", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = await drawRectangle(page)
    const lines = drawing.locator('[data-sketch-entity-type="line"]')

    await selectSketchEntities(page, drawing, "line", [0])
    await page.getByRole("button", { name: "Circular pattern", exact: true }).click()
    const pattern = page.getByRole("form", { name: "Circular pattern" })
    await expect(pattern).toBeVisible()
    await expect(drawing.locator("[data-sketch-circular-pattern-preview] > g")).toHaveCount(3)

    await pattern.getByRole("combobox", { name: "Center X" }).fill("10 mm")
    await pattern.getByRole("combobox", { name: "Instance count" }).fill("4")
    await expect(drawing.locator("[data-sketch-circular-pattern-preview] > g")).toHaveCount(4)
    await expectUncoveredControl(pattern.getByRole("button", { name: "Apply circular pattern" }))
    await pattern.getByRole("button", { name: "Apply circular pattern" }).click()

    await expect(lines).toHaveCount(7)
    await expect(page.getByRole("button", { name: "Select", exact: true })).toHaveAttribute(
      "aria-pressed",
      "true",
    )
    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(lines).toHaveCount(4)
  })

  test("offsets a connected line loop with one editable signed dimension", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = await drawRectangle(page)
    const bounds = await unobscuredDrawingBounds(page, drawing)
    const lines = drawing.locator('[data-sketch-entity-type="line"]')

    await selectSketchEntities(page, drawing, "line", [0, 1, 2, 3])
    await page.getByRole("button", { name: "Offset", exact: true }).click()
    await expect(
      page.getByText("Move the pointer to set the signed offset, then click."),
    ).toBeVisible()
    await page.mouse.move(bounds.x + bounds.width * 0.82, bounds.y + bounds.height * 0.52)
    const preview = drawing.locator('[data-sketch-preview-tool="offset-distance"]')
    await expect(preview).toBeVisible()
    await expect(preview.locator("line")).toHaveCount(4)
    const previewDistance = Number(await preview.getAttribute("data-sketch-offset-distance"))
    expect(Math.abs(previewDistance)).toBeGreaterThan(0.01)
    await page.mouse.click(bounds.x + bounds.width * 0.82, bounds.y + bounds.height * 0.52)

    await expect(lines).toHaveCount(8)
    await openConstraintManager(page)
    const offsetConstraint = page.getByRole("listitem").filter({ hasText: /Offset ·/ })
    await expect(offsetConstraint).toBeVisible()
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()

    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(lines).toHaveCount(4)
    await page.getByRole("button", { name: "Redo", exact: true }).click()
    await expect(lines).toHaveCount(8)

    const signedDistance = async () => {
      const values = await lines.evaluateAll((elements) =>
        [elements[0], elements[4]].map((element) => ({
          x1: Number(element.getAttribute("x1")),
          y1: Number(element.getAttribute("y1")),
          x2: Number(element.getAttribute("x2")),
          y2: Number(element.getAttribute("y2")),
        })),
      )
      const [source, offset] = values
      if (!source || !offset) throw new Error("The offset line pair is not rendered.")
      const directionX = source.x2 - source.x1
      const directionY = source.y2 - source.y1
      const length = Math.hypot(directionX, directionY)
      return (
        (directionX * ((offset.y1 + offset.y2) / 2 - source.y1) -
          directionY * ((offset.x1 + offset.x2) / 2 - source.x1)) /
        length
      )
    }
    const initialDistance = await signedDistance()
    expect(Math.sign(initialDistance)).toBe(Math.sign(previewDistance))
    const oppositeExpression = initialDistance > 0 ? "-8 mm" : "8 mm"
    // Undo and Redo close the Constraint manager; reopen it to edit the dimension.
    await openConstraintManager(page)
    await offsetConstraint.getByRole("button", { name: "Edit dimension" }).click()
    await offsetConstraint
      .getByRole("combobox", { name: "Driving expression" })
      .fill(oppositeExpression)
    await offsetConstraint.getByRole("button", { name: "Save dimension" }).click()

    await expect(offsetConstraint).toContainText(`Offset · ${oppositeExpression}`)
    await expect
      .poll(async () => {
        const distance = await signedDistance()
        return Math.sign(distance) === -Math.sign(initialDistance) && Math.abs(distance) > 7.99
      })
      .toBe(true)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
  })

  test("trims, splits, and extends lines as atomic sketch edits", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    const canvasPoint = (horizontal: number, vertical: number) => ({
      x: bounds.x + bounds.width * horizontal,
      y: bounds.y + bounds.height * vertical,
    })
    const drawLine = async (
      start: Readonly<{ x: number; y: number }>,
      end: Readonly<{ x: number; y: number }>,
    ) => {
      await page.getByRole("button", { name: "Line", exact: true }).click()
      await page.mouse.click(start.x, start.y)
      await page.mouse.click(end.x, end.y)
      await page.keyboard.press("Escape")
      await page.getByRole("button", { name: "Select", exact: true }).click()
    }
    const activateLine = async (
      tool: "Trim" | "Extend" | "Split",
      point: Readonly<{ x: number; y: number }>,
    ) => {
      await page.getByRole("button", { name: tool, exact: true }).click()
      await page.mouse.click(point.x, point.y)
    }

    await drawLine(canvasPoint(0.25, 0.5), canvasPoint(0.75, 0.5))
    await drawLine(canvasPoint(0.4, 0.35), canvasPoint(0.4, 0.65))
    await drawLine(canvasPoint(0.6, 0.35), canvasPoint(0.6, 0.65))
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(3)

    const trimPoint = canvasPoint(0.5, 0.5)
    await activateLine("Trim", { ...trimPoint, y: trimPoint.y + 6 })
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(4)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(3)

    await activateLine("Split", canvasPoint(0.5, 0.5))
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(4)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(3)

    await drawLine(canvasPoint(0.25, 0.75), canvasPoint(0.4, 0.75))
    await drawLine(canvasPoint(0.6, 0.65), canvasPoint(0.6, 0.85))
    const extendTarget = drawing.locator('[data-sketch-entity-type="line"]').nth(3)
    const originalEnd = await extendTarget.getAttribute("x2")
    await page.getByRole("button", { name: "Extend", exact: true }).click()
    await clickSketchEntityAt(page, extendTarget, 0.9)
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(5)
    await expect(extendTarget).not.toHaveAttribute("x2", originalEnd ?? "")
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
  })

  test("preselects and drag-trims multiple curves with one local undo", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    const canvasPoint = (horizontal: number, vertical: number) => ({
      x: bounds.x + bounds.width * horizontal,
      y: bounds.y + bounds.height * vertical,
    })
    const drawLine = async (
      start: Readonly<{ x: number; y: number }>,
      end: Readonly<{ x: number; y: number }>,
    ) => {
      await page.getByRole("button", { name: "Line", exact: true }).click()
      await page.mouse.click(start.x, start.y)
      await page.mouse.click(end.x, end.y)
      await page.keyboard.press("Escape")
      await page.getByRole("button", { name: "Select", exact: true }).click()
    }

    await drawLine(canvasPoint(0.25, 0.4), canvasPoint(0.75, 0.4))
    await drawLine(canvasPoint(0.25, 0.5), canvasPoint(0.75, 0.5))
    await drawLine(canvasPoint(0.25, 0.6), canvasPoint(0.75, 0.6))
    await drawLine(canvasPoint(0.4, 0.3), canvasPoint(0.4, 0.7))
    await drawLine(canvasPoint(0.6, 0.3), canvasPoint(0.6, 0.7))
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(5)

    await page.getByRole("button", { name: "Trim", exact: true }).click()
    const start = canvasPoint(0.5, 0.4)
    const end = canvasPoint(0.5, 0.6)
    await page.mouse.move(start.x, start.y)
    await expect(drawing.locator('[data-sketch-preselected="true"]')).toHaveCount(1)

    await page.mouse.down()
    await page.mouse.move(end.x, end.y, { steps: 5 })

    await expect(drawing).toHaveAttribute("data-sketch-trim-gesture", "active")
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(8)

    await page.mouse.up()
    await expect(drawing).not.toHaveAttribute("data-sketch-trim-gesture")
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(8)

    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(5)
    await page.getByRole("button", { name: "Redo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(8)
  })

  test("trims and splits circles and extends arcs with exact solver feedback", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    const canvasPoint = (horizontal: number, vertical: number) => ({
      x: bounds.x + bounds.width * horizontal,
      y: bounds.y + bounds.height * vertical,
    })
    const clickPoint = (point: Readonly<{ x: number; y: number }>) =>
      page.mouse.click(point.x, point.y)
    const drawLine = async (
      start: Readonly<{ x: number; y: number }>,
      end: Readonly<{ x: number; y: number }>,
    ) => {
      await page.getByRole("button", { name: "Line", exact: true }).click()
      await page.mouse.click(start.x, start.y)
      await page.mouse.click(end.x, end.y)
      await page.keyboard.press("Escape")
      await page.getByRole("button", { name: "Select", exact: true }).click()
    }
    await page.getByRole("button", { name: "Center-point circle", exact: true }).click()
    await clickPoint(canvasPoint(0.65, 0.4))
    await clickPoint(canvasPoint(0.77, 0.4))
    await drawLine(canvasPoint(0.6, 0.2), canvasPoint(0.6, 0.4))
    await drawLine(canvasPoint(0.7, 0.2), canvasPoint(0.7, 0.4))
    const circle = drawing.locator('[data-sketch-entity-type="circle"]')
    await expect(circle).toHaveCount(1)

    await page.getByRole("button", { name: "Trim", exact: true }).click()
    await clickSketchEntityAt(page, circle, 0.25)
    await expect(drawing.locator('[data-sketch-entity-type="circle"]')).toHaveCount(0)
    await expect(drawing.locator('[data-sketch-entity-type="arc"]')).toHaveCount(1)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="circle"]')).toHaveCount(1)

    await page.getByRole("button", { name: "Split", exact: true }).click()
    await clickSketchEntityAt(page, circle, 0.05)
    await expect(drawing.locator('[data-sketch-preview-tool="split-circle-second"]')).toBeVisible()
    await clickSketchEntityAt(page, circle, 0.55)
    await expect(drawing.locator('[data-sketch-entity-type="circle"]')).toHaveCount(0)
    await expect(drawing.locator('[data-sketch-entity-type="arc"]')).toHaveCount(2)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Undo", exact: true }).click()

    await selectSketchTool(page, "Arc tools", "Center-point arc")
    await clickPoint(canvasPoint(0.3, 0.72))
    await clickPoint(canvasPoint(0.4, 0.72))
    await clickPoint(canvasPoint(0.3, 0.59))
    await drawLine(canvasPoint(0.2, 0.66), canvasPoint(0.2, 0.78))
    const arc = drawing.locator('[data-sketch-entity-type="arc"]')
    await expect(arc).toHaveCount(1)
    const originalArcPoints = await arc.getAttribute("points")

    await page.getByRole("button", { name: "Extend", exact: true }).click()
    await clickSketchEntityAt(page, arc, 0.8)
    await expect(arc).not.toHaveAttribute("points", originalArcPoints ?? "")
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
  })

  test("trims and splits ellipses and extends elliptical arcs analytically", async ({ page }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)
    const canvasPoint = (horizontal: number, vertical: number) => ({
      x: bounds.x + bounds.width * horizontal,
      y: bounds.y + bounds.height * vertical,
    })
    const clickPoint = (point: Readonly<{ x: number; y: number }>) =>
      page.mouse.click(point.x, point.y)
    const drawLine = async (
      start: Readonly<{ x: number; y: number }>,
      end: Readonly<{ x: number; y: number }>,
    ) => {
      await page.getByRole("button", { name: "Line", exact: true }).click()
      await clickPoint(start)
      await clickPoint(end)
      await page.keyboard.press("Escape")
      await page.getByRole("button", { name: "Select", exact: true }).click()
    }
    await selectSketchTool(page, "Circle tools", "Center-point ellipse")
    await clickPoint(canvasPoint(0.65, 0.4))
    await clickPoint(canvasPoint(0.77, 0.4))
    await clickPoint(canvasPoint(0.65, 0.24))
    await drawLine(canvasPoint(0.6, 0.18), canvasPoint(0.6, 0.4))
    await drawLine(canvasPoint(0.7, 0.18), canvasPoint(0.7, 0.4))
    const ellipse = drawing.locator('[data-sketch-entity-type="ellipse"]')
    await expect(ellipse).toHaveCount(1)

    await page.getByRole("button", { name: "Trim", exact: true }).click()
    await clickSketchEntityAt(page, ellipse, 0.37)
    await expect(drawing.locator('[data-sketch-entity-type="ellipse"]')).toHaveCount(0)
    await expect(drawing.locator('[data-sketch-entity-type="elliptical-arc"]')).toHaveCount(1)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="ellipse"]')).toHaveCount(1)

    await page.getByRole("button", { name: "Split", exact: true }).click()
    await clickSketchEntityAt(page, ellipse, 0.05)
    await expect(drawing.locator('[data-sketch-preview-tool="split-ellipse-second"]')).toBeVisible()
    await clickSketchEntityAt(page, ellipse, 0.55)
    await expect(drawing.locator('[data-sketch-entity-type="ellipse"]')).toHaveCount(0)
    await expect(drawing.locator('[data-sketch-entity-type="elliptical-arc"]')).toHaveCount(2)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Undo", exact: true }).click()

    await selectSketchTool(page, "Arc tools", "Elliptical arc")
    await clickPoint(canvasPoint(0.3, 0.72))
    await clickPoint(canvasPoint(0.4, 0.72))
    await clickPoint(canvasPoint(0.3, 0.59))
    await clickPoint(canvasPoint(0.2, 0.72))
    await drawLine(canvasPoint(0.25, 0.74), canvasPoint(0.25, 0.88))
    const ellipticalArc = drawing.locator('[data-sketch-entity-type="elliptical-arc"]')
    await expect(ellipticalArc).toHaveCount(1)
    const originalArcPoints = await ellipticalArc.getAttribute("points")

    await page.getByRole("button", { name: "Extend", exact: true }).click()
    await clickSketchEntityAt(page, ellipticalArc, 0.8)
    await expect(ellipticalArc).not.toHaveAttribute("points", originalArcPoints ?? "")
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
  })

  test("persists automatic perpendicular and midpoint inference with Shift suppression", async ({
    page,
  }) => {
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands", exact: true })
      .getByRole("button", { name: "Create sketch", exact: true })
      .click()
    await confirmSketchPlane(page)
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const bounds = await unobscuredDrawingBounds(page, drawing)

    await page.getByRole("button", { name: "Line", exact: true }).click()
    const firstStart = {
      x: bounds.x + bounds.width * 0.3,
      y: bounds.y + bounds.height * 0.65,
    }
    const sharedEndpoint = {
      x: bounds.x + bounds.width * 0.5,
      y: bounds.y + bounds.height * 0.5,
    }
    await page.mouse.click(firstStart.x, firstStart.y)
    await page.mouse.click(sharedEndpoint.x, sharedEndpoint.y)
    const firstLine = drawing.locator('[data-sketch-entity-type="line"]').first()
    const authoredLineBounds = await firstLine.boundingBox()
    if (!authoredLineBounds) throw new Error("The authored reference line is not visible.")
    const perpendicularEnd = {
      x: sharedEndpoint.x - authoredLineBounds.height,
      y: sharedEndpoint.y - authoredLineBounds.width,
    }
    await page.mouse.move(perpendicularEnd.x, perpendicularEnd.y)
    await expect(drawing.locator('[data-sketch-direction-inference="perpendicular"]')).toBeVisible()
    await expect(drawing.locator("[data-sketch-inference-source]")).toHaveCount(1)
    await page.mouse.click(perpendicularEnd.x, perpendicularEnd.y)

    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(2)
    await openConstraintManager(page)
    await expect(page.getByText("Perpendicular", { exact: true })).toBeVisible()

    await page.getByRole("button", { name: "Point", exact: true }).click()
    const firstLineBounds = await firstLine.boundingBox()
    if (!firstLineBounds) throw new Error("The inferred reference line is not visible.")
    const midpointProbe = {
      x: firstLineBounds.x + firstLineBounds.width / 2,
      y: firstLineBounds.y + firstLineBounds.height / 2 + 7,
    }
    await page.keyboard.down("Shift")
    await page.mouse.move(midpointProbe.x, midpointProbe.y)
    await expect(drawing.locator('[data-sketch-inference="midpoint"]')).toHaveCount(0)
    await expect(drawing.locator("[data-sketch-inference-source]")).toHaveCount(0)
    await page.keyboard.up("Shift")
    await page.mouse.move(midpointProbe.x + 1, midpointProbe.y)
    await expect(drawing.locator('[data-sketch-inference="midpoint"]')).toBeVisible()
    await expect(drawing.locator("[data-sketch-inference-source]")).toHaveCount(1)
    await page.mouse.click(midpointProbe.x + 1, midpointProbe.y)

    await expect(drawing.locator('[data-sketch-entity-type="point"]')).toHaveCount(4)
    await page.getByRole("button", { name: "Select", exact: true }).click()
    const midpointConstraint = page.getByRole("button", { name: "Select constraint Midpoint" })
    await expect(midpointConstraint).toBeVisible()
    await midpointConstraint.hover()
    await expect(page.getByRole("tooltip", { name: "Select constraint Midpoint" })).toBeVisible()
    await expect(drawing.locator("[data-sketch-constraint-related-entity-layer]")).toBeVisible()
    // The new point and the first line, whose endpoints are highlighted with it.
    const related = drawing.locator("[data-sketch-constraint-related-entity]")
    await expect(related).toHaveCount(4)
    const lineId = await firstLine.getAttribute("data-sketch-entity-id")
    const pointIds = await drawing
      .locator('circle[data-sketch-entity-type="point"]')
      .evaluateAll((points) => points.map((point) => point.getAttribute("data-sketch-entity-id")))
    const relatedIds = await related.evaluateAll((entities) =>
      entities.map((entity) => entity.getAttribute("data-sketch-constraint-related-entity")),
    )
    expect(relatedIds).toContain(lineId)
    // The first line's two endpoints and the midpoint; the second line's free end is unrelated.
    expect(relatedIds.filter((id) => pointIds.includes(id))).toHaveLength(3)
    await expect(page.getByText("Under-constrained", { exact: true })).toBeVisible()
    await midpointConstraint.click()
    await midpointConstraint.press("Delete")
    await expect(page.getByRole("button", { name: "Select constraint Midpoint" })).toHaveCount(0)
  })

  test("draws, constrains, dimensions, edits, persists, and reopens a profile", async ({
    page,
  }) => {
    test.setTimeout(120_000)
    await page.goto("/")
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible({
      timeout: 30_000,
    })

    await page.getByRole("treeitem", { name: "Variables", exact: true }).click()
    await page.getByRole("button", { name: "Add variable" }).click()
    await page.getByRole("textbox", { name: "Variable name" }).fill("width")
    await page.getByRole("combobox", { name: "Variable expression" }).fill("48 mm")
    await page.getByRole("button", { name: "Apply variables" }).dblclick()

    const variables = page.getByRole("dialog", { name: "Variables", exact: true })
    await variables
      .getByRole("button", { name: "Done", exact: true })
      .filter({ hasText: "Done" })
      .click()
    await expect(variables).toHaveCount(0)
    await invokeModelCommand(page, "Create", "Create sketch")
    await confirmSketchPlane(page, "xz")
    const drawing = await drawRectangle(page)
    await page.getByRole("button", { name: "Undo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(0)
    await page.getByRole("button", { name: "Redo", exact: true }).click()
    await expect(drawing.locator('[data-sketch-entity-type="line"]')).toHaveCount(4)

    await selectSketchEntities(page, drawing, "point", [0])
    await page
      .getByRole("toolbar", { name: "Sketch precision tools" })
      .getByRole("button", { name: "Fix point" })
      .click()
    await selectSketchEntities(page, drawing, "point", [0, 1])
    await addDimension(page, "Horizontal distance", "#width")
    await page.getByRole("button", { name: "Select", exact: true }).click()
    // Expose the same corners after the width constraint shrinks them beneath the model tree.
    const free = await unobscuredDrawingBounds(page, drawing)
    const panStart = { x: free.x + free.width / 2, y: free.y + free.height * 0.8 }
    await page.mouse.move(panStart.x, panStart.y)
    await page.mouse.down({ button: "middle" })
    await page.mouse.move(panStart.x + free.width / 4, panStart.y, { steps: 8 })
    await page.mouse.up({ button: "middle" })
    for (const index of [1, 2]) {
      await expect
        .poll(() =>
          drawing
            .locator('[data-sketch-entity-type="point"]')
            .nth(index)
            .evaluate((element) => {
              const bounds = element.getBoundingClientRect()
              const hit = element.ownerDocument.elementFromPoint(
                bounds.x + bounds.width / 2,
                bounds.y + bounds.height / 2,
              )
              return hit !== null && element.closest("svg")?.contains(hit)
            }),
        )
        .toBe(true)
    }
    await selectSketchEntities(page, drawing, "point", [1, 2])
    await addDimension(page, "Vertical distance", "20 mm")

    await expect(page.getByText("Fully constrained", { exact: true })).toBeVisible()
    await expect(page.getByText("Profile: 960 mm² · 136 mm perimeter")).toBeVisible()
    await page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Extrude", exact: true })
      .dblclick()
    await expect(page.getByRole("form", { name: "Extrude profile" })).toBeVisible()
    await page.getByRole("button", { name: "Cancel" }).click()

    await expect(page.getByRole("treeitem", { name: "Sketch 1", exact: true })).toBeVisible()
    await page.getByRole("treeitem", { name: "Variables", exact: true }).click()
    await page.getByRole("button", { name: "Rename", exact: true }).click()
    await page.getByRole("textbox", { name: "Variable name" }).fill("span")
    await page.getByRole("button", { name: "Rename variable" }).dblclick()

    await expect(page.getByRole("button", { name: "Rename variable" })).toHaveCount(0)
    await variables
      .getByRole("button", { name: "Done", exact: true })
      .filter({ hasText: "Done" })
      .click()
    await expect(variables).toHaveCount(0)
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()

    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await openConstraintManager(page)
    await expect(page.getByText("Horizontal distance · #span", { exact: true })).toBeVisible()
    const verticalConstraint = page
      .getByRole("listitem")
      .filter({ hasText: "Vertical distance · 20 mm" })
    await verticalConstraint.getByRole("button", { name: "Edit dimension" }).click()
    await verticalConstraint.getByRole("combobox", { name: "Driving expression" }).fill("25 mm")
    await verticalConstraint.getByRole("button", { name: "Save dimension" }).click()
    await expect(page.getByText("Vertical distance · 25 mm", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch" }).dblclick()
    await expect(page.getByRole("region", { name: "3D viewport" })).toHaveAttribute(
      "data-rendered-sketch-count",
      "1",
    )
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await expect(page.getByText("Profile: 1,200 mm² · 146 mm perimeter")).toBeVisible()

    await page.reload()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible({
      timeout: 30_000,
    })
    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await openConstraintManager(page)
    await expect(page.getByText("Horizontal distance · #span", { exact: true })).toBeVisible()
    await expect(page.getByText("Vertical distance · 25 mm", { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Finish sketch", exact: true }).click()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await expect(page.getByRole("region", { name: "3D viewport" })).toBeVisible()

    await page.getByRole("treeitem", { name: "Sketch 1", exact: true }).click()
    await page.getByRole("button", { name: "Cancel" }).click()
    await expect(page.getByRole("img", { name: "Editable sketch geometry" })).toHaveCount(0)
    await expect(page.getByRole("region", { name: "3D viewport" })).toHaveAttribute(
      "data-rendered-sketch-count",
      "1",
    )
    await expect(page.getByRole("region", { name: "3D viewport" })).toHaveAttribute(
      "data-rendered-sketch-profile-count",
      "1",
    )

    await page
      .getByRole("complementary", { name: "Model tree", exact: true })
      .getByRole("button", { name: "Actions for Sketch 1", exact: true })
      .click()
    await page.getByRole("menuitem", { name: "Rename Sketch 1…" }).click()
    const renameSketch = page.getByRole("dialog", { name: "Rename sketch" })
    await renameSketch.getByRole("textbox", { name: "Sketch name" }).fill("Mounting profile")
    await renameSketch.getByRole("button", { name: "Rename sketch", exact: true }).dblclick()
    await expect(
      page.getByRole("treeitem", { name: "Mounting profile", exact: true }),
    ).toBeVisible()

    await page.reload()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible({
      timeout: 30_000,
    })
    await expect(
      page.getByRole("treeitem", { name: "Mounting profile", exact: true }),
    ).toBeVisible()
  })
})
