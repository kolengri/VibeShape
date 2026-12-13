import type { Locator, Page } from "@playwright/test"
import { expect, test } from "./fixtures"
import { confirmSketchPlane, drawRectangle } from "./sketch-helpers"

async function clickUsableControl(page: Page, control: Locator) {
  await expect(control).toBeVisible()
  await control.scrollIntoViewIfNeeded()
  const point = await control.evaluate((element) => {
    const bounds = element.getBoundingClientRect()
    const x = bounds.x + bounds.width / 2
    const y = bounds.y + bounds.height / 2
    // The interior square spans 24px; edge midpoints avoid the Button's rounded corners.
    const offsets = [4, 16, 28].flatMap((x) => [4, 16, 28].map((y) => ({ x, y })))
    offsets.push({ x: 16, y: 1 }, { x: 16, y: 31 }, { x: 1, y: 16 }, { x: 31, y: 16 })
    const receivesPointer = offsets.map(({ x, y }) =>
      element.contains(element.ownerDocument.elementFromPoint(bounds.x + x, bounds.y + y)),
    )
    return { x, y, width: bounds.width, height: bounds.height, receivesPointer }
  })
  expect(point.width).toBe(32)
  expect(point.height).toBe(32)
  expect(
    point.receivesPointer.slice(0, 9).every(Boolean),
    "The control must expose a usable 24px interior square.",
  ).toBe(true)
  expect(
    point.receivesPointer.slice(9).every(Boolean),
    "The control's straight edge midpoints must remain usable.",
  ).toBe(true)
  await page.mouse.move(point.x, point.y)
  await page.mouse.click(point.x, point.y)
}

async function expectAssistantBesideToolbar(page: Page, toolbar: Locator) {
  await page.getByRole("button", { name: "AI chat", exact: true }).click()
  const assistant = page.getByRole("complementary", { name: "AI chat", exact: true })
  await expect(assistant).toBeVisible()
  const [barBounds, panelBounds] = await Promise.all([
    toolbar.boundingBox(),
    assistant.boundingBox(),
  ])
  if (!barBounds || !panelBounds) {
    throw new Error("The toolbar and assistant must remain measurable.")
  }
  // Chat occupies the body lane below the full-width toolbar (#449).
  expect(panelBounds.y).toBeGreaterThanOrEqual(barBounds.y + barBounds.height)
  expect(panelBounds.x + panelBounds.width).toBeLessThanOrEqual(barBounds.x + barBounds.width + 1)
  await assistant.getByRole("button", { name: "Collapse AI chat", exact: true }).click()
  await expect(assistant).toHaveCount(0)
}

async function expectCompactRail(toolbar: Locator, control: Locator) {
  const [railBounds, buttonBounds, undoBounds] = await Promise.all([
    toolbar.locator(".overflow-x-auto").boundingBox(),
    control.boundingBox(),
    toolbar.getByRole("button", { name: "Undo", exact: true }).boundingBox(),
  ])
  if (!railBounds || !buttonBounds || !undoBounds) {
    throw new Error("The scrolling rail and controls must remain measurable.")
  }
  expect(railBounds.height).toBe(buttonBounds.height)
  expect(railBounds.y).toBe(buttonBounds.y)
  await expect(toolbar).toHaveCSS("height", "36px")
  await expect(toolbar.locator("[data-sketch-track]")).toHaveCSS("scrollbar-width", "none")
  expect(undoBounds.y).toBe(buttonBounds.y)
}

async function scrollToolbarAtLowerEdge(page: Page, toolbar: Locator) {
  const rail = toolbar.locator(".overflow-x-auto")
  const initial = await rail.evaluate((element) => {
    const bounds = element.getBoundingClientRect()
    return {
      x: bounds.x + bounds.width / 2,
      y: bounds.bottom - 1,
      scrollLeft: element.scrollLeft,
      width: element.clientWidth,
      scrollWidth: element.scrollWidth,
    }
  })
  expect(initial.scrollWidth).toBeGreaterThan(initial.width)
  await page.mouse.move(initial.x, initial.y)
  await page.mouse.wheel(160, 0)
  await expect
    .poll(() => rail.evaluate((element) => element.scrollLeft))
    .toBeGreaterThan(initial.scrollLeft)
  await expect(rail).toHaveAttribute("data-more-left", "")
  const offset = await rail.evaluate((element) => element.scrollLeft)
  await page.mouse.wheel(0, -100)
  await expect.poll(() => rail.evaluate((element) => element.scrollLeft)).toBeLessThan(offset)
  return rail
}

