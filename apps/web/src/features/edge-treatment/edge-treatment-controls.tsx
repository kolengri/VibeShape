import { useTranslations } from "@vibeshape/i18n"
import { Button } from "@vibeshape/ui/components/button"
import { ChoiceField } from "@vibeshape/ui/components/choice-field"
import { FieldError } from "@vibeshape/ui/components/field"
import { FieldHelp } from "@vibeshape/ui/components/field-help"
import { Scan } from "@vibeshape/ui/components/icons"
import { useFormContext } from "@vibeshape/ui/integrations/tanstack-form"
import { cn } from "@vibeshape/ui/lib/cn"
import type { ComponentProps } from "react"
import { useId, useMemo, useRef, useState } from "react"
import { exactBodyPickCandidates } from "../part-design/body-reference-picking"
import { BooleanParameterField } from "../part-design/boolean-parameter-field"
import { LengthExpressionField } from "../part-design/length-expression-field"
import { ReferencePickField } from "../part-design/reference-pick-field"
import { VariableExpressionField } from "../variables/variable-expression-field"
import {
  type EdgeTreatmentCandidate,
  type PreparedTreatmentReferenceResolution,
  prepareTreatmentReferenceResolution,
  sameTreatmentReference,
  treatmentReferenceKey,
} from "./edge-treatment-candidates"
import { type VariableRadiusIssue, withoutVariableRadius } from "./edge-treatment-fillet"
import {
  FilletEdgeRadiusDetails,
  FilletEdgeRadiusToggle,
  FilletSelectionHelp,
} from "./edge-treatment-fillet-controls"
import type { EdgeTreatmentFormCopy, EdgeTreatmentOperation } from "./edge-treatment-form"
import {
  clearTreatmentSelection,
  type TreatmentTransfer,
  type TreatmentValues,
  transferTreatment,
  treatmentReferences,
  withTreatmentScope,
} from "./edge-treatment-model"
import { type EdgeTreatmentTargetOption, edgeTreatmentRequiresV3 } from "./edge-treatment-options"
import type { EdgeTreatmentPick } from "./edge-treatment-picking"
import { SelectedTargetList, SelectedTargetRow } from "./edge-treatment-selected-row"

export type TreatmentControlsProps = {
  initialSelected?: TreatmentValues | null
  onSwitchOperation?: ((transfer: TreatmentTransfer) => void) | undefined
  v3: boolean
  values: TreatmentValues
  onChange: (values: TreatmentValues) => void
  copy: EdgeTreatmentFormCopy
  operation: EdgeTreatmentOperation
  disabled: boolean
  options: readonly EdgeTreatmentTargetOption[]
  candidates: readonly EdgeTreatmentCandidate[]
  issues: Readonly<Record<string, string | undefined>>
  suggestions: ComponentProps<typeof LengthExpressionField>["suggestions"]
  pick: EdgeTreatmentPick | null
  onArm: (pick: EdgeTreatmentPick, element: HTMLButtonElement) => void
  onPick: (candidate: EdgeTreatmentCandidate, pick: EdgeTreatmentPick) => void
  /** Fillet only: suggested end radius when a variable radius is enabled. */
  defaultEndRadius?: string
  /** Fillet only: the row's law issue, available once validation reported one. */
  variableRadiusIssue?:
    | ((reference: ReturnType<typeof treatmentReferences>[number]) => VariableRadiusIssue | null)
    | undefined
}

type PreparedTreatmentControlsProps = TreatmentControlsProps & {
  resolution: PreparedTreatmentReferenceResolution
}

function PickButton({
  kind,
  props,
  compact = false,
}: {
  kind: "edges" | "faces" | "overrides"
  props: PreparedTreatmentControlsProps
  /** Shows a short visible label; the accessible name keeps the full action. */
  compact?: boolean
}) {
  const t = useTranslations("app.shell.taskPanel.edgeTreatment")
  const labels = {
    edges: t("pickGraphicalEdges"),
    faces: t("pickGraphicalFaces"),
    overrides: t("pickDirectionOverrides"),
  }
  const shortLabels = { edges: t("pickEdgesShort"), faces: t("pickFacesShort") }
  return (
    <Button
      id={`edge-treatment-pick-${kind}`}
      type="button"
      size={compact ? "xs" : "sm"}
      variant="outline"
      className={compact ? "min-w-0 aria-pressed:bg-accent aria-pressed:border-primary" : undefined}
      disabled={props.disabled}
      aria-label={compact ? labels[kind] : undefined}
      aria-pressed={props.pick?.kind === kind}
      aria-invalid={(kind === "edges" && Boolean(props.issues.references)) || undefined}
      onClick={(event) => props.onArm({ kind }, event.currentTarget)}
    >
      <Scan aria-hidden="true" />
      {compact && kind !== "overrides" ? (
        <span className="truncate">{shortLabels[kind]}</span>
      ) : (
        labels[kind]
      )}
    </Button>
  )
}

