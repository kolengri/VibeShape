import { expect, test } from "./fixtures"
import { invokeModelCommand } from "./model-command-support"

test("restores the open model and its chosen view after a WebGL context loss", async ({ page }) => {
  await page.goto("/")
  await invokeModelCommand(page, "Primitives", "Box")
  await page
    .getByRole("form", { name: "Create box" })
    .getByRole("button", { name: "Create box", exact: true })
    .click()
  const region = page.getByRole("region", { name: "3D viewport" })
  const canvas = region.locator("canvas").first()
  await expect(region).toHaveAttribute("data-rendered-feature-count", "1")
  await region.getByRole("button", { name: "Fit view" }).click()
  await region.getByRole("button", { name: "Standard views" }).click()
  await page.getByRole("menuitem", { name: "Front", exact: true }).click()
  await page.mouse.move(0, 0)
  const bounds = await canvas.boundingBox()
  if (!bounds) throw new Error("Expected the model canvas to be visible.")
  const clip = {
    x: Math.floor(bounds.x + bounds.width / 2 - 60),
    y: Math.floor(bounds.y + bounds.height / 2 - 60),
    width: 120,
    height: 120,
  }
  type ContextLoss = { loseContext(): void; restoreContext(): void }
  type ModelCanvas = {
    getContext(kind: "webgl2"): { getExtension(name: string): ContextLoss | null } | null
  }
  const extension = await canvas.evaluateHandle((element) => {
    const gl = (element as unknown as ModelCanvas).getContext("webgl2")
    const loss = gl?.getExtension("WEBGL_lose_context")
    if (!loss) throw new Error("This browser does not support controlled WebGL context loss.")
    return loss
  })
  const image = await page.screenshot({ clip })
  await region.getByRole("button", { name: "Standard views" }).click()
  const top = page.getByRole("menuitem", { name: "Top", exact: true })
  await expect(top).toBeVisible()
  await extension.evaluate((loss) => loss.loseContext())
  await expect(top).toBeHidden()
  const message = region.getByText("3D view paused. Waiting for the browser to restore graphics.")
  await expect(message).toBeVisible()
  await expect(region.getByRole("button", { name: "Fit view" })).toHaveCount(0)
  await expect(page.getByRole("treeitem", { name: "Box 1", exact: true })).toBeVisible()
  await extension.evaluate((loss) => loss.restoreContext())
  await expect(message).toBeHidden()
  await expect(region.getByRole("button", { name: "Fit view" })).toBeVisible()
  await expect.poll(async () => (await page.screenshot({ clip })).equals(image)).toBe(true)
  await canvas.click({ button: "right", position: { x: bounds.width / 2, y: bounds.height / 2 } })
  const actions = page.getByRole("menu", { name: "Selection actions" })
  await expect(actions).toBeVisible()
  await extension.evaluate((loss) => loss.loseContext())
  await expect(actions).toBeHidden()
  await expect(message).toBeVisible()
  await extension.evaluate((loss) => loss.restoreContext())
  await expect(message).toBeHidden()
  await expect(actions).toBeHidden()
  await extension.dispose()
})
