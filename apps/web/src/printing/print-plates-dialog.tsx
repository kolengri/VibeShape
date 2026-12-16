import {
  type ResolvedAuthoredPart,
  resolveAuthoredParts,
} from "@vibeshape/application/authored-parts"
import type { AuthoredDocumentSnapshot } from "@vibeshape/domain/document-v2"
import {
  MAX_PRINT_PLATE_PARTS,
  MAX_PRINT_PLATES,
  type PrintPlate,
  type PrintPlateBed,
  type PrintPlatePose,
  printPlateSchema,
  printPlatesSchema,
} from "@vibeshape/domain/print-plates"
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
import { NativeSelectField } from "@vibeshape/ui/components/native-select-field"
import { TextField } from "@vibeshape/ui/components/text-field"
import { useMemo, useRef, useState } from "react"
import {
  type DocumentControllerState,
  exportActivePrintPlate,
  saveActivePrintPlates,
} from "../document/document-controller"
import { downloadDocumentExport } from "../document/document-export"
import { meshExportQuality } from "../document/mesh-export-quality-field"
import { useViewerPreferences } from "../shell/viewer-preferences"
import { PrintPlatePreview } from "./print-plate-preview"

const bedFields = ["width", "depth", "height", "margin"] as const
const poseFields = ["x", "y", "rotationX", "rotationY", "rotationZ"] as const
const defaultBed = { width: 220, depth: 220, height: 250, margin: 0 }
type NumericDraft<T> = { [Key in keyof T]: string }
type PlatePart = PrintPlate["parts"][number]
type PartDraft = NumericDraft<PrintPlatePose> & Pick<PlatePart, "partId">
type PlateDraft = Pick<PrintPlate, "id" | "name"> & {
  bed: NumericDraft<PrintPlateBed>
  parts: PartDraft[]
}

function readNumber(value: string) {
  return value.trim() ? Number(value) : Number.NaN
}

function readPlate(value: PlateDraft) {
  return {
    ...value,
    bed: Object.fromEntries(bedFields.map((key) => [key, readNumber(value.bed[key])])),
    parts: value.parts.map(({ partId, ...pose }) => ({
      partId,
      ...Object.fromEntries(poseFields.map((key) => [key, readNumber(pose[key])])),
    })),
  }
}

function plateDraft(plate: PrintPlate): PlateDraft {
  return {
    ...plate,
    bed: {
      width: String(plate.bed.width),
      depth: String(plate.bed.depth),
      height: String(plate.bed.height),
      margin: String(plate.bed.margin),
    },
    parts: plate.parts.map((part) => ({
      partId: part.partId,
      x: String(part.x),
      y: String(part.y),
      rotationX: String(part.rotationX),
      rotationY: String(part.rotationY),
      rotationZ: String(part.rotationZ),
    })),
  }
}

function PlatePartFields({
  part,
  resolved,
  update,
  remove,
}: {
  part: PartDraft
  resolved: ResolvedAuthoredPart | undefined
  update: (part: PartDraft) => void
  remove: () => void
}) {
  const t = useTranslations("app.printPlates")
  const name = resolved?.part.name ?? t("missingPart", { id: part.partId })
  return (
    <fieldset className="grid min-w-0 gap-2 border-t pt-2">
      <legend className="max-w-full break-all pr-1 text-sm font-medium">{name}</legend>
      {!resolved?.body ? <Alert>{t("partUnavailable")}</Alert> : null}
      <div className="grid min-w-0 grid-cols-2 gap-2 sm:grid-cols-3">
        {poseFields.map((key) => (
          <TextField
            key={key}
            label={t(key)}
            type="number"
            step="any"
            value={part[key]}
            onChange={(event) => update({ ...part, [key]: event.currentTarget.value })}
          />
        ))}
      </div>
      <Button className="justify-self-start" variant="outline" type="button" onClick={remove}>
        {t("removePart", { name })}
      </Button>
    </fieldset>
  )
}