function CandidateChoice({
  props,
  candidate,
}: {
  props: PreparedTreatmentControlsProps
  candidate: EdgeTreatmentCandidate
}) {
  const t = useTranslations("app.shell.taskPanel.edgeTreatment")
  const body = props.options.find(({ id }) => id === candidate.optionId)?.label ?? ""
  const status = candidate.resolveStatus()
  return (
    <div className="grid gap-1">
      <Button
        type="button"
        variant="ghost"
        size="sm"
        className="justify-start"
        disabled={props.disabled || status !== "resolved"}
        onClick={() => props.onPick(candidate, props.pick ?? { kind: "edges" })}
      >
        {t("candidateLabel", { body, reference: candidate.label })}
      </Button>
      {status !== "resolved" && (
        <FieldError>
          {status === "ambiguous" ? props.copy.ambiguousEdge : props.copy.missingEdge}
        </FieldError>
      )}
    </div>
  )
}

function CandidateFallback({ props }: { props: PreparedTreatmentControlsProps }) {
  const t = useTranslations("app.shell.taskPanel.edgeTreatment")
  const [page, setPage] = useState(0)
  const [open, setOpen] = useState(false)
  // Once keyboard focus reveals the disclosure it stays in the layout for this pick. Hiding it
  // again on focus-out would shift the list under a pointer that is already pressing a row.
  const [revealed, setRevealed] = useState(false)
  const intent = props.pick?.kind
  const face = intent === "faces" || intent === "side-face"
  const restricted = intent === "side-face" || intent === "overrides"
  const choices = props.candidates.filter(
    (candidate) =>
      candidate.reference.kind === (face ? "face" : "edge") &&
      (!restricted || candidate.optionId === props.values.targetFeatureId),
  )
  const lastPage = Math.max(0, Math.ceil(choices.length / 32) - 1)
  const currentPage = Math.min(page, lastPage)
  return (
    <details
      className={cn(
        "rounded-md border p-2",
        revealed ? "not-sr-only" : "sr-only open:not-sr-only focus-within:not-sr-only",
      )}
      onFocus={() => setRevealed(true)}
      onToggle={(event) => setOpen(event.currentTarget.open)}
    >
      <summary className="font-medium cursor-pointer text-xs">{t("keyboardChoices")}</summary>
      <div className="mt-2 grid max-h-48 gap-1 overflow-y-auto">
        {choices.length === 0 && (
          <p role="status" className="text-xs text-muted-foreground">
            {t("noCandidates")}
          </p>
        )}
        {(open ? choices.slice(currentPage * 32, (currentPage + 1) * 32) : []).map((candidate) => (
          <CandidateChoice key={candidate.id} candidate={candidate} props={props} />
        ))}
      </div>
      {lastPage > 0 && (
        <div className="mt-2 flex items-center justify-between gap-1">
          <Button
            type="button"
            size="xs"
            variant="ghost"
            disabled={currentPage === 0}
            onClick={() => setPage(currentPage - 1)}
          >
            {t("previousCandidates")}
          </Button>
          <span className="text-xs">
            {t("candidatePage", { page: currentPage + 1, count: lastPage + 1 })}
          </span>
          <Button
            type="button"
            size="xs"
            variant="ghost"
            disabled={currentPage === lastPage}
            onClick={() => setPage(currentPage + 1)}
          >
            {t("nextCandidates")}
          </Button>
        </div>
      )}
    </details>
  )
}

