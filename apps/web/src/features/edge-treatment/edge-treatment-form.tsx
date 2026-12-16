import {
  type FeatureId,
  type FeatureRecord,
  featureIdSchema,
  type VariableDefinition,
} from "@vibeshape/domain"
import { useTranslations } from "@vibeshape/i18n"
import { Alert } from "@vibeshape/ui/components/alert"
import { Form } from "@vibeshape/ui/integrations/tanstack-form"
import { type KeyboardEvent, type RefObject, useEffect, useMemo, useRef, useState } from "react"
import { TaskPanelContentProvider } from "../../components/task-panel-layout"
import type { FeatureMutationResult } from "../../document/document-controller"
import { defaultLengthExpression } from "../../document/document-display-units"
import { useReferencePicking } from "../../shell/reference-pick-context"
import { cadFormValidationLogic, useCadForm } from "../part-design/cad-form"
import { isFeaturePreviewReady } from "../part-design/feature-preview-readiness"
import { ParameterPanel, type ParameterPanelCopy } from "../part-design/parameter-panel"
import {
  parsePrimitiveLengthExpression,
  submitFeatureMutation,
} from "../part-design/primitive-form"
import { featureActionLabel, TaskPanelFormActions } from "../part-design/task-panel-form-actions"
import { useDebouncedFeaturePreview } from "../part-design/use-debounced-feature-preview"
import { useParameterFormState } from "../part-design/use-parameter-form-state"
import type { FeaturePreviewState } from "../preview/use-feature-preview"
import type { EdgeTreatmentPreselection } from "./edge-treatment-activation"
import {
  type EdgeTreatmentCandidate,
  type EdgeTreatmentGeometry,
  edgeTreatmentCandidates,
} from "./edge-treatment-candidates"
import { EdgeTreatmentControls } from "./edge-treatment-controls"
import {
  initialTreatmentValues,
  promoteTreatmentTargets,
  type TreatmentTransfer,
  type TreatmentValues,
  treatmentFeature,
  treatmentUsesV3,
  treatmentVariableRadiusIssue,
  withTreatmentScope,
} from "./edge-treatment-model"
import { type EdgeTreatmentTargetOption, edgeTreatmentOptionOwner } from "./edge-treatment-options"
import {
  applyTreatmentPick,
  type EdgeTreatmentPick,
  type EdgeTreatmentPickingContext,
  type EdgeTreatmentPickRequest,
} from "./edge-treatment-picking"

export type { EdgeTreatmentTargetOption } from "./edge-treatment-options"
export type {
  EdgeTreatmentPickingContext,
  EdgeTreatmentPickRequest,
} from "./edge-treatment-picking"

export type EdgeTreatmentOperation = "fillet" | "chamfer"

export type EdgeTreatmentFormCopy = ParameterPanelCopy &
  Readonly<{
    scopeLabel: string
    allEdges: string
    selectedEdges: string
    selectedEdgesDescription: string
    selectedEdgeCount: (count: number) => string
    edgeLabel: (ordinal: number) => string
    removeEdge: string
    removeEdgeLabel: (edge: string) => string
    clearEdges: string
    pickEdges: string
    missingEdge: string
    ambiguousEdge: string
    distance: string
    expressionDescription: string
    invalidDimension: string
    invalidExpression: string
    invalidRange: string
    missingTarget: string
    saveFailed: string
    staleRevision: string
    submit: string
    target: string
    targetDescription: string
    validationSummary: string
  }>

export type EdgeTreatmentFormMode =
  | Readonly<{
      kind: "create"
      createFeatureId: () => FeatureId
      featureLabel: string
      targetFeatureId?: FeatureId | null | undefined
      edgeSelection?: EdgeTreatmentPreselection | undefined
      treatmentTransfer?: TreatmentTransfer
    }>
  | Readonly<{
      kind: "edit"
      feature: FeatureRecord
    }>

export type EdgeTreatmentFormProps = Readonly<{
  baseRevision: number
  copy: EdgeTreatmentFormCopy
  disabled?: boolean
  mode: EdgeTreatmentFormMode
  onSwitchOperation?: ((transfer: TreatmentTransfer) => void) | undefined
  onCancel: () => void
  onPreviewChange?: ((feature: FeatureRecord | null) => void) | undefined
  onSave: (baseRevision: number, feature: FeatureRecord) => Promise<FeatureMutationResult>
  onSaved: () => void
  operation: EdgeTreatmentOperation
  options: readonly EdgeTreatmentTargetOption[]
  topologyCandidates?: readonly EdgeTreatmentGeometry[]
  pickingRequest?: EdgeTreatmentPickRequest | null
  onPickingContextChange?: ((context: EdgeTreatmentPickingContext | null) => void) | undefined
  previewStatus?: FeaturePreviewState["status"] | undefined
  previewDiagnostic?: string | undefined
  variables: readonly VariableDefinition[]
}>

