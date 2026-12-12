import "../../../../../tests/unit/support/dom"
import { afterEach, beforeAll, beforeEach, expect, it } from "bun:test"
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import {
  type FeatureRecord,
  featureIdSchema,
  type SketchRecord,
  sketchRecordSchema,
} from "@vibeshape/domain"
import { I18nProvider } from "@vibeshape/i18n/provider"
import { vi } from "../../../../../tests/unit/support/bun-test"
import { i18n } from "../../i18n"
import messages from "../../i18n/messages/en.json"
import { FdmForm } from "./fdm-form"
import type { FdmToolKind } from "./fdm-form-fields"
import { fdmFormFeature, fdmFormValues, parseFdmForm } from "./fdm-form-model"

const id = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f8100")
const mode = { kind: "create" as const, createFeatureId: () => id, featureLabel: "Coupon" }
const units = { length: "mm", angle: "deg" } as const
beforeAll(() => {
  HTMLElement.prototype.scrollIntoView = vi.fn()
})
beforeEach(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
})
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})
function setup(
  onSave = vi.fn(async (_revision: number, _feature: FeatureRecord) => ({ ok: true as const })),
  kind: FdmToolKind = "calibration-coupon",
  sketches: readonly SketchRecord[] = [],
) {
  const onSaved = vi.fn(),
    onPreviewChange = vi.fn(),
    onKindChange = vi.fn()
  render(
    <I18nProvider i18n={i18n} initialLocale="en">
      <FdmForm
        kind={kind}
        onKindChange={onKindChange}
        mode={mode}
        baseRevision={3}
        variables={[]}
        options={[]}
        sketches={sketches}
        frameOptions={{ planes: [], axes: [] }}
        onCancel={vi.fn()}
        onSave={onSave}
        onSaved={onSaved}
        onPreviewChange={onPreviewChange}
        previewStatus="ready"
      />
    </I18nProvider>,
  )
  return { onSave, onSaved, onPreviewChange, onKindChange }
}
it("previews and saves editable coupon parameters with a stable feature identity", async () => {
  const f = setup()
  fireEvent.change(screen.getByRole("combobox", { name: "First hole diameter" }), {
    target: { value: "4 mm" },
  })
  await waitFor(() =>
    expect(f.onPreviewChange).toHaveBeenCalledWith(
      expect.objectContaining({
        id,
        parameters: expect.objectContaining({
          diameterStart: expect.objectContaining({ value: 4 }),
        }),
      }),
    ),
  )
  await userEvent.click(screen.getByRole("button", { name: "Create" }))
  await waitFor(() => expect(f.onSave).toHaveBeenCalledTimes(1))
  const parameters = f.onSave.mock.calls[0]?.[1]
  expect(parameters?.id).toBe(id)
  expect(parameters?.parameters).toMatchObject({
    kind: "calibration-coupon",
    holeCount: 5,
    diameterStart: { value: 4 },
  })
  expect(f.onSaved).toHaveBeenCalledTimes(1)
})
it("prevents overlapping holes and recovers after a rejected save", async () => {
  const onSave = vi.fn(async (_revision: number, _feature: FeatureRecord) => {
    throw new Error("offline")
  })
  const f = setup(onSave)
  fireEvent.change(screen.getByRole("combobox", { name: "Center spacing" }), {
    target: { value: "1 mm" },
  })
  expect((screen.getByRole("button", { name: "Create" }) as HTMLButtonElement).disabled).toBe(true)
  fireEvent.change(screen.getByRole("combobox", { name: "Center spacing" }), {
    target: { value: "8 mm" },
  })
  await userEvent.click(screen.getByRole("button", { name: "Create" }))
  await waitFor(() => expect(screen.getByText(messages.app.fdm.saveFailed)).toBeTruthy())
  expect(f.onSaved).not.toHaveBeenCalled()
  expect((screen.getByRole("button", { name: "Create" }) as HTMLButtonElement).disabled).toBe(false)
})
it("restores the coupon feature with its authored dimensions", () => {
  const parsed = parseFdmForm(
    "calibration-coupon",
    fdmFormValues("calibration-coupon", mode),
    [],
    [],
    [],
    units,
    messages.app.fdm,
  )
  if (!parsed.ok) throw new Error("Invalid fixture")
  const feature = fdmFormFeature(mode, id, parsed)
  expect(fdmFormValues("calibration-coupon", { kind: "edit", feature }).fields).toMatchObject({
    diameterStart: "3 mm",
    diameterStep: "0.1 mm",
    holeCount: "5",
  })
})

it("prompts for an empty target only after interaction", async () => {
  const f = setup(undefined, "corner-relief")
  const target = screen.getByRole("combobox", { name: messages.app.fdm.target })
  expect(screen.queryByRole("alert")).toBeNull()
  expect(target.getAttribute("aria-required")).toBe("true")
  target.focus()
  await userEvent.tab()
  await waitFor(() => expect(target.getAttribute("aria-invalid")).toBe("true"))
  const error = document.getElementById(target.getAttribute("aria-describedby") ?? "")
  expect(error?.getAttribute("role")).toBe("alert")
  expect(error?.textContent).toBe(messages.app.fdm.chooseTarget)
  expect(f.onSave).not.toHaveBeenCalled()
})