function removeReference(
  props: PreparedTreatmentControlsProps,
  reference: ReturnType<typeof treatmentReferences>[number],
  candidate: EdgeTreatmentCandidate | undefined,
) {
  props.onChange({
    ...props.values,
    references: props.values.references.filter((ref) => !sameTreatmentReference(ref, reference)),
    targets: props.values.targets.filter(
      (target) =>
        !sameTreatmentReference(target.kind === "edge" ? target.edge : target.face, reference),
    ),
    directionOverrides: props.values.directionOverrides.filter(
      (ref) =>
        !sameTreatmentReference(ref, reference) &&
        !(candidate && props.resolution.matchesCandidate(ref, candidate)),
    ),
    variableRadii: withoutVariableRadius(props.values, reference),
  })
}

function SideFaceField({
  props,
  index,
  label,
  side,
}: {
  props: PreparedTreatmentControlsProps
  index: number
  label: string
  side: Extract<TreatmentValues["targets"][number], { kind: "edge" }>["sideFace"]
}) {
  const t = useTranslations("app.shell.taskPanel.edgeTreatment")
  const resolvedSide = side ? props.resolution.resolve(side, props.values.targetFeatureId) : null
  const sideLabel = resolvedSide?.status === "resolved" ? resolvedSide.candidate.label : null
  return (
    <>
      <Button
        type="button"
        variant="outline"
        size="content"
        // The base Button never shrinks; this long prompt must wrap inside the narrow row instead
        // of widening the scrolling list.
        className="min-w-0 flex-1 shrink justify-start py-1 text-left text-xs"
        disabled={props.disabled}
        aria-label={t("pickSideFace", { edge: label })}
        aria-pressed={props.pick?.kind === "side-face" && props.pick.index === index}
        onClick={(event) => props.onArm({ kind: "side-face", index }, event.currentTarget)}
      >
        <Scan aria-hidden="true" />
        {sideLabel ?? t("sideFaceRequired")}
      </Button>
      {side && (
        <Button
          type="button"
          variant="ghost"
          size="xs"
          disabled={props.disabled}
          onClick={() =>
            props.onChange({
              ...props.values,
              targets: props.values.targets.map((target, item) =>
                item === index && target.kind === "edge"
                  ? { kind: "edge", edge: target.edge }
                  : target,
              ),
            })
          }
        >
          {t("clearSideFace")}
        </Button>
      )}
    </>
  )
}

function EdgeOverrideCheckbox({
  props,
  label,
  candidate,
}: {
  props: PreparedTreatmentControlsProps
  label: string
  candidate: EdgeTreatmentCandidate | undefined
}) {
  const t = useTranslations("app.shell.taskPanel.edgeTreatment")
  return (
    <BooleanParameterField
      label={t("reverseEdge")}
      disabled={props.disabled || candidate?.resolveStatus() !== "resolved"}
      aria-label={t("reverseNamedEdge", { edge: label })}
      checked={props.values.directionOverrides.some(
        (ref) => candidate && props.resolution.matchesCandidate(ref, candidate),
      )}
      onChange={() => {
        if (candidate) props.onPick(candidate, { kind: "overrides" })
      }}
    />
  )
}

function SelectedEdgeDirection({
  props,
  index,
  label,
  candidate,
}: {
  props: PreparedTreatmentControlsProps
  index: number
  label: string
  candidate: EdgeTreatmentCandidate | undefined
}) {
  const target = props.values.targets[index]
  if (target?.kind !== "edge" || props.values.mode === "equal-distance") return null
  return (
    <>
      <div className="flex min-w-0 flex-wrap items-center gap-1">
        <SideFaceField props={props} index={index} label={label} side={target.sideFace} />
      </div>
      <EdgeOverrideCheckbox props={props} label={label} candidate={candidate} />
    </>
  )
}

type SelectedRowContext = {
  props: PreparedTreatmentControlsProps
  index: number
  v3: boolean
  label: string
  candidate: EdgeTreatmentCandidate | undefined
  reference: ReturnType<typeof treatmentReferences>[number]
}

function filletRadiusProps({ props, index, label, candidate, reference }: SelectedRowContext) {
  return {
    values: props.values,
    onChange: props.onChange,
    candidate,
    reference,
    label,
    index,
    disabled: props.disabled,
    defaultEndRadius: props.defaultEndRadius ?? props.values.distance,
    expressionDescription: props.copy.expressionDescription,
    suggestions: props.suggestions,
    issue: props.variableRadiusIssue?.(reference) ?? null,
  }
}

