import type { ParsedHotkey } from "@tanstack/hotkeys"
import { matchesKeyboardEvent, parseHotkey } from "@tanstack/hotkeys"
import { type RefObject, useEffect, useRef } from "react"
import {
  type EditorCommandShortcut,
  editorCommandIds,
  type ResolvedEditorCommand,
} from "./editor-command"
import { hasTextInputTarget } from "./editor-text-input"

const parsedShortcuts = new WeakMap<EditorCommandShortcut, readonly ParsedHotkey[]>()
const paletteShortcut: EditorCommandShortcut = { key: "k", modifiers: ["mod"] }
const contextShortcut: EditorCommandShortcut = { key: "s" }

function getParsedShortcuts(shortcut: EditorCommandShortcut) {
  const cached = parsedShortcuts.get(shortcut)
  if (cached) return cached

  const modifiers = new Set(shortcut.modifiers ?? [])
  const prefixes = [
    ...(modifiers.has("alt") ? ["Alt"] : []),
    ...(modifiers.has("shift") ? ["Shift"] : []),
  ]
  const modPrefixes = modifiers.has("mod") ? [["Control"], ["Meta"]] : [[]]
  const compiled = modPrefixes.map((modPrefix) =>
    parseHotkey([...modPrefix, ...prefixes, shortcut.key].join("+")),
  )
  parsedShortcuts.set(shortcut, compiled)
  return compiled
}

export function matchesEditorShortcut(event: KeyboardEvent, shortcut: EditorCommandShortcut) {
  // Some layouts produce a digit with Shift. Keep that binding distinct from the plain digit.
  if (/^[0-9]$/.test(shortcut.key) && event.shiftKey !== !!shortcut.modifiers?.includes("shift"))
    return false
  return getParsedShortcuts(shortcut).some(
    (parsed) =>
      matchesKeyboardEvent(event, parsed, "windows") || matchesKeyboardEvent(event, parsed, "mac"),
  )
}

export function isPaletteShortcut(event: KeyboardEvent) {
  return matchesEditorShortcut(event, paletteShortcut)
}

function hasTypeaheadTarget(event: KeyboardEvent) {
  return (
    event.target instanceof Element &&
    event.target.closest('[role="menu"], [role="listbox"], [role="combobox"]') !== null
  )
}

function isContextShortcut(event: KeyboardEvent) {
  return matchesEditorShortcut(event, contextShortcut) && !hasTypeaheadTarget(event)
}

function shouldIgnoreEditorShortcut(event: KeyboardEvent) {
  return event.defaultPrevented || event.isComposing || event.repeat
}

function isInsideModal(event: KeyboardEvent) {
  return (
    event.target instanceof Element &&
    event.target.closest(
      '[role="alertdialog"], [role="dialog"][aria-modal="true"], [data-slot="dialog-content"]',
    ) !== null
  )
}

function matchingEditorCommand(event: KeyboardEvent, commands: readonly ResolvedEditorCommand[]) {
  const matches = commands.filter(
    ({ descriptor, eligibility }) =>
      eligibility.enabled &&
      descriptor.shortcut !== undefined &&
      matchesEditorShortcut(event, descriptor.shortcut),
  )
  return matches.length === 1 ? matches[0] : undefined
}

function canInvokeFromTarget(event: KeyboardEvent, command: ResolvedEditorCommand) {
  return (
    !hasTextInputTarget(event.target) ||
    command.descriptor.shortcut?.key === "Escape" ||
    (command.descriptor.id === editorCommandIds.openShortcutHelp && event.key === "F1")
  )
}

