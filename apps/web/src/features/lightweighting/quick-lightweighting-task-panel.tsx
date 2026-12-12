import { useTranslations } from "@vibeshape/i18n"
import { useReportActivity } from "@vibeshape/ui/components/activity"
import { Alert } from "@vibeshape/ui/components/alert"
import { Button } from "@vibeshape/ui/components/button"
import { ChoiceField } from "@vibeshape/ui/components/choice-field"
import { Field, FieldLabel } from "@vibeshape/ui/components/field"
import { Input } from "@vibeshape/ui/components/input"
import { type ComponentProps, useMemo, useRef, useState } from "react"
import { TaskPanelLayout } from "../../components/task-panel-layout"
import { TaskPanelLifecycleActions } from "../../components/task-panel-lifecycle-actions"
import type { DocumentControllerState } from "../../document/document-controller"
import { useRegisterTaskSubmission } from "../../editor-session/editor-session-provider"
import type { WorkspaceTaskPreview } from "../../shell/workspace-task-context"
import { ImportPreview } from "../import/import-preview"
import { LightweightingSourceSelector } from "./lightweighting-source-selector"
import { QuickLightweightingResults } from "./quick-lightweighting-results"
import { useLightweightingViewportPreview } from "./use-lightweighting-viewport-preview"
import { useQuickLightweightingTask } from "./use-quick-lightweighting-task"

// Only shorten the readout. An untouched input never commits its formatted value.
function compactValue(value: number) {
  return value < 0.001 ? Number(value.toPrecision(3)) : Number(value.toFixed(3))
}

function useRangeEditing(id: string, onEditingChange: (control: string, editing: boolean) => void) {
  const gestures = useRef(new Set<string>())
  const changeGesture = (gesture: string, active: boolean) => {
    if (active) gestures.current.add(gesture)
    else gestures.current.delete(gesture)
    onEditingChange(id, gestures.current.size > 0)
  }
  const sliderEvents: ComponentProps<"input"> = {
    onPointerDown: (event) => {
      if (event.button !== 0) return
      event.currentTarget.setPointerCapture(event.pointerId)
      changeGesture("pointer", true)
    },
    onPointerUp: () => changeGesture("pointer", false),
    onPointerCancel: () => changeGesture("pointer", false),
    onLostPointerCapture: () => changeGesture("pointer", false),
    onKeyDown: (event) => {
      if (rangeKeys.has(event.key)) changeGesture(event.key, true)
    },
    onKeyUp: (event) => {
      if (rangeKeys.has(event.key)) changeGesture(event.key, false)
    },
    onBlur: () => {
      gestures.current.clear()
      onEditingChange(id, false)
    },
  }
  return { gestures, changeGesture, sliderEvents }
}

type RangeProps = {
  id: string
  label: string
  value: number
  min: number
  sliderMin?: number
  max: number
  exclusiveMax?: number
  unitScale?: number
  unit?: string
  step: number
  disabled: boolean
  onChange: (value: number) => void
  onEditingChange: (control: string, editing: boolean) => void
  description: string
}

function RangeControl(props: RangeProps) {
  const {
    id,
    label,
    value,
    min,
    sliderMin = min,
    max,
    exclusiveMax,
    unitScale = 1,
    unit,
    step,
    disabled,
    onChange,
    onEditingChange,
    description,
  } = props
  const display = value * unitScale
  const readout = exclusiveMax === undefined ? compactValue(display) : value
  const editing = useRangeEditing(id, onEditingChange)
  return (
    <Field>
      <FieldLabel id={`${id}-label`} htmlFor={`${id}-value`}>
        {label}
      </FieldLabel>
      <span className="sr-only" id={`${id}-description`}>
        {description}
      </span>
      <div className="cad-range-row">
        <input
          id={id}
          type="range"
          aria-labelledby={`${id}-label`}
          min={sliderMin}
          max={Math.max(max, value)}
          step={step}
          value={value}
          disabled={disabled}
          aria-describedby={`${id}-description`}
          onChange={(event) => onChange(Number(event.target.value))}
          {...editing.sliderEvents}
          className="w-full min-w-0"
          aria-valuetext={unit ? `${readout} ${unit}` : undefined}
        />
        <RangeNumber field={props} readout={readout} editing={editing} />
      </div>
    </Field>
  )
}