type FormState = ReturnType<typeof useParameterFormState>
function TreatmentPreview({
  feature,
  onChange,
}: {
  feature: FeatureRecord | null
  onChange: (feature: FeatureRecord | null) => void
}) {
  useDebouncedFeaturePreview({ preview: feature, onPreviewChange: onChange, immediate: true })
  return null
}

function treatmentValidationCopy(
  copy: EdgeTreatmentFormCopy,
  t: ReturnType<typeof useTranslations<"app.shell.taskPanel.edgeTreatment">>,
) {
  return {
    ...copy,
    missingCatalogue: t("missingCatalogue"),
    missingSideFace: t("sideFaceRequired"),
    planarOnly: t("planarOnly"),
    plainContourOnly: t("plainContourOnly"),
    invalidAngle: t("invalidAngle"),
    invalidAdvancedRange: t("invalidAdvancedRange"),
    variableRadiusEqual: t("fillet.variableRadiusEqual"),
    variableRadiusClosed: t("fillet.variableRadiusClosed"),
  }
}

function useTreatmentFields(
  props: EdgeTreatmentFormProps,
  values: TreatmentValues,
  featureId: FeatureId,
  state: FormState,
  formElement: RefObject<HTMLFormElement | null>,
  onChange: (value: TreatmentValues) => void,
  candidates: readonly EdgeTreatmentCandidate[],
) {
  const t = useTranslations("app.shell.taskPanel.edgeTreatment")
  const sharedPicker = useReferencePicking()
  const [pick, setPick] = useState<EdgeTreatmentPick | null>({ kind: "edges" })
  const [pickIssue, setPickIssue] = useState<string | null>(null)
  const returnFocus = useRef<HTMLButtonElement | null>(null)
  const lastSequence = useRef<number | null>(null)
  useEffect(() => {
    if (props.disabled || values.scope !== "selected") return
    const button = formElement.current?.querySelector<HTMLButtonElement>(
      "#edge-treatment-pick-edges",
    )
    button?.focus()
    returnFocus.current = button ?? null
  }, [featureId, props.disabled, values.scope, formElement])
  const context = {
    featureId,
    mode: props.mode,
    operation: props.operation,
    options: props.options,
    candidates,
    variables: props.variables,
    unit: state.displayUnits.length,
    copy: treatmentValidationCopy(props.copy, t),
  }
  const parsed = treatmentFeature(values, context)
  const normalize = (next: TreatmentValues) => {
    const option = props.options.find(({ id }) => id === next.targetFeatureId)
    return treatmentUsesV3(next, option, props.mode, props.operation)
      ? promoteTreatmentTargets(next, candidates)
      : next
  }
  const apply = (request: EdgeTreatmentPickRequest) => {
    const result = applyTreatmentPick(values, request, candidates, props.options)
    if ("issue" in result) {
      const labels = {
        ambiguous: props.copy.ambiguousEdge,
        missing: props.copy.missingEdge,
        "wrong-body": t("sideFaceWrongBody"),
        limit: t("selectionLimit"),
      }
      setPickIssue(labels[result.issue])
      return
    }
    setPickIssue(null)
    state.clearSubmissionErrors()
    onChange(normalize(result.values))
  }
  useEffect(() => {
    const option = props.options.find(({ id }) => id === values.targetFeatureId)
    const owner = featureIdSchema.safeParse(edgeTreatmentOptionOwner(option))
    props.onPickingContextChange?.({
      featureId,
      targetFeatureId: owner.success ? owner.data : null,
      targetOptionId: values.targetFeatureId,
      references: values.references,
      scope: values.scope,
      options: props.options,
      targets: values.targets,
      directionOverrides: values.directionOverrides,
      pick: props.disabled ? null : pick,
    })
  }, [
    featureId,
    props.disabled,
    props.onPickingContextChange,
    props.options,
    values.references,
    values.targets,
    values.directionOverrides,
    values.scope,
    values.targetFeatureId,
    pick,
  ])
  useEffect(
    () => () => props.onPickingContextChange?.(null),
    [featureId, props.onPickingContextChange],
  )
  useEffect(() => {
    const request = props.pickingRequest
    if (!request || request.featureId !== featureId || lastSequence.current === request.sequence)
      return
    lastSequence.current = request.sequence
    if (props.disabled || values.scope !== "selected") return
    apply(request)
  }, [props.pickingRequest, props.disabled, featureId, values, candidates, props.options])
  const onEscape = (event: KeyboardEvent<HTMLFormElement>) => {
    if (
      event.key !== "Escape" ||
      event.defaultPrevented ||
      event.nativeEvent.isComposing ||
      sharedPicker?.activeOwner ||
      !pick
    )
      return
    event.preventDefault()
    event.stopPropagation()
    setPick(null)
    returnFocus.current?.focus()
  }
  return {
    candidates,
    context,
    parsed,
    pick,
    pickIssue,
    onEscape,
    onArm: (next: EdgeTreatmentPick, element: HTMLButtonElement) => {
      element.focus()
      returnFocus.current = element
      setPick((current) => (JSON.stringify(current) === JSON.stringify(next) ? null : next))
      setPickIssue(null)
    },
    onPick: (candidate: (typeof candidates)[number], intent: EdgeTreatmentPick) =>
      apply({
        featureId,
        sequence: 0,
        reference: candidate.reference,
        optionId: candidate.optionId,
        pick: intent,
      }),
    change: (next: TreatmentValues) => {
      state.clearSubmissionErrors()
      setPickIssue(null)
      onChange(normalize(next))
    },
  }
}