function consumeContextShortcut({
  available,
  onPaletteOpenChange,
  event,
  open,
  onOpenChange,
}: {
  available: boolean
  onPaletteOpenChange: (open: boolean) => void
  event: KeyboardEvent
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  if (hasTextInputTarget(event.target)) return false
  if (!(open && event.key === "Escape") && !isContextShortcut(event)) return false
  event.preventDefault()
  if (open || available) onOpenChange(!open)
  else onPaletteOpenChange(true)
  return true
}

function invokeMatchingEditorCommand(
  event: KeyboardEvent,
  commands: readonly ResolvedEditorCommand[],
) {
  const command = matchingEditorCommand(event, commands)
  if (!command || hasTypeaheadTarget(event) || !canInvokeFromTarget(event, command)) return
  event.preventDefault()
  command.invoke()
}

function isSpaceKey(event: KeyboardEvent) {
  return event.code === "Space" || event.key === " "
}

function hasNativeSpaceTarget(event: KeyboardEvent) {
  return (
    hasTextInputTarget(event.target) ||
    (event.target instanceof Element &&
      event.target.closest(
        'button, a[href], [role="button"], [role="combobox"], [role="menuitem"], [role="checkbox"], [role="switch"], [role="tab"]',
      ) !== null)
  )
}

function hasShortcutModifier(event: KeyboardEvent) {
  return event.altKey || event.ctrlKey || event.metaKey || event.shiftKey
}

function useSketchNavigationHold(
  commands: RefObject<readonly ResolvedEditorCommand[]>,
  enabled: boolean,
  onHoldStart: RefObject<(() => void) | undefined>,
) {
  useEffect(() => {
    if (!enabled) return
    let held = false
    const release = () => {
      if (!held) return
      held = false
      const editing = commands.current.find(
        ({ descriptor }) => descriptor.id === editorCommandIds.sketchOrbitView,
      )
      if (editing?.eligibility.enabled) editing.invoke()
    }
    const beginNavigation = (event: KeyboardEvent) => {
      const navigation = commands.current.find(
        ({ descriptor }) => descriptor.id === editorCommandIds.sketchNavigateView,
      )
      if (!navigation?.eligibility.enabled || navigation.active) return
      event.preventDefault()
      held = true
      navigation.invoke()
      onHoldStart.current?.()
    }
    const keyDown = (event: KeyboardEvent) => {
      if (!isSpaceKey(event)) return
      if (held) {
        event.preventDefault()
        return
      }
      if (
        shouldIgnoreEditorShortcut(event) ||
        hasNativeSpaceTarget(event) ||
        isInsideModal(event) ||
        hasShortcutModifier(event)
      )
        return
      beginNavigation(event)
    }
    const keyUp = (event: KeyboardEvent) => {
      if (!held || !isSpaceKey(event)) return
      event.preventDefault()
      release()
    }
    const visibilityChange = () => {
      if (document.hidden) release()
    }
    document.addEventListener("keydown", keyDown)
    document.addEventListener("keyup", keyUp)
    document.addEventListener("visibilitychange", visibilityChange)
    window.addEventListener("blur", release)
    return () => {
      document.removeEventListener("keydown", keyDown)
      document.removeEventListener("keyup", keyUp)
      document.removeEventListener("visibilitychange", visibilityChange)
      window.removeEventListener("blur", release)
      release()
    }
  }, [commands, enabled, onHoldStart])
}

export function useEditorCommandShortcuts({
  commands,
  paletteOpen,
  sketchShortcutToolbarAvailable,
  sketchShortcutToolbarOpen,
  onPaletteOpenChange,
  onSketchShortcutToolbarOpenChange,
  onSketchNavigationHoldStart,
}: {
  commands: readonly ResolvedEditorCommand[]
  paletteOpen: boolean
  sketchShortcutToolbarAvailable: boolean
  sketchShortcutToolbarOpen: boolean
  onPaletteOpenChange: (open: boolean) => void
  onSketchShortcutToolbarOpenChange: (open: boolean) => void
  onSketchNavigationHoldStart?: () => void
}) {
  const commandsRef = useRef(commands)
  commandsRef.current = commands
  const onHoldStartRef = useRef(onSketchNavigationHoldStart)
  onHoldStartRef.current = onSketchNavigationHoldStart
  const navigationAvailable = commands.some(
    ({ descriptor, eligibility }) =>
      descriptor.id === editorCommandIds.sketchNavigateView && eligibility.enabled,
  )
  useSketchNavigationHold(
    commandsRef,
    navigationAvailable && !paletteOpen && !sketchShortcutToolbarOpen,
    onHoldStartRef,
  )

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      // Space has press/release ownership in the navigation hold, including native-control exclusions.
      if (isSpaceKey(event)) return
      if (shouldIgnoreEditorShortcut(event) || isInsideModal(event)) return
      if (isPaletteShortcut(event)) {
        event.preventDefault()
        if (sketchShortcutToolbarOpen) onSketchShortcutToolbarOpenChange(false)
        onPaletteOpenChange(!paletteOpen)
        return
      }
      if (paletteOpen) return
      if (
        consumeContextShortcut({
          available: sketchShortcutToolbarAvailable,
          onPaletteOpenChange,
          event,
          open: sketchShortcutToolbarOpen,
          onOpenChange: onSketchShortcutToolbarOpenChange,
        })
      )
        return
      invokeMatchingEditorCommand(event, commandsRef.current)
    }

    document.addEventListener("keydown", handleKeyDown)
    return () => document.removeEventListener("keydown", handleKeyDown)
  }, [
    onPaletteOpenChange,
    onSketchShortcutToolbarOpenChange,
    paletteOpen,
    sketchShortcutToolbarAvailable,
    sketchShortcutToolbarOpen,
  ])
}