function RangeNumber({
  field,
  readout,
  editing,
}: {
  field: RangeProps
  readout: number
  editing: ReturnType<typeof useRangeEditing>
}) {
  const { id, value, min, exclusiveMax, unitScale = 1, unit, disabled, onChange } = field
  const { gestures, changeGesture } = editing
  const [numberDraft, setNumberDraft] = useState<string | null>(null)
  // Only a rounded-down minimum needs an alias. Keep valid explicit edits literal.
  const fromDisplay = (number: number) => {
    const next = number / unitScale
    return next < min && number === readout ? min : next
  }
  const accepts = (next: number) =>
    Number.isFinite(next) &&
    (exclusiveMax === undefined ? next >= min : next > min && next < exclusiveMax)
  return (
    <div className="relative min-w-0">
      <Input
        id={`${id}-value`}
        type="number"
        min={Math.min(min * unitScale, readout)}
        max={exclusiveMax === undefined ? undefined : exclusiveMax * unitScale}
        step="any"
        value={numberDraft ?? readout}
        aria-invalid={
          numberDraft !== null &&
          (numberDraft.trim() === "" || !accepts(fromDisplay(Number(numberDraft))))
        }
        disabled={disabled}
        aria-describedby={unit ? `${id}-unit ${id}-description` : `${id}-description`}
        onFocus={() => changeGesture("number", true)}
        onBlur={(event) => {
          const next = fromDisplay(event.currentTarget.valueAsNumber)
          if (numberDraft !== null && accepts(next)) onChange(next)
          setNumberDraft(null)
          changeGesture("number", false)
        }}
        onInput={(event) => {
          if (gestures.current.has("number")) setNumberDraft(event.currentTarget.value)
        }}
        onChange={(event) => {
          const next = fromDisplay(event.currentTarget.valueAsNumber)
          if (gestures.current.has("number")) setNumberDraft(event.currentTarget.value)
          else if (accepts(next)) onChange(next)
        }}
        className="pr-8"
        title={String(value * unitScale)}
      />
      {unit && (
        <span
          id={`${id}-unit`}
          className="pointer-events-none absolute inset-y-0 right-2 flex w-5 items-center text-xs text-muted-foreground"
        >
          {unit}
        </span>
      )}
    </div>
  )
}

const rangeKeys = new Set([
  "ArrowLeft",
  "ArrowRight",
  "ArrowUp",
  "ArrowDown",
  "Home",
  "End",
  "PageUp",
  "PageDown",
])

function QuickHelp() {
  const t = useTranslations("app.quickLightweighting")
  const source = useTranslations("app.lightweighting")
  return (
    <div className="grid gap-3">
      <p>{t("description")}</p>
      <dl className="grid gap-2">
        {(
          [
            ["part", "partDescription"],
            ["preserveExterior", "preserveDescription"],
            ["openOrganic", "openDescription"],
            ["cellSize", "cellSizeDescription"],
            ["removal", "removalDescription"],
            ["detail", "detailDescription"],
            ["skin", "skinDescription"],
          ] as const
        ).map(([label, hint]) => (
          <div key={label}>
            <dt className="font-medium">{label === "part" ? source(label) : t(label)}</dt>
            <dd className="text-muted-foreground">
              {hint === "partDescription" ? source(hint) : t(hint)}
            </dd>
          </div>
        ))}
      </dl>
      <p>{t("mainPreview")}</p>
    </div>
  )
}