/** A variable radius starts at the constant radius; twice that size is a buildable end default. */
function doubledRadius(raw: string, variables: readonly VariableDefinition[], state: FormState) {
  const unit = state.displayUnits.length
  const parsed = parsePrimitiveLengthExpression(raw, variables, invalidLengthCopy, () => true, unit)
  return defaultLengthExpression(parsed.ok ? parsed.quantity.value * 2 : 2, unit)
}
const invalidLengthCopy = { invalidExpression: "", invalidDimension: "", invalidRange: "" }

/** Live V3 feedback explains a picked target; an empty selection is not an error before submit. */
function liveSelectionIssue(
  v3: boolean,
  values: TreatmentValues,
  parsed: ReturnType<typeof treatmentFeature>,
) {
  if (!v3 || parsed.ok || (values.targets.length === 0 && values.references.length === 0))
    return undefined
  return parsed.issues.references
}

function TreatmentFields({
  props,
  values,
  featureId,
  state,
  initialSelected,
  submitIssues,
  formElement,
  onChange,
  setEscape,
  candidates,
}: {
  props: EdgeTreatmentFormProps
  values: TreatmentValues
  featureId: FeatureId
  state: FormState
  initialSelected: TreatmentValues | null
  submitIssues: Readonly<Record<string, string | undefined>>
  formElement: RefObject<HTMLFormElement | null>
  onChange: (values: TreatmentValues) => void
  setEscape: (handler: ((event: KeyboardEvent<HTMLFormElement>) => void) | null) => void
  candidates: readonly EdgeTreatmentCandidate[]
}) {
  const fields = useTreatmentFields(
    props,
    values,
    featureId,
    state,
    formElement,
    onChange,
    candidates,
  )
  useEffect(() => {
    setEscape(fields.onEscape)
    return () => setEscape(null)
  }, [fields.onEscape, setEscape])
  const option = props.options.find(({ id }) => id === values.targetFeatureId)
  const v3 = treatmentUsesV3(values, option, props.mode, props.operation)
  const live = liveSelectionIssue(v3, values, fields.parsed)
  const issues = { ...submitIssues, ...(live ? { references: live } : {}) }
  return (
    <>
      {props.onPreviewChange && (
        <TreatmentPreview
          feature={fields.parsed.ok ? fields.parsed.feature : null}
          onChange={props.onPreviewChange}
        />
      )}
      {fields.pickIssue && <Alert>{fields.pickIssue}</Alert>}
      <EdgeTreatmentControls
        initialSelected={initialSelected}
        onSwitchOperation={props.mode.kind === "create" ? props.onSwitchOperation : undefined}
        v3={v3}
        values={values}
        onChange={fields.change}
        candidates={fields.candidates}
        options={props.options}
        operation={props.operation}
        copy={props.copy}
        issues={issues}
        // Once the group reports a law issue, each row names its own failing field.
        variableRadiusIssue={
          submitIssues.variableRadii
            ? (reference) => treatmentVariableRadiusIssue(values, reference, fields.context)
            : undefined
        }
        disabled={Boolean(props.disabled)}
        suggestions={state.suggestions}
        pick={fields.pick}
        onArm={fields.onArm}
        onPick={fields.onPick}
        {...(props.operation === "fillet"
          ? { defaultEndRadius: doubledRadius(values.distance, props.variables, state) }
          : {})}
      />
    </>
  )
}