function PlateFields({
  plate,
  disabled,
  parts,
  update,
}: {
  plate: PlateDraft
  disabled: boolean
  parts: ReadonlyMap<string, ResolvedAuthoredPart>
  update: (plate: PlateDraft) => void
}) {
  const t = useTranslations("app.printPlates")
  const [candidate, setCandidate] = useState("")
  const assigned = new Set(plate.parts.map(({ partId }) => partId))
  const choices = [...parts.values()].filter(({ part, body }) => body && !assigned.has(part.id))
  const choice = choices.find(({ part }) => part.id === candidate)?.part
  return (
    <fieldset disabled={disabled} className="grid min-w-0 gap-4">
      <TextField
        label={t("name")}
        maxLength={128}
        value={plate.name}
        onChange={(event) => update({ ...plate, name: event.currentTarget.value })}
      />
      <div className="grid min-w-0 grid-cols-2 gap-2">
        {bedFields.map((key) => (
          <TextField
            key={key}
            label={t(key)}
            type="number"
            step="any"
            value={plate.bed[key]}
            onChange={(event) =>
              update({ ...plate, bed: { ...plate.bed, [key]: event.currentTarget.value } })
            }
          />
        ))}
      </div>
      <NativeSelectField
        label={t("part")}
        value={choice?.id ?? ""}
        onChange={(event) => setCandidate(event.currentTarget.value)}
        trailingAction={
          <Button
            type="button"
            variant="outline"
            disabled={!choice || plate.parts.length >= MAX_PRINT_PLATE_PARTS}
            onClick={() => {
              if (!choice) return
              update({
                ...plate,
                parts: [
                  ...plate.parts,
                  {
                    partId: choice.id,
                    x: "0",
                    y: "0",
                    rotationX: "0",
                    rotationY: "0",
                    rotationZ: "0",
                  },
                ],
              })
              setCandidate("")
            }}
          >
            {t("assignPart")}
          </Button>
        }
      >
        <option value="">{t("choosePart")}</option>
        {choices.map(({ part }) => (
          <option key={part.id} value={part.id}>
            {part.name}
          </option>
        ))}
      </NativeSelectField>
      {plate.parts.map((part, index) => (
        <PlatePartFields
          key={part.partId}
          part={part}
          resolved={parts.get(part.partId)}
          update={(updated) =>
            update({
              ...plate,
              parts: plate.parts.map((value, i) => (i === index ? updated : value)),
            })
          }
          remove={() => update({ ...plate, parts: plate.parts.filter((_, i) => i !== index) })}
        />
      ))}
    </fieldset>
  )
}

function usePrintPlateSelection(authority: AuthoredDocumentSnapshot) {
  const t = useTranslations("app.printPlates")
  const printer = useViewerPreferences((state) => state.printerProfile)
  const [selectedId, setSelectedId] = useState<string>()
  const [draft, setDraft] = useState<{ revision: number; plates: PlateDraft[] } | null>(null)
  const plates = useMemo(
    () =>
      draft?.plates ??
      (authority.schemaVersion === 6 ? (authority.printPlates ?? []) : []).map(plateDraft),
    [authority, draft],
  )
  const selected = plates.find(({ id }) => id === selectedId) ?? plates[0]
  const parsed = useMemo(
    () => (draft ? printPlatesSchema.safeParse(draft.plates.map(readPlate)) : null),
    [draft],
  )
  const preview = useMemo(
    () => (selected ? printPlateSchema.safeParse(readPlate(selected)) : null),
    [selected],
  )
  function edit(next: PlateDraft[]) {
    setDraft({ revision: draft?.revision ?? authority.revision, plates: next })
  }
  function add() {
    const id = crypto.randomUUID()
    let number = plates.length + 1
    while (plates.some(({ name }) => name === t("newName", { number }))) number += 1
    const { width, depth, height, margin } = printer ?? defaultBed
    edit([
      ...plates,
      plateDraft({
        id,
        name: t("newName", { number }),
        bed: { width, depth, height, margin },
        parts: [],
      }),
    ])
    setSelectedId(id)
  }
  return {
    draft,
    plates,
    selected,
    parsed,
    preview,
    edit,
    add,
    select: setSelectedId,
    clear: () => setDraft(null),
  }
}

