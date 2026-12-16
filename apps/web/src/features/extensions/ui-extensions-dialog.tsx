import { useReportActivity } from "@vibeshape/ui/components/activity"
import { Alert } from "@vibeshape/ui/components/alert"
import { Button } from "@vibeshape/ui/components/button"
import {
  Dialog,
  DialogBody,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@vibeshape/ui/components/dialog"
import { fieldVariants } from "@vibeshape/ui/components/field"
import { useEffect, useRef, useState } from "react"
import type { DocumentControllerState } from "../../document/document-controller"
import { DesignRecipeDialog } from "../design-recipes/design-recipe-dialog"
import type { UiExtensionsCopy } from "./ui-extensions-copy"
import { mountUiPluginPanel, type UiPanelStatus } from "./ui-panel-host"
import type { UiPluginPackage } from "./ui-plugin-package"
import { downloadSampleUiPlugin } from "./ui-plugin-sample"
import type { InstalledUiPlugin } from "./ui-plugin-store"
import { useUiPluginManager } from "./use-ui-plugin-manager"

type PluginStore = ReturnType<typeof useUiPluginManager>["store"]

function UiPluginFrame({
  entry,
  panelId,
  copy,
  authorize,
}: {
  entry: InstalledUiPlugin
  panelId: string
  copy: UiExtensionsCopy
  authorize: PluginStore["authorized"]
}) {
  const iframe = useRef<HTMLIFrameElement>(null)
  const [status, setStatus] = useState<UiPanelStatus>("loading")
  useReportActivity(status === "loading")
  useEffect(() => {
    if (!iframe.current) return
    const connection = mountUiPluginPanel({
      iframe: iframe.current,
      plugin: entry.package,
      panelId,
      copy: { compute: copy.compute, invalidInputs: copy.invalidInputs, results: copy.results },
      authorize,
      onStatus: setStatus,
    })
    return connection.dispose
  }, [entry.package, panelId, copy.compute, copy.invalidInputs, copy.results, authorize])
  const manifest = entry.package.manifest
  const panel =
    manifest.profile === "declarative-ui"
      ? manifest.panels.find(({ id }) => id === panelId)
      : undefined
  return (
    <>
      {status === "loading" && <p role="status">{copy.panelLoading}</p>}
      {status === "failed" && <Alert>{copy.panelFailed}</Alert>}
      <iframe
        sandbox="allow-scripts"
        referrerPolicy="no-referrer"
        ref={iframe}
        title={panel?.title ?? entry.package.manifest.name}
        className="min-h-80 w-full rounded-md border bg-background"
        hidden={status === "failed"}
      />
    </>
  )
}

function UiPluginReview({
  candidate,
  copy,
  pending,
  onInstall,
  onCancel,
}: {
  candidate: UiPluginPackage
  copy: UiExtensionsCopy
  pending: boolean
  onInstall: () => Promise<void>
  onCancel: () => void
}) {
  return (
    <section
      className="grid gap-3 rounded-md border p-3 wrap-anywhere"
      aria-label={copy.reviewTitle}
    >
      <h3 className="font-medium">{copy.reviewTitle}</h3>
      <p className="text-sm">{copy.reviewDescription}</p>
      <p>
        {candidate.manifest.name}{" "}
        <span className="text-muted-foreground">{copy.version(candidate.manifest.version)}</span>
      </p>
      <p className="text-sm text-muted-foreground">{candidate.manifest.description}</p>
      <code className="break-all text-xs">
        {candidate.manifest.id}
        <br />
        SHA-256: {candidate.integrity}
      </code>
      <h4 className="text-sm font-medium">{copy.permissions}</h4>
      <ul className="list-disc pl-5 text-sm">
        <li>{copy.capabilityCommand}</li>
        <li>
          {candidate.manifest.profile === "design-recipe"
            ? copy.capabilityRecipe
            : copy.capabilityPanel}
        </li>
      </ul>
      <p className="break-all text-xs">{copy.license(candidate.manifest.license)}</p>
      {candidate.manifest.profile === "design-recipe" &&
        candidate.manifest.commands.map((command) => (
          <details key={command.id} className="min-w-0 text-sm">
            <summary className="cursor-pointer break-words">
              {copy.inspectCommand(command.label)}
            </summary>
            <pre className="max-h-48 overflow-auto whitespace-pre-wrap break-all rounded border p-2 text-xs">
              {command.source}
            </pre>
          </details>
        ))}
      <div className="flex flex-wrap gap-2">
        <Button disabled={pending} onClick={onInstall}>
          {copy.installAndEnable}
        </Button>
        <Button variant="outline" disabled={pending} onClick={onCancel}>
          {copy.cancel}
        </Button>
      </div>
    </section>
  )
}

function commandButtonId(entry: InstalledUiPlugin, commandId: string) {
  return `plugin-command-${entry.package.integrity}-${commandId}`
}

function UiPluginEntry({
  entry,
  copy,
  pending,
  onEnable,
  onRemove,
  onInvoke,
}: {
  entry: InstalledUiPlugin
  copy: UiExtensionsCopy
  pending: boolean
  onEnable: () => Promise<void>
  onRemove: () => Promise<void>
  onInvoke: (commandId: string) => void
}) {
  return (
    <li className="grid gap-2 rounded-md border p-3 wrap-anywhere">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="font-medium">{entry.package.manifest.name}</h3>
        <span className="text-xs text-muted-foreground">
          {copy.version(entry.package.manifest.version)}
        </span>
      </div>
      <p className="break-all text-xs text-muted-foreground">{entry.package.manifest.id}</p>
      {entry.package.manifest.description && (
        <p className="text-sm text-muted-foreground">{entry.package.manifest.description}</p>
      )}
      <p className="text-xs">{entry.enabled ? copy.enabled : copy.disabled}</p>
      <div className="flex flex-wrap gap-2">
        <Button size="sm" variant="outline" disabled={pending} onClick={onEnable}>
          {entry.enabled ? copy.disable : copy.enable}
        </Button>
        <Button size="sm" variant="outline" disabled={pending} onClick={onRemove}>
          {copy.remove}
        </Button>
        {entry.package.manifest.commands.map((command) => (
          <Button
            key={command.id}
            id={commandButtonId(entry, command.id)}
            className="h-auto whitespace-normal wrap-anywhere"
            size="sm"
            disabled={pending || !entry.enabled}
            onClick={() => onInvoke(command.id)}
          >
            {command.label}
          </Button>
        ))}
      </div>
    </li>
  )
}

function UiPluginStoreStatus({
  state,
  copy,
}: {
  state: ReturnType<typeof useUiPluginManager>
  copy: UiExtensionsCopy
}) {
  const { snapshot, pending, reset, error } = state
  useReportActivity(snapshot.status === "loading" || pending)
  return (
    <>
      {snapshot.status === "loading" && <p role="status">{copy.loading}</p>}
      {snapshot.error && (
        <section className="grid gap-2">
          <Alert>{copy.errors[snapshot.error]}</Alert>
          <p className="text-sm">{copy.resetStoreDescription}</p>
          <Button variant="outline" disabled={pending} onClick={reset}>
            {copy.resetStore}
          </Button>
        </section>
      )}
      {error && <Alert>{copy.errors[error]}</Alert>}
      {snapshot.status === "ready" && snapshot.plugins.length === 0 && (
        <p className="text-sm text-muted-foreground">{copy.empty}</p>
      )}
    </>
  )
}

type ManagerState = ReturnType<typeof useUiPluginManager>

function ActivePanel({ state, copy }: { state: ManagerState; copy: UiExtensionsCopy }) {
  const { active, target, setTarget, store, command } = state
  if (!active || !target || !command || !("panelId" in command)) return null
  return (
    <section className="grid gap-2 rounded-md border p-3" aria-label={copy.openPanel}>
      <div className="flex flex-wrap gap-2">
        <Button size="sm" variant="outline" onClick={() => setTarget(null)}>
          {copy.closePanel}
        </Button>
        <Button
          size="sm"
          variant="outline"
          onClick={() => setTarget({ ...target, generation: target.generation + 1 })}
        >
          {copy.reloadPanel}
        </Button>
      </div>
      <UiPluginFrame
        key={`${target.integrity}.${command.panelId}.${target.generation}`}
        entry={active}
        panelId={command.panelId}
        copy={copy}
        authorize={store.authorized}
      />
    </section>
  )
}

function UiExtensionList({ state, copy }: { state: ManagerState; copy: UiExtensionsCopy }) {
  const { snapshot, candidate, setCandidate, pending, install, selectedFile, invoke, changeEntry } =
    state
  return (
    <div className="grid gap-4">
      <div className="grid gap-2">
        <label className={fieldVariants({ orientation: "horizontal" })}>
          <span>{copy.installFile}</span>
          <input
            type="file"
            className="h-8 w-full min-w-0 text-xs"
            accept=".vsui.json,application/json"
            aria-label={copy.fileLabel}
            disabled={pending || snapshot.status !== "ready"}
            onChange={(event) => {
              const file = event.currentTarget.files?.[0]
              event.currentTarget.value = ""
              if (file) void selectedFile(file)
            }}
          />
        </label>
        <Button variant="outline" size="sm" className="w-fit" onClick={downloadSampleUiPlugin}>
          {copy.sampleDownload}
        </Button>
      </div>
      <UiPluginStoreStatus state={state} copy={copy} />
      {candidate && (
        <UiPluginReview
          candidate={candidate}
          copy={copy}
          pending={pending}
          onInstall={install}
          onCancel={() => setCandidate(null)}
        />
      )}
      <ul className="grid gap-3">
        {snapshot.plugins.map((entry) => (
          <UiPluginEntry
            key={entry.package.integrity}
            entry={entry}
            copy={copy}
            pending={pending}
            onEnable={() => changeEntry(entry, false)}
            onRemove={() => changeEntry(entry, true)}
            onInvoke={(commandId) => invoke(entry, commandId)}
          />
        ))}
      </ul>
      <ActivePanel state={state} copy={copy} />
    </div>
  )
}

type ExtensionsDialogProps = {
  controller: DocumentControllerState
  open: boolean
  onOpenChange: (open: boolean) => void
  onCloseAutoFocus?: ((event: Event) => void) | undefined
  copy: UiExtensionsCopy
}

export function UiExtensionsDialog(props: ExtensionsDialogProps) {
  return props.open ? <UiExtensionsManager {...props} /> : null
}

function UiExtensionsManager({
  controller,
  copy,
  onOpenChange,
  onCloseAutoFocus,
}: ExtensionsDialogProps) {
  const state = useUiPluginManager()
  const returnFocus = useRef<string | null>(null)
  const { active, command, authorized, setTarget } = state
  if (active && command && "source" in command) {
    return (
      <DesignRecipeDialog
        key={active.package.integrity + command.id}
        open
        controller={controller}
        plugin={{
          name: command.label,
          source: command.source,
          authorized: () => authorized(active),
        }}
        onOpenChange={(open) => {
          if (open) return
          returnFocus.current = commandButtonId(active, command.id)
          setTarget(null)
        }}
      />
    )
  }
  return (
    <Dialog open onOpenChange={onOpenChange}>
      <DialogContent
        onOpenAutoFocus={(event) => {
          const id = returnFocus.current
          returnFocus.current = null
          if (!id) return
          const button = document.getElementById(id)
          if (button instanceof HTMLButtonElement && !button.disabled) {
            event.preventDefault()
            button.focus()
          }
        }}
        onCloseAutoFocus={onCloseAutoFocus}
        closeLabel={copy.close}
        className="max-w-3xl"
      >
        <DialogHeader>
          <DialogTitle>{copy.title}</DialogTitle>
          <DialogDescription>{copy.description}</DialogDescription>
        </DialogHeader>
        <DialogBody>
          <UiExtensionList state={state} copy={copy} />
        </DialogBody>
        <DialogFooter>
          <DialogClose asChild>
            <Button variant="outline">{copy.close}</Button>
          </DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