export function QuickLightweightingTaskPanel({
  controller,
  blocked,
  initialPartId,
  onClose,
  onApplyingChange,
  onApplied,
  onPreviewChange,
}: {
  controller: DocumentControllerState
  blocked: boolean
  initialPartId: string
  onClose: () => void
  onApplied?: () => void
  onApplyingChange?: (applying: boolean) => void
  onPreviewChange?: (preview: WorkspaceTaskPreview | null) => void
}) {
  const t = useTranslations("app.quickLightweighting")
  const disabled =
    blocked ||
    controller.status !== "ready" ||
    controller.saveStatus === "saving" ||
    controller.report?.mode !== "read-write"
  const copy = useMemo(
    () => ({
      failed: t("failed"),
      saveFailed: t("saveFailed"),
      stale: t("stale"),
      label: (name: string) => t("featureLabel", { name }),
      error: (code: string, detail: string) =>
        code === "resource-limit" ? t("resourceLimit") : t("generationError", { detail }),
    }),
    [t],
  )
  const state = useQuickLightweightingTask({
    controller,
    initialPartId,
    disabled,
    copy,
    onApplied: onApplied ?? onClose,
    onApplyingChange,
  })
  useRegisterTaskSubmission(state.apply, "lightweighting:quick")
  const applying = state.activity === "applying"
  useReportActivity(state.activity !== "idle")
  useLightweightingViewportPreview(state.ready, onPreviewChange, state.setPreviewReady)
  return (
    <section aria-label={t("title")} className="flex min-h-0 min-w-0 flex-col overflow-hidden">
      <TaskPanelLayout
        title={t("title")}
        contentClassName="quick-settings"
        description={<QuickHelp />}
        actions={<QuickLifecycleActions state={state} disabled={disabled} onClose={onClose} />}
      >
        <LightweightingSourceSelector
          controller={controller}
          state={state}
          disabled={disabled || applying}
        />
        {state.source && <QuickControls state={state} disabled={disabled || applying} />}
        <QuickPreview state={state} mainViewport={onPreviewChange !== undefined} />
        {state.source && <QuickActions state={state} disabled={disabled} />}
      </TaskPanelLayout>
    </section>
  )
}

type QuickState = ReturnType<typeof useQuickLightweightingTask>
function QuickModeControls({ state, disabled }: { state: QuickState; disabled: boolean }) {
  const t = useTranslations("app.quickLightweighting")
  return (
    <ChoiceField
      id="quick-outer-shape"
      label={t("mode")}
      value={state.settings.mode}
      disabled={disabled}
      onValueChange={(mode) => {
        if (mode === "preserve-exterior" || mode === "open-organic") state.changeSettings({ mode })
      }}
      options={[
        { value: "preserve-exterior", label: t("preserveExterior") },
        { value: "open-organic", label: t("openOrganic") },
      ]}
    />
  )
}

function QuickCellControls({ state, disabled }: { state: QuickState; disabled: boolean }) {
  const t = useTranslations("app.quickLightweighting")
  const change = state.changeSettings
  return (
    <>
      <ChoiceField
        presentation="auto"
        id="quick-cell-type"
        label={t("cellType")}
        value={state.settings.cellType}
        disabled={disabled}
        onValueChange={(cellType) => {
          if (cellType === "gyroid" || cellType === "schwarz-p" || cellType === "schwarz-d")
            change({
              cellType,
              ...(cellType === "schwarz-d"
                ? {
                    periodFraction: Math.max(
                      state.settings.periodFraction,
                      12 / state.settings.detail,
                    ),
                  }
                : {}),
            })
        }}
        options={[
          { value: "gyroid", label: t("cellGyroid") },
          { value: "schwarz-p", label: t("cellSchwarzP") },
          { value: "schwarz-d", label: t("cellSchwarzD") },
        ]}
      />
      {state.settings.cellType === "schwarz-d" && (
        <p className="text-xs text-muted-foreground">{t("schwarzDSampling")}</p>
      )}
      <RangeControl
        id="quick-cell-size"
        unitScale={(state.input?.cellSizeMm ?? 1) * state.settings.detail}
        unit={t("mm")}
        label={t("cellSize")}
        value={state.settings.periodFraction}
        min={6 / state.settings.detail}
        max={12 / state.settings.detail}
        step={1 / state.settings.detail}
        disabled={disabled}
        onChange={(periodFraction) => change({ periodFraction })}
        onEditingChange={state.changeEditing}
        description={t("cellSizeDescription")}
      />
    </>
  )
}

