import "../../../../tests/unit/support/dom"
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, mock } from "bun:test"
import { sketchRecordSchema } from "@vibeshape/domain/sketch"
import { vi } from "../../../../tests/unit/support/bun-test"
import type { DocumentControllerState } from "./document-controller"

class ResizeObserverMock {
  observe() {}
  unobserve() {}
  disconnect() {}
}

const renameActiveProject = (() => vi.fn())()

const canSuggestProjectName = vi.fn(async () => true)
const originalModule1 = { ...(await import("./document-controller")) }
mock.module("./document-controller", () => ({
  ...originalModule1,
  renameActiveProject,
  getProjectRuntime: () => ({ canSuggestProjectName }),
}))

const { act, cleanup, render, screen, waitFor } = await import("@testing-library/react")
const { default: userEvent } = await import("@testing-library/user-event")
const { I18nProvider } = await import("@vibeshape/i18n/provider")
const { TooltipProvider } = await import("@vibeshape/ui/components/tooltip")
const { i18n } = await import("../i18n")
const { ApiAssistantProvider } = await import("../assistant/api-assistant-provider")
const { saveApiPreferences } = await import("../assistant/api-assistant-preferences")
const { DocumentRenameDialog } = await import("./document-rename-dialog")

const controller = {
  status: "ready",
  report: {
    mode: "read-write",
    snapshot: {
      id: "0195b5ac-b220-7a2c-8c33-67a36a7f21ac",
      revision: 3,
      name: "Bracket",
    },
  },
} as DocumentControllerState

beforeAll(() => vi.stubGlobal("ResizeObserver", ResizeObserverMock))
afterAll(() => vi.unstubAllGlobals())

function renderDialog(state = controller) {
  render(
    <I18nProvider i18n={i18n} initialLocale="en">
      <TooltipProvider>
        <ApiAssistantProvider>
          <DocumentRenameDialog controller={state} />
        </ApiAssistantProvider>
      </TooltipProvider>
    </I18nProvider>,
  )
}

const untitled = {
  ...controller,
  saveStatus: "saved",
  report: {
    ...controller.report,
    snapshot: {
      ...controller.report?.snapshot,
      name: "Untitled project",
      features: [],
      variables: [],
      sketches: [
        sketchRecordSchema.parse({
          schemaVersion: 0,
          id: "0195b5ac-b220-7a2c-8c33-67a36a7f21ad",
          label: "Hinge",
          plane: "xy",
          entities: [],
          constraints: [],
        }),
      ],
    },
  },
} as DocumentControllerState

async function openUntitled() {
  renderDialog(untitled)
  await userEvent.click(screen.getByRole("button", { name: "Rename Untitled project" }))
  return screen.getByRole<HTMLInputElement>("textbox", { name: "Project name" })
}

beforeEach(() => {
  renameActiveProject.mockResolvedValue({ ok: true })
})

afterEach(() => {
  cleanup()
  delete window.vibeshapeDesktop
  localStorage.clear()
  vi.restoreAllMocks()
  vi.clearAllMocks()
})