/** Compact controls shown on the row line: Fillet's Variable radius toggle. */
function SelectedRowInline(context: SelectedRowContext) {
  if (context.props.operation !== "fillet" || context.reference.kind !== "edge") return null
  return <FilletEdgeRadiusToggle {...filletRadiusProps(context)} />
}

/** Operation-specific details expanded under the row: Chamfer direction or Fillet radius law. */
function SelectedRowDetails(context: SelectedRowContext) {
  const { props, index, v3, label, candidate, reference } = context
  if (props.operation === "chamfer")
    return v3 ? (
      <SelectedEdgeDirection props={props} index={index} label={label} candidate={candidate} />
    ) : null
  if (reference.kind !== "edge") return null
  return <FilletEdgeRadiusDetails {...filletRadiusProps(context)} />
}

function SelectedRow({
  props,
  index,
  v3,
}: {
  props: PreparedTreatmentControlsProps
  index: number
  v3: boolean
}) {
  const reference = treatmentReferences(props.values, v3)[index]
  if (!reference) return null
  const resolved = props.resolution.resolve(reference, props.values.targetFeatureId)
  const candidate = resolved.status === "resolved" ? resolved.candidate : undefined
  const label = candidate?.label ?? props.copy.missingEdge
  const context = { props, index, v3, label, candidate, reference }
  return (
    <SelectedTargetRow
      label={label}
      resolved={candidate?.resolveStatus() === "resolved"}
      inline={<SelectedRowInline {...context} />}
      details={<SelectedRowDetails {...context} />}
      removeLabel={props.copy.removeEdgeLabel(label)}
      disabled={props.disabled}
      onRemove={() => removeReference(props, reference, candidate)}
    />
  )
}

/** Guidance for the selection block, shown in its information popover rather than inline. */
function SelectionHelp({ props, v3 }: { props: PreparedTreatmentControlsProps; v3: boolean }) {
  const t = useTranslations("app.shell.taskPanel.edgeTreatment")
  return (
    <>
      <span className="block">
        {v3 ? t("selectedTargetsDescription") : props.copy.selectedEdgesDescription}
      </span>
      {v3 && props.operation === "chamfer" && (
        <span className="block">{t("incidenceValidation")}</span>
      )}
      {props.operation === "fillet" && <FilletSelectionHelp values={props.values} />}
    </>
  )
}

/** One header line: live count, section help and a compact Clear action. */
function SelectionHeading({
  props,
  v3,
  count,
  legend,
  helpId,
}: {
  props: PreparedTreatmentControlsProps
  v3: boolean
  count: number
  legend: string
  helpId: string
}) {
  const t = useTranslations("app.shell.taskPanel.edgeTreatment")
  return (
    <>
      {/* The All/Selected control already shows this name; keep it for assistive technology. */}
      <legend className="sr-only">{legend}</legend>
      <div className="flex min-h-6 min-w-0 items-center gap-1">
        <p
          role="status"
          aria-live="polite"
          aria-atomic="true"
          className="min-w-0 truncate text-xs font-medium"
        >
          {v3 ? t("selectedTargetCount", { count }) : props.copy.selectedEdgeCount(count)}
        </p>
        <FieldHelp label={legend} descriptionId={helpId}>
          <SelectionHelp props={props} v3={v3} />
        </FieldHelp>
        {count > 0 && (
          <Button
            type="button"
            variant="ghost"
            size="xs"
            className="ml-auto shrink-0"
            disabled={props.disabled}
            onClick={() => props.onChange(clearTreatmentSelection(props.values))}
          >
            {props.copy.clearEdges}
          </Button>
        )}
      </div>
    </>
  )
}