function PrintPlateChooser({
  plates,
  selected,
  pending,
  editable,
  select,
  add,
}: {
  plates: readonly PlateDraft[]
  selected: PlateDraft | undefined
  pending: boolean
  editable: boolean
  select: (id: string) => void
  add: () => void
}) {
  const t = useTranslations("app.printPlates")
  return (
    <div className="grid items-end gap-2 sm:grid-cols-[minmax(0,1fr)_auto]">
      {selected ? (
        <NativeSelectField
          label={t("plate")}
          value={selected.id}
          disabled={pending}
          onChange={(event) => select(event.currentTarget.value)}
        >
          {plates.map(({ id, name }, index) => (
            <option key={id} value={id}>
              {name.trim() || t("newName", { number: index + 1 })}
            </option>
          ))}
        </NativeSelectField>
      ) : (
        <p className="self-center text-muted-foreground">{t("empty")}</p>
      )}
      <Button
        type="button"
        variant="outline"
        disabled={!editable || plates.length >= MAX_PRINT_PLATES}
        onClick={add}
      >
        {t("addPlate")}
      </Button>
    </div>
  )
}

function SelectedPrintPlate({
  selected,
  preview,
  editable,
  parts,
  update,
  remove,
}: {
  selected: PlateDraft
  preview: PrintPlate | undefined
  editable: boolean
  parts: ReadonlyMap<string, ResolvedAuthoredPart>
  update: (plate: PlateDraft) => void
  remove: () => void
}) {
  const t = useTranslations("app.printPlates")
  return (
    <div className="grid min-w-0 items-start gap-4 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
      <PlateFields
        key={selected.id}
        plate={selected}
        disabled={!editable}
        parts={parts}
        update={update}
      />
      <div className="grid min-w-0 gap-2">
        {preview ? <PrintPlatePreview plate={preview} parts={parts} /> : null}
        <Button
          type="button"
          variant="outline"
          className="justify-self-start"
          disabled={!editable}
          onClick={remove}
        >
          {t("removePlate")}
        </Button>
      </div>
    </div>
  )
}

function usePrintPlateOperation() {
  const [pending, setPending] = useState(false)
  const lock = useRef(false)
  const [error, setError] = useState<string | null>(null)
  async function run(action: () => Promise<void>) {
    if (lock.current) return
    lock.current = true
    setPending(true)
    setError(null)
    try {
      await action()
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : String(failure))
    } finally {
      lock.current = false
      setPending(false)
    }
  }
  return { pending, error, setError, run }
}

function useCurrentPrintParts(
  authority: AuthoredDocumentSnapshot,
  report: DocumentControllerState["report"],
) {
  return useMemo(
    () =>
      new Map(
        report ? resolveAuthoredParts(authority, report)?.map((part) => [part.part.id, part]) : [],
      ),
    [authority, report],
  )
}

function hasCurrentPrintParts(
  selected: PlateDraft | undefined,
  parts: ReadonlyMap<string, ResolvedAuthoredPart>,
) {
  return (
    selected &&
    selected.parts.length > 0 &&
    selected.parts.every(({ partId }) => parts.get(partId)?.body)
  )
}

function PrintPlateFeedback({
  stale,
  invalid,
  error,
}: {
  stale: boolean
  invalid: boolean
  error: string | null
}) {
  const t = useTranslations("app.printPlates")
  return (
    <>
      {stale ? <Alert>{t("stale")}</Alert> : null}
      {invalid ? <Alert>{t("invalid")}</Alert> : null}
      {error ? <Alert>{t("failed", { details: error })}</Alert> : null}
    </>
  )
}

function printPlateControls(
  controller: DocumentControllerState,
  draft: { revision: number } | null,
  pending: boolean,
  revision: number,
) {
  const stale = draft !== null && draft.revision !== revision
  const busy = pending || controller.saveStatus === "saving"
  const editable = controller.report?.mode === "read-write" && !busy && !stale
  return { stale, busy, editable }
}

