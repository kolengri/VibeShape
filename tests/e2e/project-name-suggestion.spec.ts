import type {
  AssistantBridge,
  AssistantResult,
  AssistantSnapshot,
} from "../../packages/automation-api/src/assistant"
import { openApplicationMenuItem } from "./application-menu-support"
import { expect, test } from "./fixtures"
import { routeNativeProjectAccess } from "./native-project-access-support"

test.use({ locale: "de-DE" })

test("generates a localized project name on demand and keeps it after reload", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" })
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
  let requests = 0
  await page.route("https://api.openai.com/v1/chat/completions", async (route) => {
    requests += 1
    const body = route.request().postDataJSON()
    expect(body.model).toBe("fixture-model")
    expect(body.messages[0].content).toContain("de-DE")
    expect(body.tools).toBeUndefined()
    const content = requests === 1 ? "Bauteil" : "Werkstück"
    await route.fulfill({ json: { choices: [{ message: { content }, finish_reason: "stop" }] } })
  })

  await page.goto("/")
  await openApplicationMenuItem(page, "Rename project")
  const rename = page.getByRole("dialog", { name: "Rename project", exact: true })
  await rename.getByRole("button", { name: "Set up AI name suggestions" }).click()
  const settings = page.getByRole("dialog", { name: "Naming model", exact: true })
  await settings.getByRole("combobox", { name: "Provider", exact: true }).click()
  await page.getByRole("option", { name: "OpenAI", exact: true }).click()
  await settings.getByRole("textbox", { name: "API model" }).fill("fixture-model")
  await settings.getByRole("textbox", { name: "API model" }).press("Enter")
  await expect(settings).toHaveCount(0)
  await expect(
    rename.getByText("Project labels will be sent to https://api.openai.com."),
  ).toBeVisible()
  expect(requests).toBe(0)
  const name = rename.getByRole("textbox", { name: "Project name" })
  await rename.getByRole("button", { name: "Suggest a name with AI" }).click()
  await expect(name).toHaveValue("Bauteil")
  await page.locator("html").evaluate((root) => {
    root.style.zoom = "2"
  })
  const again = rename.getByRole("button", { name: "Suggest again" })
  await expect(again).toBeInViewport({ ratio: 1 })
  await again.click()
  await expect(name).toHaveValue("Werkstück")
  await name.fill("Mein Werkstück")
  await expect(again).toHaveCount(0)
  await rename.getByRole("button", { name: "Rename project", exact: true }).click()
  await expect(rename).toHaveCount(0)
  await page.reload()
  await openApplicationMenuItem(page, "Rename project")
  await expect(name).toHaveValue("Mein Werkstück")
  await expect(rename.getByRole("button", { name: "Suggest a name with AI" })).toHaveCount(0)
  expect(requests).toBe(2)
})

test("uses connected Codex without API setup or a chat turn and cancels stale suggestions", async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: "dark", reducedMotion: "reduce" })
  await page.setViewportSize({ width: 1024, height: 768 })
  await routeNativeProjectAccess(
    page,
    { name: "VibeShape assistant", version: "1" },
    "org.vibeshape.naming",
  )
  await page.addInitScript(() => {
    localStorage.setItem(
      "vibeshape.assistant-preferences.v1",
      JSON.stringify({ version: 1, agent: { command: "codex-acp", args: [] } }),
    )
    let snapshot: AssistantSnapshot
    let suggestions = 0
    const current = async () => ({ ok: true as const, value: snapshot })
    let pending: { id: string; resolve: (result: AssistantResult) => void } | undefined
    const bridge: AssistantBridge = {
      protocolVersion: 1,
      async connect({ projectId }) {
        snapshot = {
          projectId,
          sessionToken: "name-owner",
          sessionId: "chat",
          status: "ready",
          canResume: true,
          modes: [{ id: "read-only", name: "Read-only" }],
          currentModeId: null,
          models: [],
          currentModelId: null,
          configOptions: [],
          authMethods: [],
          attachmentCapabilities: { text: false, images: false },
        }
        return current()
      },
      async suggestProjectName({ projectId, sessionToken, requestId, context }) {
        if (
          projectId !== snapshot.projectId ||
          sessionToken !== snapshot.sessionToken ||
          context.language !== "de-DE"
        )
          throw new Error("Incorrect naming context")
        if (sessionStorage.getItem("cancelled"))
          return {
            ...(await current()),
            suggestedName: ++suggestions === 1 ? "Stütze" : "Halterung",
          }
        return new Promise((resolve) => {
          pending = { id: requestId, resolve }
        })
      },
      async cancelProjectName({ requestId }) {
        if (pending?.id === requestId) {
          sessionStorage.setItem("cancelled", "true")
          pending.resolve({ ...(await current()), suggestedName: "Late name" })
        }
        return current()
      },
      async prompt() {
        throw new Error("Naming must not send chat messages.")
      },
      cancel: current,
      disconnect: current,
      respondPermission: current,
      setMode: current,
      setModel: current,
      setConfigOption: current,
      respondQuestion: current,
      authenticate: current,
      onEvent: () => () => {},
    }
    Object.assign(globalThis, { vibeshapeAssistant: bridge })
  })
  await page.goto("/")
  await openApplicationMenuItem(page, "Rename project")
  const rename = page.getByRole("dialog", { name: "Rename project", exact: true })
  const name = rename.getByRole("textbox", { name: "Project name" })
  const suggest = rename.getByRole("button", { name: "Suggest with Codex" })
  await expect(suggest).toBeVisible()
  await expect(rename.getByRole("button", { name: "Set up AI name suggestions" })).toHaveCount(0)
  await expect(name).toBeFocused()
  await suggest.click()
  await expect(suggest).toHaveAttribute("aria-busy", "true")
  await name.fill("Manual title")
  await expect.poll(() => page.evaluate(() => sessionStorage.getItem("cancelled"))).toBe("true")
  await expect(name).toHaveValue("Manual title")
  await rename.getByRole("button", { name: "Cancel" }).click()
  await openApplicationMenuItem(page, "Rename project")
  await suggest.click()
  await expect(name).toHaveValue("Stütze")
  await rename.getByRole("button", { name: "Suggest again with Codex" }).click()
  await expect(name).toHaveValue("Halterung")
  await expect(name).toBeFocused()
  await name.press("Enter")
  await expect(rename).toHaveCount(0)
  await expect(page.getByRole("tab", { name: "Halterung", exact: true })).toBeVisible()
})
