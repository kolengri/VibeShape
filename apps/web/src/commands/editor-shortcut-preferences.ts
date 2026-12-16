import { z } from "zod"
import { builtInEditorCommandDescriptors } from "./built-in-editor-commands"
import type { EditorCommandShortcut, ResolvedEditorCommand } from "./editor-command"

const shortcutSchema = z
  .strictObject({
    key: z.string().regex(/^(?:[a-z0-9]|F(?:[1-9]|1[0-2]))$/),
    modifiers: z
      .array(z.enum(["mod", "alt", "shift"]))
      .max(3)
      .optional(),
  })
  .transform(
    ({ key, modifiers }): EditorCommandShortcut =>
      modifiers?.length ? { key, modifiers: [...new Set(modifiers)] } : { key },
  )

type ShortcutOverrides = Readonly<Record<string, EditorCommandShortcut | null>>

const reservedKeys = new Set(["F2", "F3", "F5", "F6", "F7", "F10", "F11", "F12"])
const reservedShortcuts = new Set([
  "s",
  "mod+d",
  "mod+f",
  "mod+g",
  "mod+h",
  "mod+j",
  "mod+k",
  "mod+l",
  "mod+n",
  "mod+o",
  "mod+p",
  "mod+r",
  "mod+s",
  "mod+t",
  "mod+u",
  "mod+w",
  "mod+shift+i",
  "mod+shift+n",
  "mod+shift+t",
  "alt+F4",
])

function shortcutIdentity(shortcut?: EditorCommandShortcut | null) {
  return shortcut ? [...[...new Set(shortcut.modifiers)].sort(), shortcut.key].join("+") : null
}

export const customizableEditorCommands = builtInEditorCommandDescriptors.filter(
  ({ shortcut }) => shortcut?.key !== "Escape" && shortcut?.key !== "Space",
)

export function captureEditorShortcut(event: KeyboardEvent): EditorCommandShortcut | null {
  const normalizedKey = event.key.length === 1 ? event.key.toLowerCase() : event.key
  // Match the dispatcher's physical fallback for Option+letter and Shift+digit.
  const fallbackKey = /^(?:Key|Digit)([A-Z0-9])$/.exec(event.code)?.[1]?.toLowerCase()
  const key =
    (event.altKey || event.shiftKey) && !/^[a-z0-9]$/.test(normalizedKey)
      ? (fallbackKey ?? normalizedKey)
      : normalizedKey
  const modifiers = [
    ...(event.ctrlKey || event.metaKey ? (["mod"] as const) : []),
    ...(event.altKey ? (["alt"] as const) : []),
    ...(event.shiftKey ? (["shift"] as const) : []),
  ]
  const parsed = shortcutSchema.safeParse({ key, modifiers })
  return parsed.success && isAllowedShortcut(parsed.data) ? parsed.data : null
}

function isAllowedShortcut(shortcut: EditorCommandShortcut) {
  // Keep platform shortcuts and structural editor actions available.
  return !reservedKeys.has(shortcut.key) && !reservedShortcuts.has(shortcutIdentity(shortcut) ?? "")
}

export function effectiveEditorShortcut(
  command: (typeof customizableEditorCommands)[number],
  overrides: ShortcutOverrides,
) {
  return overrides[command.id] === undefined
    ? command.shortcut
    : (overrides[command.id] ?? undefined)
}

export function effectiveBuiltInEditorShortcut(id: string, overrides: ShortcutOverrides) {
  const descriptor = customizableEditorCommands.find((item) => item.id === id)
  return descriptor ? effectiveEditorShortcut(descriptor, overrides) : undefined
}

export function editorShortcutConflict(
  id: string,
  shortcut: EditorCommandShortcut | null | undefined,
  overrides: ShortcutOverrides,
) {
  const identity = shortcutIdentity(shortcut)
  if (identity === null) return undefined
  const command = customizableEditorCommands.find((item) => item.id === id)
  const defaultIdentity = shortcutIdentity(command?.shortcut)
  return customizableEditorCommands.find((other) => {
    if (other.id === id) return false
    const effective = effectiveEditorShortcut(other, overrides)
    if (shortcutIdentity(effective) !== identity) return false
    // Document and sketch Undo/Redo share defaults and have mutually exclusive eligibility.
    return defaultIdentity === null || shortcutIdentity(other.shortcut) !== defaultIdentity
  })
}

export const shortcutOverridesSchema = z
  .record(z.string(), shortcutSchema.nullable())
  .transform((overrides): ShortcutOverrides => {
    const recognized = Object.fromEntries(
      customizableEditorCommands.flatMap(({ id }) => {
        const value = overrides[id]
        return value === null || (value && isAllowedShortcut(value)) ? [[id, value]] : []
      }),
    )
    // If stored data contains collisions, fall back atomically so restoring a default
    // cannot introduce a second collision with a different override.
    const hasConflicts = customizableEditorCommands.some(({ id, shortcut }) =>
      editorShortcutConflict(
        id,
        recognized[id] === undefined ? shortcut : recognized[id],
        recognized,
      ),
    )
    return hasConflicts ? {} : recognized
  })

export function withEditorShortcuts(
  commands: readonly ResolvedEditorCommand[],
  overrides: ShortcutOverrides,
): readonly ResolvedEditorCommand[] {
  return commands.map((command) => {
    const override = overrides[command.descriptor.id]
    if (override === undefined) return command
    const { shortcut: _default, ...descriptor } = command.descriptor
    return { ...command, descriptor: override ? { ...descriptor, shortcut: override } : descriptor }
  })
}