function PrintPlateActions({
  pending,
  editing,
  exportable,
  savable,
  close,
  exportPlate,
  save,
}: {
  pending: boolean
  editing: boolean
  exportable: boolean
  savable: boolean
  close: () => void
  exportPlate: () => Promise<void>
  save: () => Promise<void>
}) {
  const t = useTranslations("app.printPlates")
  return (
    <DialogFooter>
      <Button type="button" variant="ghost" disabled={pending} onClick={close}>
        {t(editing ? "cancel" : "close")}
      </Button>
      <Button type="button" variant="outline" disabled={!exportable} onClick={exportPlate}>
        {t("export")}
      </Button>
      <Button type="button" disabled={!savable} onClick={save}>
        {t("save")}
      </Button>
    </DialogFooter>
  )
}

function PrintPlatesEditor({
  authority,
  controller,
  onClose,
}: {
  authority: AuthoredDocumentSnapshot
  controller: DocumentControllerState
  onClose: () => void
}) {
  const quality = useViewerPreferences((state) => state.exportMeshQuality)
  const layout = usePrintPlateSelection(authority)
  const { draft, plates, selected, parsed, preview } = layout
  const { pending, error, setError, run } = usePrintPlateOperation()
  const parts = useCurrentPrintParts(authority, controller.report)
  const { stale, busy, editable } = printPlateControls(
    controller,
    draft,
    pending,
    authority.revision,
  )
  const savable = editable && draft !== null && parsed?.success === true
  const exportable = !busy && draft === null && Boolean(hasCurrentPrintParts(selected, parts))

  return (
    <>
      <DialogBody aria-busy={pending}>
        <PrintPlateChooser
          plates={plates}
          selected={selected}
          pending={pending}
          editable={editable}
          select={(id) => {
            setError(null)
            layout.select(id)
          }}
          add={() => {
            setError(null)
            layout.add()
          }}
        />
        <PrintPlateFeedback stale={stale} invalid={parsed?.success === false} error={error} />
        {selected ? (
          <SelectedPrintPlate
            selected={selected}
            preview={preview?.data}
            editable={editable}
            parts={parts}
            update={(updated) => {
              setError(null)
              layout.edit(plates.map((plate) => (plate.id === updated.id ? updated : plate)))
            }}
            remove={() => {
              setError(null)
              layout.edit(plates.filter(({ id }) => id !== selected.id))
            }}
          />
        ) : null}
      </DialogBody>
      <PrintPlateActions
        pending={pending}
        editing={draft !== null}
        exportable={exportable}
        savable={savable}
        close={onClose}
        exportPlate={() =>
          run(async () => {
            if (!selected) return
            const result = await exportActivePrintPlate(
              authority.id,
              authority.revision,
              selected.id,
              meshExportQuality(quality),
            )
            if (result.ok) downloadDocumentExport(result)
            else setError(result.diagnostic.message)
          })
        }
        save={() =>
          run(async () => {
            if (!draft || !parsed?.success) return
            const result = await saveActivePrintPlates(authority.id, draft.revision, parsed.data)
            if (result.ok) layout.clear()
            else setError(result.diagnostic.message)
          })
        }
      />
    </>
  )
}

export function PrintPlatesDialog({
  controller,
  open,
  onOpenChange,
  onCloseAutoFocus,
}: {
  controller: DocumentControllerState
  open: boolean
  onOpenChange: (open: boolean) => void
  onCloseAutoFocus?: ((event: Event) => void) | undefined
}) {
  const t = useTranslations("app.printPlates")
  const authority = controller.authoredSnapshot
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {open ? (
        <DialogContent
          className="max-w-3xl"
          closeLabel={t("close")}
          onCloseAutoFocus={onCloseAutoFocus}
        >
          <DialogHeader>
            <DialogTitle>{t("title")}</DialogTitle>
            <DialogDescription>{t("description")}</DialogDescription>
          </DialogHeader>
          {authority && authority.schemaVersion !== 1 ? (
            <PrintPlatesEditor
              key={authority.id}
              authority={authority}
              controller={controller}
              onClose={() => onOpenChange(false)}
            />
          ) : (
            <DialogBody>
              <Alert>{t("unavailable")}</Alert>
            </DialogBody>
          )}
        </DialogContent>
      ) : null}
    </Dialog>
  )
}