export function EdgeTreatmentForm(props: EdgeTreatmentFormProps) {
  const t = useTranslations("app.shell.taskPanel.edgeTreatment")
  const state = useParameterFormState(props.variables)
  const [initial] = useState(() => {
    const values = initialTreatmentValues(
      props.mode,
      props.operation,
      props.options,
      state.displayUnits.length,
    )
    const selected = props.mode.kind === "create" && values.scope === "all" ? values : null
    return {
      featureId: props.mode.kind === "edit" ? props.mode.feature.id : props.mode.createFeatureId(),
      selected,
      values: selected ? withTreatmentScope(values, "all", null) : values,
    }
  })
  const formElement = useRef<HTMLFormElement>(null)
  useEffect(() => {
    // All edges has no pick button to receive focus after the tool changes.
    if (initial.selected)
      formElement.current?.querySelector<HTMLInputElement>("#edge-treatment-distance")?.focus()
  }, [initial])
  const escapeHandler = useRef<((event: KeyboardEvent<HTMLFormElement>) => void) | null>(null)
  const candidates = useMemo(
    () =>
      edgeTreatmentCandidates(props.options, props.topologyCandidates ?? [], (kind, ordinal) =>
        kind === "edge" ? props.copy.edgeLabel(ordinal) : t("faceLabel", { ordinal }),
      ),
    [props.options, props.topologyCandidates, props.copy.edgeLabel, t],
  )
  const parseDraft = (draft: TreatmentValues) => {
    return treatmentFeature(draft, {
      featureId: initial.featureId,
      mode: props.mode,
      operation: props.operation,
      options: props.options,
      candidates,
      variables: props.variables,
      unit: state.displayUnits.length,
      copy: treatmentValidationCopy(props.copy, t),
    })
  }
  const form = useCadForm({
    validationLogic: cadFormValidationLogic,
    defaultValues: { draft: initial.values },
    validators: {
      onDynamic: ({ value }) => {
        const result = parseDraft(value.draft)
        return result.ok
          ? undefined
          : { form: props.copy.validationSummary, fields: { draft: result.issues } }
      },
    },
    onSubmit: async ({ value }) => {
      if (props.disabled || !isFeaturePreviewReady(props.previewStatus)) return
      const result = parseDraft(value.draft)
      if (!result.ok) return
      state.setMessage(null)
      try {
        await submitFeatureMutation({
          baseRevision: props.baseRevision,
          copy: props.copy,
          feature: result.feature,
          onSave: props.onSave,
          onSaved: props.onSaved,
          setMessage: state.setMessage,
        })
      } catch {
        state.setMessage(props.copy.saveFailed)
      }
    },
  })
  return (
    <Form
      ref={formElement}
      form={form}
      aria-label={props.copy.title}
      className="flex min-h-0 min-w-0 flex-1 flex-col gap-0 overflow-hidden"
      onKeyDown={(event) => escapeHandler.current?.(event)}
    >
      <TaskPanelContentProvider content={<form.FormError />}>
        <ParameterPanel
          previewStatus={props.previewStatus}
          copy={{
            ...props.copy,
            previewLoading: t("previewLoading"),
            previewProgress: t("previewProgress"),
          }}
          disabled={Boolean(props.disabled)}
          legend={props.copy.scopeLabel}
          message={
            state.message ??
            (props.previewStatus === "error"
              ? (props.previewDiagnostic ?? t(`${props.operation}.previewFailed`))
              : null)
          }
          actions={
            <TaskPanelFormActions
              acceptLabel={featureActionLabel(props.mode.kind, props.copy.submit)}
              ariaLabel={props.copy.title}
              cancelLabel={props.copy.cancel}
              disabled={Boolean(props.disabled)}
              onCancel={props.onCancel}
              previewStatus={props.previewStatus}
            />
          }
        >
          <form.Field name="draft">
            {(field) => (
              <TreatmentFields
                props={props}
                values={field.state.value}
                featureId={initial.featureId}
                state={state}
                initialSelected={initial.selected}
                submitIssues={field.state.meta.errors[0] ?? {}}
                formElement={formElement}
                candidates={candidates}
                onChange={field.handleChange}
                setEscape={(handler) => {
                  escapeHandler.current = handler
                }}
              />
            )}
          </form.Field>
        </ParameterPanel>
      </TaskPanelContentProvider>
    </Form>
  )
}