function QuickControls({ state, disabled }: { state: QuickState; disabled: boolean }) {
  const t = useTranslations("app.quickLightweighting")
  const change = state.changeSettings
  return (
    <div className="grid gap-2">
      <QuickModeControls state={state} disabled={disabled} />
      <QuickCellControls state={state} disabled={disabled} />
      <RangeControl
        id="quick-removal"
        unit={t("percentUnit")}
        label={t("removal")}
        value={state.settings.removalPercent}
        min={0}
        sliderMin={5}
        max={95}
        exclusiveMax={100}
        step={5}
        disabled={disabled}
        onChange={(removalPercent) => change({ removalPercent })}
        onEditingChange={state.changeEditing}
        description={t("removalDescription")}
      />
      <RangeControl
        id="quick-detail"
        label={t("detail")}
        value={state.settings.detail}
        min={24}
        max={40}
        step={8}
        disabled={disabled}
        onChange={(detail) => change({ detail })}
        onEditingChange={state.changeEditing}
        description={
          state.input ? t("cellScale", { value: state.input.cellSizeMm }) : t("detailDescription")
        }
      />
      {state.settings.mode === "preserve-exterior" && (
        <RangeControl
          id="quick-skin"
          unitScale={state.input?.cellSizeMm ?? 1}
          unit={t("mm")}
          label={t("skin")}
          value={state.input ? state.input.skinThicknessMm / state.input.cellSizeMm : 2.5}
          min={2}
          max={6}
          step={0.5}
          disabled={disabled}
          onChange={(skinCells) =>
            change({ skinThicknessMm: skinCells * (state.input?.cellSizeMm ?? 1) })
          }
          onEditingChange={state.changeEditing}
          description={t("skinDescription")}
        />
      )}
    </div>
  )
}
function QuickPreview({ state, mainViewport }: { state: QuickState; mainViewport: boolean }) {
  const t = useTranslations("app.quickLightweighting")
  return (
    <>
      {state.activity !== "idle" && (
        <p role="status" id="quick-status" className="text-xs leading-relaxed">
          {state.activity === "generating" && state.progress
            ? t(state.progress.phase === "sampling" ? "samplingProgress" : "validationProgress", {
                completed: state.progress.completed,
                total: state.progress.total,
              })
            : t(state.activity)}
        </p>
      )}
      {state.message && <Alert>{state.message}</Alert>}
      {state.ready && (
        <>
          <QuickLightweightingResults result={state.ready.result} compact />
          {!mainViewport && (
            <ImportPreview
              inspection={state.ready.inspection}
              label={t("preview")}
              failedMessage={t("previewFailed")}
              onReady={state.setPreviewReady}
            />
          )}
        </>
      )}
    </>
  )
}
function QuickActions({ state, disabled }: { state: QuickState; disabled: boolean }) {
  const t = useTranslations("app.quickLightweighting")
  const busy = state.activity !== "idle"
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      className="h-7"
      disabled={disabled || state.editing || busy}
      aria-describedby={busy ? "quick-status" : undefined}
      onClick={() => {
        void state.generate()
      }}
    >
      {t("regenerate")}
    </Button>
  )
}

function QuickLifecycleActions({
  state,
  disabled,
  onClose,
}: {
  state: QuickState
  disabled: boolean
  onClose: () => void
}) {
  const t = useTranslations("app.quickLightweighting")
  const applying = state.activity === "applying"
  const applyReason = disabled
    ? t("blocked")
    : state.ready && !state.previewReady
      ? t("inspecting")
      : null
  return (
    <TaskPanelLifecycleActions
      ariaLabel={t("actions")}
      acceptLabel={{ apply: t("apply") }}
      cancelLabel={
        state.activity === "loading" || state.activity === "generating"
          ? t("cancelGeneration")
          : t("cancel")
      }
      acceptDisabled={!state.canApply}
      {...(applyReason && state.activity === "idle" && !state.message
        ? { acceptDisabledReason: applyReason }
        : {})}
      cancelDisabled={applying}
      onAccept={state.apply}
      onCancel={onClose}
    />
  )
}
