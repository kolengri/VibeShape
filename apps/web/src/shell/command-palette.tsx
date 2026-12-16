import { useTranslations } from "@vibeshape/i18n"
import {
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
  defaultCommandFilter,
} from "@vibeshape/ui/components/command"
import { type RefObject, useCallback, useRef, useState } from "react"
import { z } from "zod"
import {
  type EditorCommandGroup,
  type EditorCommandId,
  editorCommandIds,
  type ResolvedEditorCommand,
} from "../commands/editor-command"
import {
  EditorCommandIconView,
  editorCommandShortcutLabel,
  useEditorCommandCopy,
} from "../commands/editor-command-presentation"
import { isPaletteShortcut } from "../commands/editor-command-shortcuts"

const recentStorageKey = "vibeshape.editor-command-recents.v1"
const recentCommandIdsSchema = z.array(z.string().catch("")).max(100)
const knownCommandIds = new Map<string, EditorCommandId>(
  Object.values(editorCommandIds).map((id) => [id, id]),
)

const groupOrder: readonly EditorCommandGroup[] = ["workspace", "modeling", "sketch", "history"]

export function useCommandPaletteFocus(onOpenChange: (open: boolean) => void) {
  const returnFocusRef = useRef<HTMLElement | null>(null)
  const setOpen = useCallback(
    (open: boolean, returnFocusTarget?: HTMLElement) => {
      if (open) {
        returnFocusRef.current =
          returnFocusTarget ??
          (document.activeElement instanceof HTMLElement ? document.activeElement : null)
      }
      onOpenChange(open)
    },
    [onOpenChange],
  )
  return { returnFocusRef, setOpen }
}

function readRecentCommandIds(): readonly EditorCommandId[] {
  try {
    const source = localStorage.getItem(recentStorageKey)
    if (!source) return []
    const parsed = recentCommandIdsSchema.safeParse(JSON.parse(source))
    if (!parsed.success) return []
    const known = parsed.data.flatMap((value) => {
      const id = knownCommandIds.get(value)
      return id ? [id] : []
    })
    return [...new Set(known)].slice(0, 6)
  } catch {
    return []
  }
}

function writeRecentCommandIds(commandIds: readonly EditorCommandId[]) {
  try {
    localStorage.setItem(recentStorageKey, JSON.stringify(commandIds))
  } catch {
    // Command execution must not depend on preference storage.
  }
}

function sortByRecent(
  commands: readonly ResolvedEditorCommand[],
  recentCommandIds: readonly EditorCommandId[],
) {
  const recentRank = new Map(recentCommandIds.map((id, index) => [id, index]))
  return commands
    .map((command, index) => ({ command, index }))
    .sort((first, second) => {
      const firstRank = recentRank.get(first.command.descriptor.id) ?? Number.MAX_SAFE_INTEGER
      const secondRank = recentRank.get(second.command.descriptor.id) ?? Number.MAX_SAFE_INTEGER
      return firstRank - secondRank || first.index - second.index
    })
    .map(({ command }) => command)
}

function searchTerm(value: string) {
  return value
    .trim()
    .toLowerCase()
    .replace(/[-\s]+/g, " ")
}

function PaletteCommand({
  command,
  keywords,
  label,
  onInvoke,
  reason,
}: {
  command: ResolvedEditorCommand
  keywords: string[]
  label: string
  onInvoke: (command: ResolvedEditorCommand) => void
  reason: string | null
}) {
  return (
    <CommandItem
      disabled={!command.eligibility.enabled}
      keywords={[label, ...keywords, reason ?? ""]}
      value={command.descriptor.id}
      onSelect={() => onInvoke(command)}
    >
      <EditorCommandIconView icon={command.descriptor.icon} />
      <span className="min-w-0 flex-1">
        <span className="block truncate">{label}</span>
        {reason ? (
          <span className="block whitespace-normal text-xs text-muted-foreground">{reason}</span>
        ) : null}
      </span>
      {command.descriptor.shortcut ? (
        <CommandShortcut>{editorCommandShortcutLabel(command.descriptor.shortcut)}</CommandShortcut>
      ) : null}
    </CommandItem>
  )
}