it("limits wall extension to Web and clears the incompatible setting when choosing Rib", async () => {
  setup(undefined, "web")
  await userEvent.click(screen.getByRole("checkbox", { name: "Extend lines to cavity walls" }))
  await userEvent.click(screen.getByRole("radio", { name: "Rib / gusset" }))
  expect(screen.queryByRole("checkbox", { name: "Extend lines to cavity walls" })).toBeNull()
  await userEvent.click(screen.getByRole("radio", { name: /^Web$/ }))
  expect(
    (screen.getByRole("checkbox", { name: "Extend lines to cavity walls" }) as HTMLInputElement)
      .checked,
  ).toBe(false)
})

it("clears a saved sketch and its selected lines before choosing it again", async () => {
  const pointA = "0195b5ac-b220-7a2c-8c33-67a36a7f8102"
  const pointB = "0195b5ac-b220-7a2c-8c33-67a36a7f8103"
  const lineId = "0195b5ac-b220-7a2c-8c33-67a36a7f8104"
  const sketch = sketchRecordSchema.parse({
    schemaVersion: 0,
    id: "0195b5ac-b220-7a2c-8c33-67a36a7f8101",
    label: "Web profile",
    plane: "xy",
    entities: [
      { schemaVersion: 0, id: pointA, type: "point", x: 0, y: 0, construction: false },
      { schemaVersion: 0, id: pointB, type: "point", x: 10, y: 0, construction: false },
      {
        schemaVersion: 0,
        id: lineId,
        type: "line",
        startPointId: pointA,
        endPointId: pointB,
        construction: false,
      },
    ],
    constraints: [],
  })
  const user = userEvent.setup()
  const emptySketch = sketchRecordSchema.parse({
    ...sketch,
    label: "Empty sketch",
    id: "0195b5ac-b220-7a2c-8c33-67a36a7f8106",
    entities: [],
  })
  const f = setup(undefined, "web", [sketch, emptySketch])
  expect(screen.queryByRole("alert")).toBeNull()
  const guidance = screen.getByRole("status")
  expect(guidance.textContent).toBe("")
  const picker = screen.getByRole("combobox", { name: "Saved sketch" })
  await user.click(picker)
  await user.click(screen.getByRole("option", { name: "Empty sketch" }))
  expect(screen.getByText(messages.app.fdm.noLines)).toBe(guidance)
  await user.click(picker)
  await user.click(screen.getByRole("option", { name: "Web profile" }))
  const line = screen.getByRole("checkbox", { name: "Line 1" }) as HTMLInputElement
  const group = screen.getByRole("group", {
    name: messages.app.fdm.lines,
    description: messages.app.fdm.chooseLines,
  })
  expect(group.contains(line)).toBe(true)
  expect(screen.getByText(messages.app.fdm.chooseLines)).toBe(guidance)
  await user.click(line)
  expect(screen.queryByText(messages.app.fdm.chooseLines)).toBeNull()
  expect(screen.getByRole("status")).toBe(guidance)
  expect(guidance.textContent).toBe("")
  expect(group.hasAttribute("aria-describedby")).toBe(false)
  expect(line.checked).toBe(true)
  await user.click(picker)
  await user.click(screen.getByRole("option", { name: messages.app.fdm.chooseSketch }))
  expect(picker.textContent).toBe(messages.app.fdm.chooseSketch)
  expect(screen.queryByRole("checkbox", { name: "Line 1" })).toBeNull()
  expect(screen.queryByText(`Unavailable line: ${lineId}`)).toBeNull()
  await user.click(picker)
  expect(
    screen
      .getByRole("option", { name: messages.app.fdm.chooseSketch })
      .getAttribute("aria-current"),
  ).toBe("true")
  await user.click(screen.getByRole("option", { name: "Web profile" }))
  expect((screen.getByRole("checkbox", { name: "Line 1" }) as HTMLInputElement).checked).toBe(false)
  expect(f.onSave).not.toHaveBeenCalled()
})

it("pairs all twelve FDM tool choices with distinct decorative artwork", async () => {
  setup()
  await userEvent.click(screen.getByRole("combobox", { name: messages.app.fdm.kind }))
  await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(12))
  const options = screen.getAllByRole("option")
  const ids = options.map((option) =>
    option.querySelector("svg[data-icon]")?.getAttribute("data-icon"),
  )
  expect(new Set(ids).size).toBe(12)
  expect(ids).toContain("fdm-insert-pocket")
  expect(ids).toContain("fdm-membrane")
  for (const option of options)
    expect(option.querySelector("svg[data-icon]")?.getAttribute("aria-hidden")).toBe("true")
})

it("keeps flat-cut workflow guidance in the tool help", async () => {
  setup()
  const help = screen.getByRole("button", { name: "Help for Tool" })
  expect(screen.queryByRole("dialog", { name: "Tool" })).toBeNull()
  await userEvent.click(help)
  expect(screen.getByRole("dialog", { name: "Tool" }).textContent).toContain(
    "Use Split on the selected part and retain the desired output.",
  )
  await userEvent.keyboard("{Escape}")
  expect(document.activeElement).toBe(help)
  expect(screen.getByRole("form", { name: "FDM tools" })).toBeTruthy()
})
