import { useTranslations } from "@vibeshape/i18n"
import { Button } from "@vibeshape/ui/components/button"
import { Input } from "@vibeshape/ui/components/input"
import { Label } from "@vibeshape/ui/components/label"
import { SelectField, SelectOption } from "@vibeshape/ui/components/select-field"
import { type KeyboardEvent, useState } from "react"
import type { EditorCommandShortcut } from "../commands/editor-command"
import {
  editorCommandShortcutLabel,
  useEditorCommandCopy,
} from "../commands/editor-command-presentation"
import {
  captureEditorShortcut,
  customizableEditorCommands,
  editorShortcutConflict,
  effectiveEditorShortcut,
} from "../commands/editor-shortcut-preferences"
import { useViewerPreferences } from "../shell/viewer-preferences"

export function ShortcutSettings() {
  const t = useTranslations("app.settings.controls")
  const copy = useEditorCommandCopy()
  const overrides = useViewerPreferences((state) => state.shortcutOverrides)
  const setOverrides = useViewerPreferences((state) => state.actions.setShortcutOverrides)
  const [selectedId, setSelectedId] = useState<string | undefined>(
    customizableEditorCommands[0]?.id,
  )
  const [error, setError] = useState("")
  const command = customizableEditorCommands.find(({ id }) => id === selectedId)
  if (!command) return null
  const active = effectiveEditorShortcut(command, overrides)
  const commands = customizableEditorCommands
    .map((descriptor) => ({ id: descriptor.id, title: copy.label(descriptor) }))
    .sort((left, right) => left.title.localeCompare(right.title))

  function changeBinding(id: string, shortcut: EditorCommandShortcut | null | undefined) {
    const conflict = editorShortcutConflict(
      id,
      shortcut === undefined ? command?.shortcut : shortcut,
      overrides,
    )
    if (conflict) {
      setError(t("shortcutConflict", { command: copy.label(conflict) }))
      return
    }
    const next = { ...overrides }
    if (shortcut === undefined) delete next[id]
    else next[id] = shortcut
    setOverrides(next)
    setError("")
  }

  function capture(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Tab" || event.key === "Escape" || event.nativeEvent.isComposing) return
    if (["Shift", "Control", "Meta", "Alt"].includes(event.key)) return
    event.preventDefault()
    if (!command || event.repeat) return
    const shortcut = captureEditorShortcut(event.nativeEvent)
    if (shortcut) changeBinding(command.id, shortcut)
    else setError(t("unsupportedShortcut"))
  }

  return (
    <section className="grid gap-3 border-t pt-3" aria-labelledby="shortcut-settings">
      <h3 id="shortcut-settings" className="font-medium">
        {t("shortcuts")}
      </h3>
      <SelectField
        label={t("command")}
        value={command.id}
        onValueChange={(id) => {
          setSelectedId(id)
          setError("")
        }}
      >
        {commands.map(({ id, title }) => (
          <SelectOption key={id} value={id}>
            {title}
          </SelectOption>
        ))}
      </SelectField>
      <div className="grid gap-1">
        <Label htmlFor="command-shortcut">{t("shortcut")}</Label>
        <Input
          id="command-shortcut"
          value={active ? editorCommandShortcutLabel(active) : t("unassignedShortcut")}
          aria-describedby="command-shortcut-help"
          aria-invalid={Boolean(error)}
          onKeyDown={capture}
          readOnly
        />
        <p id="command-shortcut-help" className="text-xs text-muted-foreground">
          {t("shortcutHelp")}
        </p>
        {error && (
          <p className="text-xs text-destructive" role="alert">
            {error}
          </p>
        )}
      </div>
      <div className="flex flex-wrap gap-2">
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={!active}
          onClick={() => changeBinding(command.id, null)}
        >
          {t("clearShortcut")}
        </Button>
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={overrides[command.id] === undefined}
          onClick={() => changeBinding(command.id, undefined)}
        >
          {t("resetShortcut")}
        </Button>
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={!Object.keys(overrides).length}
          onClick={() => {
            setOverrides({})
            setError("")
          }}
        >
          {t("resetAllShortcuts")}
        </Button>
      </div>
    </section>
  )
}