export function EditorCommandPalette({
  commands,
  open,
  onOpenChange,
  returnFocusRef,
}: {
  commands: readonly ResolvedEditorCommand[]
  open: boolean
  onOpenChange: (open: boolean) => void
  returnFocusRef: RefObject<HTMLElement | null>
}) {
  const t = useTranslations("app.commands.palette")
  const copy = useEditorCommandCopy()
  const launchedCommand = useRef<EditorCommandId | null>(null)
  const [recentCommandIds, setRecentCommandIds] =
    useState<readonly EditorCommandId[]>(readRecentCommandIds)
  const sortedCommands = open ? sortByRecent(commands, recentCommandIds) : []
  const labels = new Set<string>()
  const aliases = new Map<string, Set<string>>()
  const items = sortedCommands.map((command) => {
    const label = copy.label(command.descriptor)
    const keywords = copy.keywords(command.descriptor.labelKey)
    labels.add(searchTerm(label))
    for (const keyword of keywords) {
      const term = searchTerm(keyword)
      const matches = aliases.get(term) ?? new Set<string>()
      matches.add(command.descriptor.id)
      aliases.set(term, matches)
    }
    return { command, label, keywords }
  })
  const invoke = (command: ResolvedEditorCommand) => {
    if (!command.eligibility.enabled) return
    const nextRecent = [
      command.descriptor.id,
      ...recentCommandIds.filter((id) => id !== command.descriptor.id),
    ].slice(0, 6)
    setRecentCommandIds(nextRecent)
    writeRecentCommandIds(nextRecent)
    launchedCommand.current = command.descriptor.id
    onOpenChange(false)
    command.invoke()
  }

  return (
    <CommandDialog
      filter={(id, query, keywords) => {
        const term = searchTerm(query)
        if (labels.has(term)) return searchTerm(keywords?.[0] ?? "") === term ? 1 : 0
        const matches = aliases.get(term)
        if (matches) return matches.has(id) ? 1 : 0
        return defaultCommandFilter(id, query.trim(), keywords)
      }}
      onKeyDownCapture={(event) => {
        if (event.nativeEvent.isComposing || !isPaletteShortcut(event.nativeEvent)) return
        event.preventDefault()
        event.stopPropagation()
        if (!event.repeat) onOpenChange(false)
      }}
      closeLabel={t("closeLabel")}
      description={t("description")}
      open={open}
      searchLabel={t("searchLabel")}
      title={t("title")}
      onCloseAutoFocus={(event) => {
        const target = launchedCommand.current
          ? document.querySelector<HTMLInputElement>(
              `[data-palette-focus="${launchedCommand.current}"]:not(:disabled)`,
            )
          : null
        launchedCommand.current = null
        const returnTarget = target ?? returnFocusRef.current
        if (!returnTarget?.isConnected) return
        event.preventDefault()
        returnTarget.focus()
      }}
      onOpenChange={onOpenChange}
    >
      <CommandInput aria-label={t("searchLabel")} placeholder={t("placeholder")} />
      <CommandList label={t("resultsLabel")}>
        <CommandEmpty>{t("empty")}</CommandEmpty>
        {groupOrder.map((group) => {
          const groupedCommands = items.filter(({ command }) => command.descriptor.group === group)
          return groupedCommands.length > 0 ? (
            <CommandGroup key={group} heading={copy.group(group)}>
              {groupedCommands.map(({ command, keywords, label }) => (
                <PaletteCommand
                  key={command.descriptor.id}
                  command={command}
                  keywords={keywords}
                  label={label}
                  reason={
                    command.eligibility.enabled
                      ? null
                      : copy.disabledReason(command.eligibility.reason)
                  }
                  onInvoke={invoke}
                />
              ))}
            </CommandGroup>
          ) : null
        })}
      </CommandList>
    </CommandDialog>
  )
}
