import type { DesignRecipe } from "@vibeshape/application/design-recipes"
import { useTranslations } from "@vibeshape/i18n"
import { Alert } from "@vibeshape/ui/components/alert"
import { Button } from "@vibeshape/ui/components/button"
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@vibeshape/ui/components/dialog"
import { type ReactNode, useEffect, useRef, useState } from "react"
import type { DocumentControllerState } from "../../document/document-controller"
import { ImportPreview } from "../import/import-preview"
import { applyDesignRecipePreview, previewDesignRecipe } from "./design-recipe-preview"

export type NativeDialogProps = {
  controller: DocumentControllerState
  onOpenChange: (open: boolean) => void
  onCloseAutoFocus: (event: Event) => void
}

type Preview = Awaited<ReturnType<typeof previewDesignRecipe>>
export type GeneratedShape = NonNullable<Preview["output"]>["shape"]
type Props = NativeDialogProps & {
  title: string
  description: string
  children: ReactNode
  inputKey: string
  create: (() => DesignRecipe) | null
  verify?: (shape: GeneratedShape) => boolean
  mismatch?: string
  hideSourcePartId?: string | undefined
  onApplied?: (documentId: string, featureId: string) => void
}

function canReplay(controller: DocumentControllerState) {
  return (
    controller.report?.mode === "read-write" &&
    controller.status === "ready" &&
    controller.saveStatus !== "saving"
  )
}

function isStale({ authoredSnapshot }: DocumentControllerState, preview: Preview) {
  return (
    authoredSnapshot?.id !== preview.documentId ||
    authoredSnapshot.revision !== preview.baseRevision
  )
}

function useNativeRecipe({
  controller,
  onOpenChange,
  inputKey,
  create,
  verify,
  mismatch,
  hideSourcePartId,
  onApplied,
}: Props) {
  const t = useTranslations("app.nativeTemplates")
  const [result, setResult] = useState<Prepared | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [phase, setPhase] = useState<"preview" | "apply" | null>(null)
  const [rendered, setRendered] = useState(false)
  const pending = useRef<AbortController | null>(null)
  useEffect(() => () => pending.current?.abort(), [])
  const writable = canReplay(controller)
  const prepared = result?.key === inputKey ? result : null
  const stale = prepared && isStale(controller, prepared.preview)
  const close = () => {
    if (phase !== "apply") {
      pending.current?.abort()
      onOpenChange(false)
    }
  }
  async function prepare(recipe: DesignRecipe, signal: AbortSignal): Promise<Prepared> {
    const preview = await previewDesignRecipe(recipe, signal, "template")
    if (preview.output?.shape.solidCount !== 1 || !preview.output.shape.valid)
      throw new Error(t("failed"))
    if (verify && !verify(preview.output.shape)) throw new Error(mismatch ?? t("failed"))
    return { preview, key: inputKey, outputs: [preview.output] }
  }
  const disabled = !create || !writable || !!phase
  const canApply = prepared && !stale && rendered
  async function apply(preview: Preview) {
    await applyDesignRecipePreview(preview, hideSourcePartId)
    const terminal = preview.recipe.features.at(-1)
    if (terminal) onApplied?.(preview.documentId, terminal.id)
    onOpenChange(false)
  }
  async function run(action: "preview" | "apply") {
    if (pending.current || disabled) return
    const abort = new AbortController()
    pending.current = abort
    setPhase(action)
    setError(null)
    try {
      if (action === "preview") {
        setResult(null)
        setRendered(false)
        const next = await prepare(create(), abort.signal)
        if (!abort.signal.aborted) setResult(next)
      } else if (canApply) await apply(prepared.preview)
    } catch (reason) {
      if (!abort.signal.aborted) setError(reason instanceof Error ? reason.message : t("failed"))
    } finally {
      pending.current = null
      setPhase(null)
    }
  }
  return { phase, error, prepared, stale, setRendered, close, run, disabled, canApply, setError }
}

export function NativeRecipeDialog(props: Props) {
  const { title, description, children, onCloseAutoFocus } = props
  const t = useTranslations("app.nativeTemplates")
  const { phase, error, prepared, stale, setRendered, close, run, disabled, canApply, setError } =
    useNativeRecipe(props)
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close()
      }}
    >
      <DialogContent
        className="sm:max-w-2xl"
        closeLabel={t("cancel")}
        onCloseAutoFocus={onCloseAutoFocus}
        showCloseButton={phase !== "apply"}
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        <DialogBody className="space-y-3">
          <fieldset className="grid gap-3" disabled={!!phase} onChange={() => setError(null)}>
            {children}
          </fieldset>
          <PreviewResult
            prepared={prepared}
            stale={!!stale}
            error={error}
            phase={phase}
            setRendered={setRendered}
          />
        </DialogBody>
        <DialogFooter>
          <Button variant="ghost" onClick={close} disabled={phase === "apply"}>
            {t("cancel")}
          </Button>
          <Button
            variant="outline"
            disabled={disabled}
            isLoading={phase === "preview"}
            onClick={() => run("preview")}
          >
            {t("preview")}
          </Button>
          <Button
            disabled={disabled || !canApply}
            isLoading={phase === "apply"}
            onClick={() => run("apply")}
          >
            {t("apply")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

type Prepared = { preview: Preview; key: string; outputs: [NonNullable<Preview["output"]>] }

function PreviewResult({
  prepared,
  stale,
  phase,
  error,
  setRendered,
}: {
  prepared: Prepared | null
  stale: boolean
  error: string | null
  phase: "preview" | "apply" | null
  setRendered: (ready: boolean) => void
}) {
  const t = useTranslations("app.nativeTemplates")
  return (
    <>
      {phase === "preview" && <p role="status">{t("previewing")}</p>}
      {error && <Alert role="alert">{error}</Alert>}
      {stale ? (
        <Alert role="alert">{t("stale")}</Alert>
      ) : (
        prepared && (
          <>
            <ImportPreview
              inspection={prepared}
              label={t("geometry")}
              failedMessage={t("unavailable")}
              onReady={setRendered}
            />
            <p role="status">
              {t("summary", {
                count: prepared.preview.recipe.features.length,
                volume: Math.round(prepared.outputs[0].shape.volume),
              })}
            </p>
          </>
        )
      )}
    </>
  )
}
