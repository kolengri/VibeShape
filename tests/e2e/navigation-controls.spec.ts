import type { Page } from "@playwright/test"
import { openApplicationMenuItem } from "./application-menu-support"
import { saved } from "./authored-parts-ui-support"
import { expect, test } from "./fixtures"

const settingsDialog = (page: Page) => page.getByRole("dialog", { name: "Settings", exact: true })
const shortcutHelp = (page: Page) =>
  page.getByRole("dialog", { name: "Keyboard shortcuts", exact: true })

async function openControls(page: Page) {
  // The startup menu is replaced when the editor mounts after a project reload.
  await saved(page)
  await openApplicationMenuItem(page, "Settings…")
  await settingsDialog(page).getByRole("tab", { name: "Controls", exact: true }).click()
  return settingsDialog(page)
}

async function selectOption(page: Page, name: string, value: string) {
  await settingsDialog(page).getByRole("combobox", { name, exact: true }).click()
  await page.getByRole("option", { name: value, exact: true }).click()
}

async function viewportCameraProbe(page: Page) {
  const canvas = page.getByRole("region", { name: "3D viewport", exact: true }).locator("canvas")
  await expect(canvas).toHaveAttribute("data-orientation-inset", /^\d/)
  const bounds = await canvas.boundingBox()
  const inset = await canvas.getAttribute("data-orientation-inset")
  if (!bounds || !inset) throw new Error("Viewport orientation inset is unavailable.")
  const [offsetX = 0, offsetY = 0, size = 0] = inset.split(",").map(Number)
  const clip = {
    x: bounds.x + offsetX,
    y: bounds.y + bounds.height - offsetY - size,
    width: size,
    height: size,
  }
  const position = { x: bounds.x + bounds.width * 0.4, y: bounds.y + bounds.height * 0.55 }
  async function drag(button: "middle" | "right") {
    await page.mouse.move(position.x, position.y)
    await page.mouse.down({ button })
    await page.mouse.move(position.x + 60, position.y + 35, { steps: 6 })
    await page.mouse.up({ button })
  }
  return { screenshot: () => page.screenshot({ clip }), drag, position }
}

test("stores viewport gestures and updates orientation only for the assigned orbit button", async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "hid", { configurable: true, value: undefined })
  })
  await page.goto("/")
  const controls = await openControls(page)
  await expect(controls.getByRole("status")).toContainText(
    "SpaceMouse requires a browser with WebHID support",
  )
  await expect(controls.getByRole("button", { name: "Connect SpaceMouse" })).toHaveCount(0)
  await selectOption(page, "Middle-button drag", "Pan")
  await selectOption(page, "Right-button drag", "Orbit")
  await controls.getByRole("button", { name: "Done" }).click()

  const camera = await viewportCameraProbe(page)
  const before = await camera.screenshot()
  await camera.drag("middle")
  expect((await camera.screenshot()).equals(before)).toBe(true)
  await camera.drag("right")
  await expect.poll(async () => (await camera.screenshot()).equals(before)).toBe(false)

  await page.reload()
  await openControls(page)
  await expect(controls.getByRole("combobox", { name: "Middle-button drag" })).toHaveText("Pan")
  await controls.getByRole("button", { name: "Reset navigation" }).click()
  await expect(controls.getByRole("combobox", { name: "Middle-button drag" })).toHaveText("Orbit")
  await expect(controls.getByRole("combobox", { name: "Right-button drag" })).toHaveText("Pan")
})

test("reports shortcut conflicts and applies a replacement binding across reload", async ({
  page,
}) => {
  await page.goto("/")
  const controls = await openControls(page)
  await selectOption(page, "Command", "Keyboard shortcuts")
  const binding = controls.getByRole("textbox", { name: "Shortcut", exact: true })
  await expect(binding).toHaveValue("F1")
  await binding.press("e")
  await expect(controls.getByRole("alert")).toHaveText(/assigned to Extrude/)
  await expect(binding).toHaveValue("F1")
  await binding.press("j")
  await expect(binding).toHaveValue("J")
  await controls.getByRole("button", { name: "Done" }).click()

  await page.reload()
  await expect(page.getByRole("status", { name: "Project save status" })).toHaveText("Saved")
  await page.keyboard.press("F1")
  await expect(shortcutHelp(page)).toHaveCount(0)
  await page.keyboard.press("j")
  await expect(shortcutHelp(page)).toBeVisible()
  await page.keyboard.press("Escape")

  await openControls(page)
  await selectOption(page, "Command", "Keyboard shortcuts")
  await expect(binding).toHaveValue("J")
  await controls.getByRole("button", { name: "Clear shortcut", exact: true }).click()
  await expect(binding).toHaveValue("Unassigned")
  await controls.getByRole("button", { name: "Reset shortcut", exact: true }).click()
  await expect(binding).toHaveValue("F1")
})

test("connects a selected HID device, moves the camera and reports disconnect", async ({
  page,
}) => {
  await page.addInitScript(() => {
    const device = Object.assign(new EventTarget(), {
      opened: false,
      vendorId: 0x256f,
      collections: [{ usagePage: 1, usage: 8 }],
      async open() {
        this.opened = true
      },
      async close() {
        this.opened = false
      },
    })
    const hid = Object.assign(new EventTarget(), {
      async requestDevice({
        filters,
      }: {
        filters: { usagePage: number; usage: number; vendorId: number }[]
      }) {
        return filters.some(
          ({ usagePage, usage, vendorId }) =>
            usagePage === 1 && usage === 8 && vendorId === device.vendorId,
        )
          ? [device]
          : []
      },
    })
    Object.defineProperty(navigator, "hid", { configurable: true, value: hid })
    ;(globalThis as typeof globalThis & EventTarget).addEventListener(
      "test-spacemouse-motion",
      () => {
        const data = new DataView(new ArrayBuffer(12))
        data.setInt16(10, -350, true)
        device.dispatchEvent(Object.assign(new Event("inputreport"), { data, reportId: 1 }))
      },
    )
    ;(globalThis as typeof globalThis & EventTarget).addEventListener(
      "test-spacemouse-disconnect",
      () => hid.dispatchEvent(Object.assign(new Event("disconnect"), { device })),
    )
  })
  await page.goto("/")
  const controls = await openControls(page)
  await controls.getByRole("button", { name: "Connect SpaceMouse", exact: true }).click()
  await expect(controls.getByRole("status")).toContainText("SpaceMouse connected")
  await controls.getByRole("button", { name: "Done" }).click()
  const camera = await viewportCameraProbe(page)
  await page.mouse.move(camera.position.x, camera.position.y)
  const before = await camera.screenshot()
  await page.evaluate(() =>
    (globalThis as typeof globalThis & EventTarget).dispatchEvent(
      new Event("test-spacemouse-motion"),
    ),
  )
  await expect.poll(async () => (await camera.screenshot()).equals(before)).toBe(false)
  await page.evaluate(() =>
    (globalThis as typeof globalThis & EventTarget).dispatchEvent(
      new Event("test-spacemouse-disconnect"),
    ),
  )
  await openControls(page)
  await expect(controls.getByRole("status")).toContainText("SpaceMouse disconnected")
})
