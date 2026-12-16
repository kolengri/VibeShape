import { describe, expect, it } from "bun:test"
import { editorCommandEnabled, editorCommandIds } from "./editor-command"
import {
  captureEditorShortcut,
  customizableEditorCommands,
  editorShortcutConflict,
  shortcutOverridesSchema,
  withEditorShortcuts,
} from "./editor-shortcut-preferences"

describe("editor shortcut bindings", () => {
  it("normalizes the cross-platform modifier and reserves shell gestures", () => {
    const event = (key: string, metaKey = false) => ({ key, metaKey }) as KeyboardEvent
    expect(captureEditorShortcut(event("J"))).toEqual({ key: "j" })
    expect(captureEditorShortcut(event("B", true))).toEqual({ key: "b", modifiers: ["mod"] })
    for (const key of ["s", "F2", "F5", "Escape", " ", "Tab"]) {
      expect(captureEditorShortcut(event(key))).toBeNull()
    }
    expect(captureEditorShortcut(event("k", true))).toBeNull()
    expect(captureEditorShortcut({ ...event("Ø"), code: "KeyO", altKey: true })).toEqual({
      key: "o",
      modifiers: ["alt"],
    })
    expect(captureEditorShortcut({ ...event("!"), code: "Digit1", shiftKey: true })).toEqual({
      key: "1",
      modifiers: ["shift"],
    })
  })

  it("uses the registered command action and preserves independent default bindings", () => {
    const descriptor = customizableEditorCommands.find(
      ({ id }) => id === editorCommandIds.openShortcutHelp,
    )
    if (!descriptor) throw new Error("Shortcut help command is missing.")
    const command = {
      descriptor,
      active: undefined,
      eligibility: editorCommandEnabled(),
      invoke: () => "help opened",
      toolbarVisible: false,
    }
    const override = { [descriptor.id]: { key: "j" } }
    const [bound] = withEditorShortcuts([command], override)
    expect(bound?.descriptor.shortcut).toEqual({ key: "j" })
    expect(bound?.invoke()).toBe("help opened")
    expect(
      withEditorShortcuts([command], { [descriptor.id]: null })[0]?.descriptor.shortcut,
    ).toBeUndefined()
    expect(command.descriptor.shortcut).toEqual({ key: "F1" })
  })

  it("detects conflicts across inactive commands and rejects conflicting saved state", () => {
    const id = editorCommandIds.openShortcutHelp
    expect(editorShortcutConflict(id, { key: "e" }, {})?.id).toBe(editorCommandIds.createExtrusion)
    expect(shortcutOverridesSchema.parse({ [id]: { key: "e" } })).toEqual({})
    expect(shortcutOverridesSchema.parse({ [id]: { key: "j" }, unknown: { key: "t" } })).toEqual({
      [id]: { key: "j" },
    })
    const undo = { key: "j" }
    expect(
      shortcutOverridesSchema.parse({
        [editorCommandIds.documentUndo]: undo,
        [editorCommandIds.sketchUndo]: undo,
      }),
    ).toEqual({
      [editorCommandIds.documentUndo]: undo,
      [editorCommandIds.sketchUndo]: undo,
    })
  })
})