describe("DocumentRenameDialog", () => {
  it("suggests an editable title in the browser language using only project labels and saves on confirmation", async () => {
    saveApiPreferences({
      endpoint: "https://example.test/completions",
      model: "fixture",
      stream: true,
      apiKey: "",
    })
    const language = vi.spyOn(navigator, "languages", "get").mockReturnValue(["ru-RU", "en"])
    const request = vi
      .spyOn(globalThis, "fetch")
      .mockResolvedValue(
        Response.json({ choices: [{ message: { content: "Шарнир" }, finish_reason: "stop" }] }),
      )
    const field = await openUntitled()
    expect(request).not.toHaveBeenCalled()
    await userEvent.click(await screen.findByRole("button", { name: "Suggest a name with AI" }))
    await waitFor(() => expect(field.value).toBe("Шарнир"))
    const payload = JSON.parse(String(request.mock.calls[0]?.[1]?.body))
    expect(payload.messages[0].content).toContain("ru-RU")
    expect(payload.messages[0].content).toContain("Hinge")
    expect(payload.tools).toBeUndefined()
    expect(payload.stream).toBe(false)
    expect(renameActiveProject).not.toHaveBeenCalled()
    await userEvent.type(field, " двери")
    await userEvent.click(screen.getByRole("button", { name: "Rename project" }))
    expect(renameActiveProject).toHaveBeenCalledWith(3, "Шарнир двери")
    language.mockRestore()
  })

  it("uses the desktop system language and ignores a late response after manual input", async () => {
    saveApiPreferences({
      endpoint: "https://example.test/completions",
      model: "fixture",
      stream: false,
      apiKey: "",
    })
    let finish!: (value: Response) => void
    const reply = new Promise<Response>((resolve) => {
      finish = resolve
    })
    const request = vi.spyOn(globalThis, "fetch").mockReturnValue(reply)
    Object.defineProperty(window, "vibeshapeDesktop", {
      configurable: true,
      value: { protocolVersion: 1, systemLanguage: "de-CH" },
    })
    const field = await openUntitled()
    const suggest = await screen.findByRole("button", { name: "Suggest a name with AI" })
    await userEvent.dblClick(suggest)
    expect(suggest.getAttribute("aria-busy")).toBe("true")
    expect(suggest.hasAttribute("disabled")).toBe(true)
    expect(request).toHaveBeenCalledTimes(1)
    expect(String(request.mock.calls[0]?.[1]?.body)).toContain("de-CH")
    await userEvent.clear(field)
    await userEvent.type(field, "My hinge")
    await act(async () =>
      finish(
        Response.json({ choices: [{ message: { content: "Late title" }, finish_reason: "stop" }] }),
      ),
    )
    expect(field.value).toBe("My hinge")
    expect(screen.queryByRole("button", { name: "Suggest a name with AI" })).toBeNull()
    expect(renameActiveProject).not.toHaveBeenCalled()
  })

  it("keeps the previous suggestion on repeats and errors, and protects manual edits during retry", async () => {
    saveApiPreferences({
      endpoint: "https://example.test/completions",
      model: "fixture",
      stream: false,
      apiKey: "",
    })
    const reply = (content = "Door hinge") =>
      Response.json({ choices: [{ message: { content }, finish_reason: "stop" }] })
    const late = Promise.withResolvers<Response>()
    const request = vi
      .spyOn(globalThis, "fetch")
      .mockResolvedValueOnce(reply())
      .mockResolvedValueOnce(reply())
      .mockResolvedValueOnce(new Response(null, { status: 429 }))
      .mockReturnValueOnce(late.promise)
    const field = await openUntitled()
    const save = screen.getByRole<HTMLButtonElement>("button", { name: "Rename project" })
    expect(save.disabled).toBe(true)
    await userEvent.click(await screen.findByRole("button", { name: "Suggest a name with AI" }))
    const again = await screen.findByRole("button", { name: "Suggest again" })
    expect(field.value).toBe("Door hinge")
    await userEvent.click(again)
    expect((await screen.findByRole("alert")).textContent).toContain("suggested the same name")
    expect(request.mock.calls[1]?.[1]?.body).toBe(request.mock.calls[0]?.[1]?.body)
    await userEvent.click(again)
    expect((await screen.findByRole("alert")).textContent).toContain("request or usage limit")
    expect(field.value).toBe("Door hinge")
    expect(save.disabled).toBe(false)
    await userEvent.click(again)
    expect(again.getAttribute("aria-busy")).toBe("true")
    await userEvent.type(field, " assembly")
    expect(request.mock.calls[3]?.[1]?.signal?.aborted).toBe(true)
    await act(async () => late.resolve(reply("Late title")))
    expect(field.value).toBe("Door hinge assembly")
    expect(screen.queryByRole("button", { name: "Suggest again" })).toBeNull()
    expect(renameActiveProject).not.toHaveBeenCalled()
  })

  it.each(["before request", "before accepting response"] as const)(
    "rechecks an externally changed project %s",
    async (when) => {
      saveApiPreferences({
        endpoint: "https://example.test/completions",
        model: "fixture",
        stream: false,
        apiKey: "",
      })
      const request = vi.spyOn(globalThis, "fetch").mockResolvedValue(
        Response.json({
          choices: [{ message: { content: "Old project" }, finish_reason: "stop" }],
        }),
      )
      canSuggestProjectName.mockResolvedValueOnce(true)
      if (when === "before accepting response") canSuggestProjectName.mockResolvedValueOnce(true)
      canSuggestProjectName.mockResolvedValueOnce(false)
      const field = await openUntitled()
      await userEvent.click(await screen.findByRole("button", { name: "Suggest a name with AI" }))
      await waitFor(() =>
        expect(screen.queryByRole("button", { name: "Suggest a name with AI" })).toBeNull(),
      )
      expect(request).toHaveBeenCalledTimes(when === "before request" ? 0 : 1)
      expect(field.value).toBe("Untitled project")
      expect(renameActiveProject).not.toHaveBeenCalled()
    },
  )

  it("offers no generation for a manually named project, including one renamed back to the default", async () => {
    canSuggestProjectName.mockResolvedValueOnce(false)
    await openUntitled()
    await waitFor(() => expect(canSuggestProjectName).toHaveBeenCalled())
    expect(screen.queryByRole("button", { name: "Suggest a name with AI" })).toBeNull()
    cleanup()
    renderDialog()
    await userEvent.click(screen.getByRole("button", { name: "Rename Bracket" }))
    expect(screen.queryByRole("button", { name: "Suggest a name with AI" })).toBeNull()
  })

  it("submits one normalized revisioned rename and locks the form while pending", async () => {
    const user = userEvent.setup()
    let finish: ((result: { ok: true }) => void) | undefined
    renameActiveProject.mockReturnValue(
      new Promise((resolve) => {
        finish = resolve
      }),
    )
    renderDialog()
    const trigger = screen.getByRole("button", { name: "Rename Bracket" })
    expect(trigger.textContent).toBe("")
    await user.click(trigger)
    const input = screen.getByRole("textbox", { name: "Project name" })
    expect((input as HTMLInputElement).value).toBe("Bracket")
    await user.clear(input)
    await user.type(input, "  Calibration bracket  ")
    const submit = screen.getByRole("button", { name: "Rename project" })

    await user.dblClick(submit)

    expect(renameActiveProject).toHaveBeenCalledTimes(1)
    expect(renameActiveProject).toHaveBeenCalledWith(3, "Calibration bracket")
    expect(submit.getAttribute("aria-busy")).toBe("true")
    expect((input as HTMLInputElement).disabled).toBe(true)
    expect((screen.getByRole("button", { name: "Cancel" }) as HTMLButtonElement).disabled).toBe(
      true,
    )
    finish?.({ ok: true })
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Rename project" })).toBeNull())
  })

  it("keeps invalid and unchanged normalized names out of the command path", async () => {
    const user = userEvent.setup()
    renderDialog()
    await user.click(screen.getByRole("button", { name: "Rename Bracket" }))
    const input = screen.getByRole("textbox", { name: "Project name" })
    await user.clear(input)
    await user.tab()
    expect(screen.getByText("Enter a project name using 120 characters or fewer.")).toBeTruthy()
    expect(
      (screen.getByRole("button", { name: "Rename project" }) as HTMLButtonElement).disabled,
    ).toBe(true)

    await user.type(input, " Bracket ")
    await user.tab()
    expect(screen.getByText("Enter a different project name.")).toBeTruthy()
    expect(renameActiveProject).not.toHaveBeenCalled()
  })

  it("preserves the edited name and reports a stale revision", async () => {
    const user = userEvent.setup()
    renameActiveProject.mockResolvedValue({
      ok: false,
      diagnostic: {
        code: "command-rejected",
        message: "stale",
        retryable: true,
        sourceCode: "stale-revision",
      },
    })
    renderDialog()
    await user.click(screen.getByRole("button", { name: "Rename Bracket" }))
    const input = screen.getByRole("textbox", { name: "Project name" })
    await user.clear(input)
    await user.type(input, "Updated bracket")
    await user.click(screen.getByRole("button", { name: "Rename project" }))

    expect((await screen.findByRole("alert")).textContent).toContain(
      "The project changed while its name was being edited.",
    )
    expect((input as HTMLInputElement).value).toBe("Updated bracket")
    expect(screen.getByRole("dialog", { name: "Rename project" })).toBeTruthy()
  })

  it("disables rename when the current document is read-only", () => {
    renderDialog({
      ...controller,
      report: controller.report ? { ...controller.report, mode: "read-only" } : null,
    })

    expect(
      (screen.getByRole("button", { name: "Rename Bracket" }) as HTMLButtonElement).disabled,
    ).toBe(true)
  })
})