function SelectedTargets({ props }: { props: PreparedTreatmentControlsProps }) {
  const t = useTranslations("app.shell.taskPanel.edgeTreatment")
  const helpId = useId()
  if (props.values.scope !== "selected") return null
  const v3 = props.v3
  const references = treatmentReferences(props.values, v3)
  const legend = v3 ? t("selectedTargets") : props.copy.selectedEdges
  const unavailable = props.candidates.filter(
    (candidate) => candidate.reference.kind === "edge" && !candidate.edgePolyline,
  ).length
  return (
    <fieldset className="grid min-w-0 gap-1.5" aria-label={legend} aria-describedby={helpId}>
      <SelectionHeading
        props={props}
        v3={v3}
        count={references.length}
        legend={legend}
        helpId={helpId}
      />
      <div className="grid grid-cols-2 gap-1">
        <PickButton kind="edges" props={props} compact />
        <PickButton kind="faces" props={props} compact />
      </div>
      {unavailable > 0 && (
        <p className="text-xs text-muted-foreground">
          {t("missingPolylines", { count: unavailable })}
        </p>
      )}
      <CandidateFallback key={JSON.stringify(props.pick)} props={props} />
      {references.length > 0 && (
        <SelectedTargetList>
          {references.map((reference, index) => (
            <SelectedRow
              key={treatmentReferenceKey(reference)}
              props={props}
              index={index}
              v3={v3}
            />
          ))}
        </SelectedTargetList>
      )}
      {props.issues.references && <FieldError>{props.issues.references}</FieldError>}
      {/* Rows show their own law issue; keep the summary only when no listed row can. */}
      {props.operation === "fillet" &&
        props.issues.variableRadii &&
        !references.some((reference) => props.variableRadiusIssue?.(reference)) && (
          <FieldError>{props.issues.variableRadii}</FieldError>
        )}
    </fieldset>
  )
}

function ChamferControls({ props }: { props: PreparedTreatmentControlsProps }) {
  const t = useTranslations("app.shell.taskPanel.edgeTreatment")
  if (props.operation !== "chamfer") return null
  const values = props.values
  return (
    <fieldset className="grid gap-2">
      <legend className="text-xs font-medium">{t("chamferControls")}</legend>
      <ChoiceField
        presentation="auto"
        label={t("modeLabel")}
        value={values.mode}
        disabled={props.disabled}
        onValueChange={(choice) => {
          const mode =
            choice === "two-distances"
              ? "two-distances"
              : choice === "distance-angle"
                ? "distance-angle"
                : "equal-distance"
          props.onChange({
            ...values,
            mode,
            scope: "selected",
            ...(mode === "equal-distance" ? { flip: false, directionOverrides: [] } : {}),
          })
        }}
        options={[
          { value: "equal-distance", label: t("modeEqual") },
          { value: "two-distances", label: t("modeTwo") },
          { value: "distance-angle", label: t("modeAngle") },
        ]}
      />
      {values.mode === "two-distances" && (
        <LengthExpressionField
          id="edge-treatment-secondDistance"
          name="secondDistance"
          label={t("secondDistance")}
          description={props.copy.expressionDescription}
          value={values.secondDistance}
          error={props.issues.secondDistance}
          suggestions={props.suggestions}
          onValueChange={(secondDistance) => props.onChange({ ...values, secondDistance })}
        />
      )}
      {values.mode === "distance-angle" && (
        <VariableExpressionField
          id="edge-treatment-angle"
          name="angle"
          label={t("angleLabel")}
          value={values.angle}
          error={props.issues.angle}
          suggestions={props.suggestions}
          description={t("angleDescription")}
          onValueChange={(angle) => props.onChange({ ...values, angle })}
        />
      )}
      <ChoiceField
        presentation="auto"
        label={t("measurementLabel")}
        value={values.measurement}
        disabled={props.disabled}
        onValueChange={(choice) =>
          props.onChange({
            ...values,
            scope: "selected",
            measurement: choice === "tangent" ? "tangent" : "offset",
          })
        }
        options={[
          { value: "offset", label: t("measurementOffset") },
          { value: "tangent", label: t("measurementTangent") },
        ]}
      />
      <BooleanParameterField
        label={t("tangentPropagation")}
        description={t("tangentPropagationDescription")}
        checked={values.tangentPropagation}
        disabled={props.disabled}
        onChange={(event) =>
          props.onChange({
            ...values,
            scope: "selected",
            tangentPropagation: event.currentTarget.checked,
          })
        }
      />
      <BooleanParameterField
        label={t("flipDirection")}
        checked={values.flip}
        disabled={props.disabled || values.mode === "equal-distance"}
        onChange={(event) => props.onChange({ ...values, flip: event.currentTarget.checked })}
      />
      {values.mode !== "equal-distance" && <PickButton kind="overrides" props={props} />}
      {values.directionOverrides.length > 0 && (
        <div className="flex flex-wrap items-center gap-1">
          <p className="text-xs">
            {t("overrideCount", { count: values.directionOverrides.length })}
          </p>
          <Button
            type="button"
            size="xs"
            variant="ghost"
            disabled={props.disabled}
            onClick={() => props.onChange({ ...values, directionOverrides: [] })}
          >
            {t("clearOverrides")}
          </Button>
        </div>
      )}
    </fieldset>
  )
}