for (const width of [800, 1280]) {
  test(`keeps sketch toolbar targets usable and scrolling reachable at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 })
    await page.goto("/")
    const toolbar = page.getByRole("toolbar", { name: "Model commands" })
    await toolbar.getByRole("button", { name: "Create sketch", exact: true }).click()
    if (width === 800) {
      await page.getByRole("button", { name: "Open task panel", exact: true }).click()
    }
    await confirmSketchPlane(page, "xy")
    const drawing = page.getByRole("img", { name: "Editable sketch geometry" })
    const extrude = toolbar.getByRole("button", { name: "Extrude", exact: true })
    const unavailableReason = page.getByRole("dialog", { name: "Extrude", exact: true })
    const form = page.getByRole("form", { name: "Extrude profile", exact: true })

    await expect(extrude).toHaveAttribute("aria-disabled", "true")
    await clickUsableControl(page, extrude)
    await expect(unavailableReason).toBeVisible()
    await expect(form).toHaveCount(0)
    await page.keyboard.press("Escape")
    await expect(unavailableReason).not.toBeVisible()
    await expect(drawing).toBeVisible()
    await expectCompactRail(toolbar, extrude)
    await expectAssistantBesideToolbar(page, toolbar)

    const rail = await scrollToolbarAtLowerEdge(page, toolbar)
    const orbit = toolbar.getByRole("button", { name: "Orbit 3D view", exact: true })
    await clickUsableControl(page, orbit)
    await expect(orbit).toHaveAttribute("aria-pressed", "true")
    const normal = toolbar.getByRole("button", { name: "Normal to sketch", exact: true })
    await clickUsableControl(page, normal)
    await expect(normal).toHaveAttribute("aria-pressed", "true")
    await expect(drawing).not.toHaveAttribute("data-sketch-spatial", "true")

    const manager = toolbar.getByRole("button", { name: "Open constraint manager", exact: true })
    await clickUsableControl(page, manager)
    await expect(page.getByRole("dialog", { name: /^Constraint manager/ })).toBeVisible()
    await expect(manager).toBeFocused()
    await page.keyboard.press("Escape")
    await expect(drawing).toBeVisible()

    await normal.focus()
    await normal.press("Home")
    await expect(extrude).toBeFocused()
    await expect.poll(() => rail.evaluate((element) => element.scrollLeft)).toBe(0)
    await expect(extrude).toHaveCSS("outline-offset", "-2px")
    await extrude.press("ArrowRight")
    const revolve = rail.getByRole("button", { name: "Revolve", exact: true })
    await expect(revolve).toBeFocused()
    await expect(revolve).toHaveCSS("outline-style", "solid")
    await expect(revolve).toHaveCSS("outline-width", "2px")
    await expect(revolve).toHaveCSS("outline-offset", "-2px")
    await page.keyboard.press("Home")
    await expect(extrude).toBeFocused()
    await extrude.press("Enter")
    await expect(unavailableReason).toBeVisible()
    await expect(form).toHaveCount(0)
    await page.keyboard.press("Escape")

    await drawRectangle(page)
    await expect(extrude).toBeEnabled()
    await expect(extrude).toHaveAttribute("data-loading", "false")
    await clickUsableControl(page, extrude)
    await expect(form).toBeVisible()
    await expect(page.getByRole("region", { name: "3D viewport" })).toHaveAttribute(
      "data-preview-status",
      "ready",
    )
    await expect(toolbar).toHaveAttribute("data-sketch-mode", "false")
    expect(await toolbar.evaluate((element) => element.getBoundingClientRect().height)).toBe(36)
    await expectAssistantBesideToolbar(page, toolbar)
  })
}

test("fades only overflowing sketch tools without changing the toolbar height on resize", async ({
  page,
}) => {
  await page.addInitScript(() => {
    localStorage.setItem(
      "vibeshape.viewer-preferences.v1",
      JSON.stringify({
        version: 1,
        theme: "light",
        autoHideConsumedSketches: true,
        preferredExportFormat: "3mf",
      }),
    )
  })
  await page.setViewportSize({ width: 1280, height: 900 })
  await page.goto("/")
  const toolbar = page.getByRole("toolbar", { name: "Model commands" })
  await toolbar.getByRole("button", { name: "Create sketch", exact: true }).click()
  await confirmSketchPlane(page, "xy")
  const fadingRail = toolbar.locator("[data-sketch-track]:is([data-more-left],[data-more-right])")
  await expect(fadingRail).toHaveCount(1)
  await expect(toolbar).toHaveCSS("height", "36px")
  await page.setViewportSize({ width: 2000, height: 900 })
  await expect(fadingRail).toHaveCount(0)
  await expect(toolbar).toHaveCSS("height", "36px")
  const height = (await toolbar.boundingBox())?.height ?? 0
  expect(height).toBeGreaterThanOrEqual(32)
  expect(height).toBeLessThanOrEqual(42)
  await page.keyboard.press("l")
  await expect(page.getByText("Place the start of the line.", { exact: true })).toBeVisible()
  await expect(
    page.getByText("Choose a drawing tool or press S for sketch shortcuts."),
  ).toHaveCount(0)
  await page.screenshot({ path: test.info().outputPath("wide-sketch.png") })
  await page.keyboard.press("s")
  await page
    .getByRole("toolbar", { name: "Sketch shortcuts" })
    .getByRole("button", { name: "Construction geometry" })
    .click()
  await expect(toolbar.getByRole("button", { name: "Construction geometry" })).toHaveAttribute(
    "aria-pressed",
    "true",
  )
  await expect(toolbar.getByRole("button", { name: "Line", exact: true })).toHaveAttribute(
    "aria-pressed",
    "true",
  )
  await page.setViewportSize({ width: 1024, height: 768 })
  await expect(toolbar.locator("[data-sketch-track]")).toHaveAttribute("data-more-right", "")
  await expect(toolbar).toHaveCSS("height", "36px")
})

test("keeps focus in model search when it dismisses sketch shortcuts", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto("/")
  const toolbar = page.getByRole("toolbar", { name: "Model commands" })
  await toolbar.getByRole("button", { name: "Create sketch", exact: true }).click()
  await confirmSketchPlane(page, "xy")

  const line = toolbar.getByRole("button", { name: "Line", exact: true })
  const shortcuts = page.getByRole("toolbar", { name: "Sketch shortcuts" })
  await line.press("s")
  await expect(shortcuts).toBeVisible()
  const search = page.getByRole("searchbox", { name: "Search model" })
  await search.click()
  await expect(shortcuts).toHaveCount(0)
  await page.keyboard.type("sketch")
  await expect(search).toHaveValue("sketch")
  await expect(search).toBeFocused()

  await line.press("s")
  await expect(shortcuts).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(line).toBeFocused()
})