function SwitchTreatment({
  operation,
  onSwitch,
}: {
  operation: EdgeTreatmentOperation
  onSwitch: () => void
}) {
  const t = useTranslations("app.shell.taskPanel.edgeTreatment")
  const form = useFormContext()
  return (
    <form.Subscribe selector={(state) => state.isSubmitting}>
      {(pending) => (
        <div className="grid gap-1">
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={pending}
            aria-describedby="edge-switch-help"
            onClick={onSwitch}
          >
            {operation === "fillet" ? t("switchToChamfer") : t("switchToFillet")}
          </Button>
          <p id="edge-switch-help" className="text-xs text-muted-foreground">
            {t("switchHelp")}
          </p>
        </div>
      )}
    </form.Subscribe>
  )
}

export function EdgeTreatmentControls(input: TreatmentControlsProps) {
  const resolution = useMemo(
    () => prepareTreatmentReferenceResolution(input.candidates),
    [input.candidates],
  )
  const props = { ...input, resolution }
  const selectedIntent = useRef<TreatmentValues | null>(input.initialSelected ?? null)
  const allUnavailable = edgeTreatmentRequiresV3(
    props.options.find(({ id }) => id === props.values.targetFeatureId),
  )
  return (
    <>
      {props.onSwitchOperation && !props.disabled && (
        <SwitchTreatment
          operation={props.operation}
          onSwitch={() =>
            props.onSwitchOperation?.(transferTreatment(props.values, selectedIntent.current))
          }
        />
      )}
      {props.values.scope === "all" ? (
        <ReferencePickField
          id="edge-treatment-target"
          name="targetFeatureId"
          label={props.copy.target}
          description={props.copy.targetDescription}
          placeholder={props.copy.missingTarget}
          value={props.values.targetFeatureId}
          options={props.options.map(({ id, label }) => ({ value: id, label }))}
          candidates={exactBodyPickCandidates(props.options)}
          required
          disabled={props.disabled}
          error={props.issues.targetFeatureId}
          onValueChange={(value) =>
            props.onChange(
              value === props.values.targetFeatureId
                ? props.values
                : clearTreatmentSelection(props.values, value),
            )
          }
        />
      ) : (
        <div className="grid gap-1">
          <dl className="flex min-w-0 gap-2 text-xs text-muted-foreground">
            <dt>{props.copy.target}</dt>
            <dd data-edge-treatment-body className="min-w-0 truncate">
              {props.options.find(({ id }) => id === props.values.targetFeatureId)?.label ??
                props.copy.missingTarget}
            </dd>
          </dl>
          {props.issues.targetFeatureId && <FieldError>{props.issues.targetFeatureId}</FieldError>}
        </div>
      )}
      <ChoiceField
        label={props.copy.scopeLabel}
        name="scope"
        value={props.values.scope}
        disabled={props.disabled}
        options={[
          { value: "all", label: props.copy.allEdges, disabled: allUnavailable },
          { value: "selected", label: props.copy.selectedEdges },
        ]}
        onValueChange={(scope) => {
          if ((scope !== "all" && scope !== "selected") || scope === props.values.scope) return
          if (scope === "all") selectedIntent.current = props.values
          props.onChange(withTreatmentScope(props.values, scope, selectedIntent.current))
        }}
      />
      <SelectedTargets props={props} />
      <LengthExpressionField
        id="edge-treatment-distance"
        name="distance"
        value={props.values.distance}
        label={props.copy.distance}
        description={props.copy.expressionDescription}
        error={props.issues.distance}
        suggestions={props.suggestions}
        onValueChange={(distance) => props.onChange({ ...props.values, distance })}
      />
      <ChamferControls props={props} />
    </>
  )
}
