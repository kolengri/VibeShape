import {
  authoredHoleFeatureType,
  createAngleQuantity,
  createLengthQuantity,
  createScalarQuantity,
  evaluateExpression,
  evaluateVariableDefinitions,
  expectedHoleDependencyIds,
  type FeatureId,
  type FeatureRecord,
  featureRecordSchema,
  type HolePattern,
  holeFeatureParametersSchema,
  holeFeatureParametersV2Schema,
  holeFeatureParametersV3Schema,
  holeFeatureParametersV4Schema,
  holeFeatureParametersV5Schema,
  holePatternDirectionSchema,
  holePatternSchema,
  holeTipAngleSchema,
  MAX_SKETCH_PATTERN_INSTANCES,
  readHoleBodyTarget,
  readHoleFeatureParameters,
  type SketchEntityId,
  type SketchRecord,
  type VariableDefinition,
} from "@vibeshape/domain"
import { useFormatter, useTranslations } from "@vibeshape/i18n"
import { Button } from "@vibeshape/ui/components/button"
import { FieldError } from "@vibeshape/ui/components/field"
import { Form, useFieldContext, useFieldError } from "@vibeshape/ui/integrations/tanstack-form"
import { useEffect, useId, useRef, useState } from "react"
import { TaskPanelContentProvider } from "../../components/task-panel-layout"
import type { FeatureMutationResult } from "../../document/document-controller"
import {
  defaultAngleExpression,
  defaultLengthExpression,
  formatDisplayLength,
  normalizeExpressionWithDisplayUnit,
} from "../../document/document-display-units"
import { bodyReferencePickCandidate } from "../part-design/body-reference-picking"
import { cadFormValidationLogic, useCadForm } from "../part-design/cad-form"
import { isFeaturePreviewReady } from "../part-design/feature-preview-readiness"
import { ParameterPanel, type ParameterPanelCopy } from "../part-design/parameter-panel"
import {
  parsePrimitiveLengthExpression,
  quantityExpression,
  submitFeatureMutation,
} from "../part-design/primitive-form"
import { featureActionLabel, TaskPanelFormActions } from "../part-design/task-panel-form-actions"
import { useDebouncedFeaturePreview } from "../part-design/use-debounced-feature-preview"
import { useParameterFormState } from "../part-design/use-parameter-form-state"
import type { FeaturePreviewState } from "../preview/use-feature-preview"
import { FitHolePresets } from "../variables/fit-hole-presets"
import { type HoleTargetBodyOption, holeTargetBodyKey } from "./hole-target-body"

export type HoleFormCopy = ParameterPanelCopy &
  Readonly<{
    sketch: string
    sketchDescription: string
    target: string
    targetDescription: string
    points: string
    pointsDescription: string
    pointLabel: (ordinal: number, id: string) => string
    removePoint: string
    noPoints: string
    missingPoint: string
    missingSketch: string
    missingTarget: string
    diameter: string
    depth: string
    expressionDescription: string
    direction: string
    forward: string
    reverse: string
    extent: string
    blind: string
    throughAll: string
    treatment: string
    simple: string
    counterbore: string
    countersink: string
    recessDiameter: string
    recessDepth: string
    includedAngle: string
    angleDescription: string
    invalidRecess: string
    depthDescription: string
    drillPoint: string
    drillPointDescription: string
    tipAngle: string
    tipAngleDescription: string
    invalidTipAngle: string
    invalidExpression: string
    invalidDimension: string
    invalidRange: string
    validationSummary: string
    saveFailed: string
    staleRevision: string
    missingTargetRole?: string
    incompatibleTarget?: string
    submit: string
  }>

export type HoleTargetOption = HoleTargetBodyOption
export type HoleFormMode =
  | Readonly<{ kind: "create"; createFeatureId: () => FeatureId; featureLabel: string }>
  | Readonly<{ kind: "edit"; feature: FeatureRecord }>
export type HolePickingRequest = Readonly<{
  requestId: number
  featureId: FeatureId
  sketchId: SketchRecord["id"]
  pointId: SketchEntityId
}>
export type HolePickingContext = Readonly<{
  featureId: FeatureId
  sketchId: SketchRecord["id"]
  pointIds: readonly SketchEntityId[]
}>
export type HoleFormProps = Readonly<{
  baseRevision: number
  copy: HoleFormCopy
  disabled?: boolean
  mode: HoleFormMode
  sketches: readonly SketchRecord[]
  options: readonly HoleTargetOption[]
  variables: readonly VariableDefinition[]
  onCancel: () => void
  onSave: (baseRevision: number, feature: FeatureRecord) => Promise<FeatureMutationResult>
  onSaved: () => void
  onPreviewChange?: (feature: FeatureRecord | null) => void
  previewStatus?: FeaturePreviewState["status"]
  pickingRequest?: HolePickingRequest | null
  onPickingContextChange?: (context: HolePickingContext | null) => void
}>

type Values = {
  sketchId: string
  targetBodyKey: string
  pointIds: readonly SketchEntityId[]
  diameter: string
  depth: string
  direction: "forward" | "reverse"
  extent: "blind" | "through-all"
  treatment: "simple" | "counterbore" | "countersink"
  recessDiameter: string
  recessDepth: string
  includedAngle: string
  drillPoint: boolean
  tipAngle: string
  patternEnabled: boolean
  patternSecond: boolean
  patternFirstCount: string
  patternFirstPitch: string
  patternFirstAngle: string
  patternSecondCount: string
  patternSecondPitch: string
  patternSecondAngle: string
}

type ParseContext = Pick<HoleFormProps, "mode" | "sketches" | "options" | "variables" | "copy"> & {
  featureId: FeatureId
  displayUnit: Parameters<typeof defaultLengthExpression>[1]
  angleUnit: Parameters<typeof defaultAngleExpression>[1]
  patternT: ReturnType<typeof useTranslations<"app.shell.taskPanel.hole.pattern">>
}

function patternInitialValues(
  displayUnit: ParseContext["displayUnit"],
  axisUnit: ParseContext["angleUnit"],
  pattern?: HolePattern,
) {
  const first = pattern?.first
  const second = pattern?.second
  return {
    patternEnabled: pattern !== undefined,
    patternSecond: second !== undefined,
    patternFirstCount: first?.count.source.expression ?? String(first?.count.value ?? 3),
    patternFirstPitch: first
      ? quantityExpression(first.pitch)
      : defaultLengthExpression(20, displayUnit),
    patternFirstAngle: patternAngleExpression(first, 0, axisUnit),
    patternSecondCount: second?.count.source.expression ?? String(second?.count.value ?? 2),
    patternSecondPitch: second
      ? quantityExpression(second.pitch)
      : defaultLengthExpression(20, displayUnit),
    patternSecondAngle: patternAngleExpression(second, Math.PI / 2, axisUnit),
  }
}

function patternAngleExpression(
  direction: HolePattern["first"] | undefined,
  fallback: number,
  unit: ParseContext["angleUnit"],
) {
  if (!direction) return defaultAngleExpression(fallback, unit)
  const { source } = direction.angle
  return source.expression ?? `${source.value} ${source.unit}`
}

function initialValues(context: ParseContext): Values {
  return context.mode.kind === "edit" ? editInitialValues(context) : createInitialValues(context)
}

function holeRecessValues(
  parsed: NonNullable<ReturnType<typeof readHoleFeatureParameters>>,
  displayUnit: ParseContext["displayUnit"],
) {
  return {
    treatment: "treatment" in parsed ? parsed.treatment.kind : "simple",
    recessDiameter:
      "treatment" in parsed && parsed.treatment.kind !== "simple"
        ? quantityExpression(parsed.treatment.diameter)
        : defaultLengthExpression(10, displayUnit),
    recessDepth:
      "treatment" in parsed && parsed.treatment.kind === "counterbore"
        ? quantityExpression(parsed.treatment.depth)
        : defaultLengthExpression(2, displayUnit),
    includedAngle:
      "treatment" in parsed && parsed.treatment.kind === "countersink"
        ? (parsed.treatment.angle.source.expression ??
          `${parsed.treatment.angle.source.value} ${parsed.treatment.angle.source.unit}`)
        : "90 deg",
  }
}
const DEFAULT_TIP_ANGLE = "118 deg"

function holeDrillPointValues(parsed: NonNullable<ReturnType<typeof readHoleFeatureParameters>>) {
  if (!("tipAngle" in parsed)) return { drillPoint: false, tipAngle: DEFAULT_TIP_ANGLE }
  const { source, value } = parsed.tipAngle
  return {
    // A saved flat (180 degree) point reopens unchecked and still saves as version 4.
    drillPoint: Math.abs(value - Math.PI) > 1e-12 || source.expression !== null,
    tipAngle: source.expression ?? `${source.value} ${source.unit}`,
  }
}
function editInitialValues({ mode, displayUnit, angleUnit }: ParseContext): Values {
  if (mode.kind !== "edit") throw new Error("Expected edit mode")
  const parsed = readHoleFeatureParameters(mode.feature)
  if (!parsed) throw new Error("Invalid Hole parameters")
  const target = readHoleBodyTarget(mode.feature)
  return {
    sketchId: parsed.sketchId,
    targetBodyKey: holeTargetBodyKey(
      target?.featureId ?? mode.feature.dependencies[0] ?? "",
      target?.outputRole,
    ),
    pointIds: parsed.pointIds,
    diameter: quantityExpression(parsed.diameter),
    depth:
      parsed.extent === "blind"
        ? quantityExpression(parsed.depth)
        : defaultLengthExpression(10, displayUnit),
    direction: parsed.direction,
    extent: parsed.extent,
    ...holeRecessValues(parsed, displayUnit),
    ...holeDrillPointValues(parsed),
    ...patternInitialValues(
      displayUnit,
      angleUnit,
      "pattern" in parsed ? parsed.pattern : undefined,
    ),
  }
}

function createInitialValues({ sketches, options, displayUnit, angleUnit }: ParseContext): Values {
  const option = options[0]
  return {
    sketchId: sketches[0]?.id ?? "",
    targetBodyKey: option ? holeTargetBodyKey(option.featureId, option.outputRole) : "",
    pointIds: [],
    diameter: defaultLengthExpression(5, displayUnit),
    depth: defaultLengthExpression(10, displayUnit),
    direction: "forward",
    extent: "blind",
    treatment: "simple",
    recessDiameter: defaultLengthExpression(10, displayUnit),
    recessDepth: defaultLengthExpression(2, displayUnit),
    includedAngle: "90 deg",
    drillPoint: false,
    tipAngle: DEFAULT_TIP_ANGLE,
    ...patternInitialValues(displayUnit, angleUnit),
  }
}

function validHolePointSelection(ids: readonly SketchEntityId[], sketch: SketchRecord | undefined) {
  const points = new Set(
    sketch?.entities.filter((entity) => entity.type === "point").map(({ id }) => id),
  )
  return ids.length > 0 && ids.length <= 256 && ids.every((id) => points.has(id))
}

function holeSelection(values: Values, context: ParseContext) {
  const sketch = context.sketches.find((item) => item.id === values.sketchId)
  const target = context.options.find(
    (option) => holeTargetBodyKey(option.featureId, option.outputRole) === values.targetBodyKey,
  )
  const issues = holeSelectionIssues(values, context, sketch, target)
  return sketch && target && Object.keys(issues).length === 0
    ? { ok: true as const, sketch, target }
    : { ok: false as const, issues }
}

function holeSelectionIssues(
  values: Values,
  context: ParseContext,
  sketch: SketchRecord | undefined,
  target: HoleTargetOption | undefined,
) {
  const issues: Record<string, string> = {}
  if (!sketch) issues.sketchId = context.copy.missingSketch
  const targetIssue = holeTargetIssue(context, sketch, target)
  if (targetIssue) issues.targetBodyKey = targetIssue
  if (!validHolePointSelection(values.pointIds, sketch)) issues.pointIds = context.copy.missingPoint
  if (values.patternEnabled && values.pointIds.length !== 1)
    issues.pointIds = context.patternT("selectSeed")
  return issues
}

function holeTargetIssue(
  { copy }: ParseContext,
  sketch: SketchRecord | undefined,
  target: HoleTargetOption | undefined,
) {
  if (!target) return copy.missingTarget
  if (incompatibleHoleSupport(sketch, target)) return copy.incompatibleTarget ?? copy.missingTarget
  if (target.missing) return copy.missingTargetRole ?? copy.missingTarget
}

function incompatibleHoleSupport(
  sketch: SketchRecord | undefined,
  target: HoleTargetOption | undefined,
) {
  return (
    target?.outputRole !== undefined &&
    target.outputRole !== "result" &&
    sketch?.support?.reference.featureId === target.featureId
  )
}

function holeDimensions(values: Values, context: ParseContext) {
  const { variables, copy, displayUnit } = context
  const validLength = (quantity: { value: number }) => quantity.value > 0 && quantity.value <= 1e6
  const diameter = parsePrimitiveLengthExpression(
    values.diameter,
    variables,
    copy,
    validLength,
    displayUnit,
  )
  const depth =
    values.extent === "blind"
      ? parsePrimitiveLengthExpression(values.depth, variables, copy, validLength, displayUnit)
      : { ok: true as const, quantity: undefined }
  const issues: Record<string, string> = {}
  if (!diameter.ok) issues.diameter = diameter.message
  if (!depth.ok) issues.depth = depth.message
  return diameter.ok && depth.ok
    ? { ok: true as const, diameter: diameter.quantity, depth: depth.quantity }
    : { ok: false as const, issues }
}

function parseHoleTreatment(values: Values, context: ParseContext) {
  if (values.treatment === "simple")
    return { ok: true as const, treatment: { kind: "simple" as const } }
  const diameter = parsePrimitiveLengthExpression(
    values.recessDiameter,
    context.variables,
    context.copy,
    (q) => q.value > 0 && q.value <= 1e6,
    context.displayUnit,
  )
  if (!diameter.ok) return { ok: false as const, issues: { recessDiameter: diameter.message } }
  if (values.treatment === "counterbore") {
    const depth = parsePrimitiveLengthExpression(
      values.recessDepth,
      context.variables,
      context.copy,
      (q) => q.value > 0 && q.value <= 1e6,
      context.displayUnit,
    )
    return depth.ok
      ? {
          ok: true as const,
          treatment: {
            kind: "counterbore" as const,
            diameter: diameter.quantity,
            depth: depth.quantity,
          },
        }
      : { ok: false as const, issues: { recessDepth: depth.message } }
  }
  const expression = normalizeExpressionWithDisplayUnit(values.includedAngle, context.angleUnit)
  const variables = evaluateVariableDefinitions(context.variables)
  const angle = variables.ok ? evaluateExpression(expression, variables.valuesByName) : null
  if (!angle?.ok || angle.value.dimension !== "angle")
    return { ok: false as const, issues: { includedAngle: context.copy.invalidRecess } }
  return {
    ok: true as const,
    treatment: {
      kind: "countersink" as const,
      diameter: diameter.quantity,
      angle: createAngleQuantity(angle.value.value, "rad", expression),
    },
  }
}

const FLAT_TIP_ANGLE = createAngleQuantity(180, "deg")

function savedHoleVersion(context: ParseContext) {
  return context.mode.kind === "edit" ? context.mode.feature.type.schemaVersion : null
}

function parseTipAngle(raw: string, context: ParseContext) {
  const expression = normalizeExpressionWithDisplayUnit(raw, context.angleUnit)
  const variables = evaluateVariableDefinitions(context.variables)
  const angle = variables.ok ? evaluateExpression(expression, variables.valuesByName) : null
  if (!angle?.ok || angle.value.dimension !== "angle") return null
  const parsed = holeTipAngleSchema.safeParse(
    createAngleQuantity(angle.value.value, "rad", expression),
  )
  return parsed.success ? parsed.data : null
}

/** Returns the authored tip angle, a flat point for saved v4 holes, or null for older versions. */
function parseDrillPoint(values: Values, context: ParseContext) {
  const savedV4 = savedHoleVersion(context) === 4
  const blind = values.extent === "blind"
  if (!blind || !values.drillPoint)
    return { ok: true as const, tipAngle: savedV4 && blind ? FLAT_TIP_ANGLE : null }
  const tipAngle = parseTipAngle(values.tipAngle, context)
  return tipAngle
    ? { ok: true as const, tipAngle }
    : { ok: false as const, issues: { tipAngle: context.copy.invalidTipAngle } }
}

function patternExpressionValue(
  expression: string,
  dimension: "scalar" | "length" | "angle",
  variables: Parameters<typeof evaluateExpression>[1],
) {
  const evaluated = evaluateExpression(expression, variables)
  return evaluated.ok && evaluated.value.dimension === dimension ? evaluated.value.value : null
}

function parsePatternDirection(
  values: Values,
  context: ParseContext,
  axis: "First" | "Second",
  variables: Parameters<typeof evaluateExpression>[1],
) {
  const countField = `pattern${axis}Count` as const
  const pitchField = `pattern${axis}Pitch` as const
  const angleField = `pattern${axis}Angle` as const
  const countText = values[countField].trim()
  const pitchText = normalizeExpressionWithDisplayUnit(values[pitchField], context.displayUnit)
  const angleText = normalizeExpressionWithDisplayUnit(values[angleField], context.angleUnit)
  const count = patternExpressionValue(countText, "scalar", variables)
  const pitch = patternExpressionValue(pitchText, "length", variables)
  const angle = patternExpressionValue(angleText, "angle", variables)
  const direction = holePatternDirectionSchema.safeParse({
    count: count === null ? null : createScalarQuantity(count, countText),
    pitch: pitch === null ? null : createLengthQuantity(pitch, "mm", pitchText),
    angle: angle === null ? null : createAngleQuantity(angle, "rad", angleText),
  })
  if (direction.success) return { ok: true as const, direction: direction.data }
  const t = context.patternT
  const issues: Record<string, string> = {}
  for (const { path } of direction.error.issues) {
    if (path[0] === "count")
      issues[countField] = t("invalidCount", { max: MAX_SKETCH_PATTERN_INSTANCES })
    if (path[0] === "pitch") issues[pitchField] = t("invalidPitch")
    if (path[0] === "angle") issues[angleField] = t("invalidAngle")
  }
  return {
    ok: false as const,
    issues,
  }
}

function parseHolePattern(values: Values, context: ParseContext) {
  if (!values.patternEnabled) return { ok: true as const, pattern: undefined }
  const variables = evaluateVariableDefinitions(context.variables)
  const t = context.patternT
  if (!variables.ok) return { ok: false as const, issues: { patternEnabled: t("invalidLayout") } }
  const first = parsePatternDirection(values, context, "First", variables.valuesByName)
  if (!first.ok) return first
  const second = values.patternSecond
    ? parsePatternDirection(values, context, "Second", variables.valuesByName)
    : null
  if (second && !second.ok) return second
  const pattern = holePatternSchema.safeParse({
    first: first.direction,
    ...(second ? { second: second.direction } : {}),
  })
  if (pattern.success) return { ok: true as const, pattern: pattern.data }
  const field = pattern.error.issues[0]?.path[1]
  return { ok: false as const, issues: patternLayoutIssues(field, t) }
}

function patternLayoutIssues(field: PropertyKey | undefined, t: ParseContext["patternT"]) {
  if (field === "count")
    return { patternSecondCount: t("invalidTotal", { max: MAX_SKETCH_PATTERN_INSTANCES }) }
  if (field === "angle") return { patternSecondAngle: t("parallelDirections") }
  return { patternFirstPitch: t("invalidLayout") }
}

/** The form's authored intent, routed through the domain's single Hole version owner. */
function holeFormFeatureType(
  values: Values,
  context: ParseContext,
  drillPoint: Extract<ReturnType<typeof parseDrillPoint>, { ok: true }>,
  target: HoleTargetOption,
) {
  return authoredHoleFeatureType(context.mode.kind === "edit" ? context.mode.feature.type : null, {
    ...(drillPoint.tipAngle ? { tipAngle: drillPoint.tipAngle } : {}),
    ...(values.treatment !== "simple" ? { treatment: values.treatment } : {}),
    ...(target.outputRole !== undefined ? { targetBody: target.outputRole } : {}),
    ...(values.patternEnabled ? { pattern: true } : {}),
  })
}

function parseHoleVersion(
  values: Values,
  context: ParseContext,
  dimensions: Extract<ReturnType<typeof holeDimensions>, { ok: true }>,
  sketch: SketchRecord,
  target: Extract<ReturnType<typeof holeSelection>, { ok: true }>["target"],
  treatment: Extract<ReturnType<typeof parseHoleTreatment>, { ok: true }>["treatment"],
  drillPoint: Extract<ReturnType<typeof parseDrillPoint>, { ok: true }>,
  pattern: HolePattern | undefined,
) {
  const type = holeFormFeatureType(values, context, drillPoint, target)
  const recessed = {
    sketchId: sketch.id,
    pointIds: values.pointIds,
    diameter: dimensions.diameter,
    direction: values.direction,
    extent: values.extent,
    ...(values.extent === "blind" ? { depth: dimensions.depth } : {}),
    targetBody: {
      schemaVersion: 0,
      featureId: target.featureId,
      outputRole: target.outputRole ?? "result",
    },
    treatment,
    ...(drillPoint.tipAngle ? { tipAngle: drillPoint.tipAngle } : {}),
  }
  const parsed =
    type.schemaVersion === 5
      ? holeFeatureParametersV5Schema.safeParse({
          ...recessed,
          pattern,
          ...(values.extent === "blind" ? { tipAngle: drillPoint.tipAngle ?? FLAT_TIP_ANGLE } : {}),
        })
      : type.schemaVersion === 4
        ? holeFeatureParametersV4Schema.safeParse(recessed)
        : type.schemaVersion === 3
          ? holeFeatureParametersV3Schema.safeParse(recessed)
          : parseHoleParameters(values, dimensions, sketch.id, target)
  return { parsed, type }
}
function holeFeatureIdentity({ mode, featureId }: ParseContext) {
  return mode.kind === "edit"
    ? mode.feature
    : { schemaVersion: 0, id: featureId, suppressed: false, label: mode.featureLabel }
}

function parseValues(values: Values, context: ParseContext) {
  const selection = holeSelection(values, context)
  const dimensions = holeDimensions(values, context)
  const treatment = parseHoleTreatment(values, context)
  if (!treatment.ok) return { ok: false as const, issues: treatment.issues }
  const drillPoint = parseDrillPoint(values, context)
  if (!drillPoint.ok) return { ok: false as const, issues: drillPoint.issues }
  const pattern = parseHolePattern(values, context)
  if (!pattern.ok) return pattern
  if (!selection.ok || !dimensions.ok)
    return { ok: false as const, issues: { ...selection.issues, ...dimensions.issues } }
  const { sketch, target } = selection
  const { copy } = context
  const version = parseHoleVersion(
    values,
    context,
    dimensions,
    sketch,
    target,
    treatment.treatment,
    drillPoint,
    pattern.pattern,
  )
  if (!version.parsed.success)
    return { ok: false as const, issues: { treatment: copy.invalidRecess } }
  const feature = featureRecordSchema.parse({
    ...holeFeatureIdentity(context),
    type: version.type,
    parameters: version.parsed.data,
    dependencies: expectedHoleDependencyIds(
      target.featureId,
      sketch.support?.reference.featureId ?? null,
    ),
    references: sketch.support ? [sketch.support.reference] : [],
  })
  return { ok: true as const, feature }
}

function parseHoleParameters(
  values: Values,
  dimensions: Extract<ReturnType<typeof holeDimensions>, { ok: true }>,
  sketchId: SketchRecord["id"],
  target: HoleTargetOption,
) {
  const base = {
    sketchId,
    pointIds: values.pointIds,
    diameter: dimensions.diameter,
    direction: values.direction,
    extent: values.extent,
    ...(values.extent === "blind" ? { depth: dimensions.depth } : {}),
  }
  return target.outputRole
    ? holeFeatureParametersV2Schema.safeParse({
        ...base,
        targetBody: {
          schemaVersion: 0,
          featureId: target.featureId,
          outputRole: target.outputRole,
        },
      })
    : holeFeatureParametersSchema.safeParse(base)
}

function HolePreview({
  values,
  context,
  onPreviewChange,
}: {
  values: Values
  context: ParseContext
  onPreviewChange: (feature: FeatureRecord | null) => void
}) {
  const parsed = parseValues(values, context)
  useDebouncedFeaturePreview({ onPreviewChange, preview: parsed.ok ? parsed.feature : null })
  return null
}

function HolePickingEffects({
  values,
  context,
  disabled,
  request,
  onContextChange,
  onPointsChange,
}: {
  values: Values
  context: ParseContext
  disabled: boolean
  request: HolePickingRequest | null
  onContextChange: HoleFormProps["onPickingContextChange"]
  onPointsChange: (ids: readonly SketchEntityId[]) => void
}) {
  const consumed = useRef<number | null>(null)
  const sketch = context.sketches.find(({ id }) => id === values.sketchId)
  useEffect(() => {
    if (!onContextChange) return
    onContextChange(
      !disabled && sketch
        ? { featureId: context.featureId, sketchId: sketch.id, pointIds: values.pointIds }
        : null,
    )
    return () => onContextChange(null)
  }, [context.featureId, disabled, onContextChange, sketch, values.pointIds])
  useEffect(() => {
    if (!request || consumed.current === request.requestId) return
    consumed.current = request.requestId
    if (
      disabled ||
      request.featureId !== context.featureId ||
      request.sketchId !== sketch?.id ||
      !sketch.entities.some((entity) => entity.type === "point" && entity.id === request.pointId)
    )
      return
    onPointsChange(
      values.pointIds.includes(request.pointId)
        ? values.pointIds.filter((id) => id !== request.pointId)
        : [...values.pointIds, request.pointId],
    )
  }, [context.featureId, disabled, onPointsChange, request, sketch, values.pointIds])
  return null
}

function HolePoints({
  sketch,
  selected,
  copy,
  error,
  onChange,
  onBlur,
}: {
  sketch: SketchRecord | undefined
  selected: readonly SketchEntityId[]
  copy: HoleFormCopy
  error: string | undefined
  onChange: (ids: readonly SketchEntityId[]) => void
  onBlur?: (() => void) | undefined
}) {
  const points = sketch?.entities.filter((entity) => entity.type === "point") ?? []
  const missing = selected.filter((id) => !points.some((point) => point.id === id))
  const errorId = useId()
  return (
    <fieldset
      className="grid min-w-0 gap-1"
      aria-label={copy.points}
      onBlur={onBlur}
      tabIndex={error ? -1 : undefined}
      aria-invalid={Boolean(error) || undefined}
      aria-describedby={error ? errorId : undefined}
    >
      <legend className="mb-1 text-xs font-medium">{copy.points}</legend>
      <p className="text-xs text-muted-foreground">{copy.pointsDescription}</p>
      {points.length === 0 ? (
        <p className="text-xs text-muted-foreground">{copy.noPoints}</p>
      ) : null}
      {points.map((point, index) => (
        <label key={point.id} className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            className="size-4 shrink-0 accent-primary"
            checked={selected.includes(point.id)}
            onChange={(event) =>
              onChange(
                event.currentTarget.checked
                  ? [...selected, point.id]
                  : selected.filter((id) => id !== point.id),
              )
            }
          />
          {copy.pointLabel(index + 1, point.id)}
        </label>
      ))}
      {missing.map((id) => (
        <div key={id} className="grid min-w-0 gap-1">
          <FieldError>{copy.missingPoint}</FieldError>
          <code className="break-all text-xs">{id}</code>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="w-fit"
            onClick={() => onChange(selected.filter((pointId) => pointId !== id))}
          >
            {copy.removePoint}
          </Button>
        </div>
      ))}
      {error ? <FieldError id={errorId}>{error}</FieldError> : null}
    </fieldset>
  )
}

function HolePointsFormField({
  sketch,
  copy,
  onValueChange,
}: {
  sketch: SketchRecord | undefined
  copy: HoleFormCopy
  onValueChange: () => void
}) {
  const field = useFieldContext<readonly SketchEntityId[]>()
  const error = useFieldError()
  return (
    <HolePoints
      onBlur={field.handleBlur}
      sketch={sketch}
      selected={field.state.value}
      copy={copy}
      error={error}
      onChange={(ids) => {
        field.handleChange(ids)
        onValueChange()
      }}
    />
  )
}

async function submitHole(
  values: Values,
  props: HoleFormProps,
  context: ParseContext,
  state: ReturnType<typeof useParameterFormState>,
) {
  if (props.disabled || !isFeaturePreviewReady(props.previewStatus)) return
  const parsed = parseValues(values, context)
  if (!parsed.ok) return
  state.clearSubmissionErrors()
  try {
    await submitFeatureMutation({
      baseRevision: props.baseRevision,
      copy: props.copy,
      feature: parsed.feature,
      onSave: props.onSave,
      onSaved: props.onSaved,
      setMessage: state.setMessage,
    })
  } catch {
    state.setMessage(props.copy.saveFailed)
  }
}

export function HoleForm(props: HoleFormProps) {
  const {
    copy,
    disabled = false,
    mode,
    sketches,
    options,
    variables,
    onCancel,
    onPreviewChange,
    previewStatus,
    pickingRequest = null,
    onPickingContextChange,
  } = props
  const state = useParameterFormState(variables)
  const patternT = useTranslations("app.shell.taskPanel.hole.pattern")
  const formatter = useFormatter()
  const { displayUnits, message, suggestions, clearSubmissionErrors } = state
  const [featureId] = useState(() =>
    mode.kind === "edit" ? mode.feature.id : mode.createFeatureId(),
  )
  const context = {
    copy,
    mode,
    sketches,
    options,
    variables,
    featureId,
    displayUnit: displayUnits.length,
    angleUnit: displayUnits.angle,
    patternT,
  }
  const [initial] = useState(() => initialValues(context))
  const form = useCadForm({
    validationLogic: cadFormValidationLogic,
    defaultValues: initial,
    validators: {
      onDynamic: ({ value }) => {
        const parsed = parseValues(value, context)
        return parsed.ok ? undefined : { form: copy.validationSummary, fields: parsed.issues }
      },
    },
    onSubmit: ({ value }) => submitHole(value, props, context, state),
  })
  const changePoints = (ids: readonly SketchEntityId[]) => {
    clearSubmissionErrors()
    form.setFieldValue("pointIds", ids)
  }
  return (
    <Form
      form={form}
      aria-label={copy.title}
      className="flex min-h-0 min-w-0 flex-1 flex-col gap-0 overflow-hidden"
    >
      <TaskPanelContentProvider content={<form.FormError />}>
        <form.Subscribe
          selector={(formState) => [formState.values, formState.isSubmitting] as const}
        >
          {([values, isSubmitting]) => (
            <>
              {onPreviewChange ? (
                <HolePreview values={values} context={context} onPreviewChange={onPreviewChange} />
              ) : null}
              <HolePickingEffects
                values={values}
                context={context}
                disabled={disabled || isSubmitting}
                request={pickingRequest}
                onContextChange={onPickingContextChange}
                onPointsChange={changePoints}
              />
            </>
          )}
        </form.Subscribe>
        <form.Subscribe selector={(formState) => formState.isSubmitting}>
          {(isSubmitting) => (
            <ParameterPanel
              previewStatus={previewStatus}
              actions={
                <TaskPanelFormActions
                  acceptLabel={featureActionLabel(mode.kind, copy.submit)}
                  ariaLabel={copy.title}
                  cancelLabel={copy.cancel}
                  disabled={disabled}
                  onCancel={onCancel}
                  previewStatus={previewStatus}
                />
              }
              copy={copy}
              disabled={disabled || isSubmitting}
              legend={copy.title}
              message={message}
            >
              <form.AppField name="sketchId">
                {(field) => (
                  <field.NativeSelectField
                    label={copy.sketch}
                    description={copy.sketchDescription}
                    onValueChange={() => {
                      clearSubmissionErrors()
                      form.setFieldValue("pointIds", [])
                    }}
                  >
                    {!sketches.some(({ id }) => id === field.state.value) ? (
                      <option value={field.state.value}>{copy.missingSketch}</option>
                    ) : null}
                    {sketches.map((sketch) => (
                      <option key={sketch.id} value={sketch.id}>
                        {sketch.label}
                      </option>
                    ))}
                  </field.NativeSelectField>
                )}
              </form.AppField>
              <form.AppField name="targetBodyKey">
                {(field) => {
                  const selectedOption = options.find(
                    (option) =>
                      holeTargetBodyKey(option.featureId, option.outputRole) === field.state.value,
                  )
                  return (
                    <field.ReferencePickField
                      id="hole-target-body"
                      error={
                        selectedOption?.missing
                          ? (copy.missingTargetRole ?? copy.missingTarget)
                          : undefined
                      }
                      label={copy.target}
                      placeholder={copy.missingTarget}
                      options={options.map((option) => ({
                        value: holeTargetBodyKey(option.featureId, option.outputRole),
                        label: option.label,
                        disabled: option.missing ?? false,
                      }))}
                      candidates={options
                        .filter((option) => !option.missing)
                        .map((option) =>
                          bodyReferencePickCandidate(
                            holeTargetBodyKey(option.featureId, option.outputRole),
                            option,
                          ),
                        )}
                      disabled={disabled}
                      description={copy.targetDescription}
                      onValueChange={() => {
                        clearSubmissionErrors()
                      }}
                    />
                  )
                }}
              </form.AppField>
              <form.Subscribe selector={(formState) => formState.values.sketchId}>
                {(sketchId) => (
                  <form.AppField name="pointIds">
                    {() => (
                      <HolePointsFormField
                        sketch={sketches.find(({ id }) => id === sketchId)}
                        copy={copy}
                        onValueChange={clearSubmissionErrors}
                      />
                    )}
                  </form.AppField>
                )}
              </form.Subscribe>
              <form.AppField name="patternEnabled">
                {(field) => (
                  <field.CheckboxField
                    label={patternT("enable")}
                    description={patternT("description")}
                    onValueChange={clearSubmissionErrors}
                  />
                )}
              </form.AppField>
              <form.Subscribe selector={(formState) => formState.values}>
                {(values) => {
                  if (!values.patternEnabled) return null
                  const parsed = parseHolePattern(values, context)
                  const pattern = parsed.ok ? parsed.pattern : undefined
                  const span = ({ count, pitch }: HolePattern["first"]) =>
                    formatDisplayLength(
                      (count.value - 1) * pitch.value,
                      displayUnits.length,
                      (value) => formatter.number(value, { maximumFractionDigits: 3 }),
                    )
                  return (
                    <>
                      {(["First", "Second"] as const).map((axis) => (
                        <div key={axis} className="contents">
                          {axis === "Second" && (
                            <form.AppField name="patternSecond">
                              {(field) => (
                                <field.CheckboxField
                                  label={patternT("secondDirection")}
                                  onValueChange={clearSubmissionErrors}
                                />
                              )}
                            </form.AppField>
                          )}
                          {(axis === "First" || values.patternSecond) && (
                            <>
                              <form.AppField name={`pattern${axis}Count`}>
                                {(field) => (
                                  <field.VariableExpressionField
                                    id={`hole-pattern-${axis.toLowerCase()}-count`}
                                    label={patternT(axis === "First" ? "count" : "secondCount")}
                                    suggestions={suggestions}
                                    onValueChange={clearSubmissionErrors}
                                  />
                                )}
                              </form.AppField>
                              <form.AppField name={`pattern${axis}Pitch`}>
                                {(field) => (
                                  <field.LengthExpressionField
                                    id={`hole-pattern-${axis.toLowerCase()}-pitch`}
                                    label={patternT(axis === "First" ? "pitch" : "secondPitch")}
                                    suggestions={suggestions}
                                    onValueChange={clearSubmissionErrors}
                                  />
                                )}
                              </form.AppField>
                              <form.AppField name={`pattern${axis}Angle`}>
                                {(field) => (
                                  <field.VariableExpressionField
                                    id={`hole-pattern-${axis.toLowerCase()}-angle`}
                                    label={patternT(axis === "First" ? "angle" : "secondAngle")}
                                    description={patternT("angleDescription")}
                                    suggestions={suggestions}
                                    onValueChange={clearSubmissionErrors}
                                  />
                                )}
                              </form.AppField>
                            </>
                          )}
                        </div>
                      ))}
                      {pattern ? (
                        <p className="text-muted-foreground text-xs">
                          {pattern.second
                            ? patternT("gridSpan", {
                                count: pattern.first.count.value * pattern.second.count.value,
                                first: span(pattern.first),
                                second: span(pattern.second),
                              })
                            : patternT("span", {
                                count: pattern.first.count.value,
                                first: span(pattern.first),
                              })}
                        </p>
                      ) : null}
                    </>
                  )
                }}
              </form.Subscribe>
              <form.AppField name="diameter">
                {(field) => (
                  <field.LengthExpressionField
                    id="hole-diameter"
                    label={copy.diameter}
                    description={copy.expressionDescription}
                    suggestions={suggestions}
                    onValueChange={() => {
                      clearSubmissionErrors()
                    }}
                  />
                )}
              </form.AppField>
              <FitHolePresets
                variables={variables}
                disabled={disabled}
                onChoose={(expression) => {
                  clearSubmissionErrors()
                  form.setFieldValue("diameter", expression)
                }}
              />
              <form.AppField name="treatment">
                {(field) => (
                  <field.ChoiceField
                    presentation="auto"
                    label={copy.treatment}
                    onValueChange={() => {
                      clearSubmissionErrors()
                    }}
                    options={[
                      { value: "simple", label: copy.simple },
                      { value: "counterbore", label: copy.counterbore },
                      { value: "countersink", label: copy.countersink },
                    ]}
                  />
                )}
              </form.AppField>
              <form.Subscribe selector={(formState) => formState.values.treatment}>
                {(treatment) =>
                  treatment !== "simple" ? (
                    <>
                      <form.AppField name="recessDiameter">
                        {(field) => (
                          <field.LengthExpressionField
                            id="hole-recess-diameter"
                            label={copy.recessDiameter}
                            description={copy.expressionDescription}
                            suggestions={suggestions}
                            onValueChange={() => {
                              clearSubmissionErrors()
                            }}
                          />
                        )}
                      </form.AppField>
                      {treatment === "counterbore" ? (
                        <form.AppField name="recessDepth">
                          {(field) => (
                            <field.LengthExpressionField
                              id="hole-recess-depth"
                              label={copy.recessDepth}
                              description={copy.expressionDescription}
                              suggestions={suggestions}
                              onValueChange={() => {
                                clearSubmissionErrors()
                              }}
                            />
                          )}
                        </form.AppField>
                      ) : (
                        <form.AppField name="includedAngle">
                          {(field) => (
                            <field.VariableExpressionField
                              id="hole-included-angle"
                              label={copy.includedAngle}
                              description={copy.angleDescription}
                              suggestions={suggestions}
                              onValueChange={() => {
                                clearSubmissionErrors()
                              }}
                            />
                          )}
                        </form.AppField>
                      )}
                    </>
                  ) : null
                }
              </form.Subscribe>
              <form.AppField name="extent">
                {(field) => (
                  <field.ChoiceField
                    presentation="auto"
                    label={copy.extent}
                    onValueChange={() => {
                      clearSubmissionErrors()
                    }}
                    options={[
                      { value: "blind", label: copy.blind },
                      { value: "through-all", label: copy.throughAll },
                    ]}
                  />
                )}
              </form.AppField>
              <form.Subscribe selector={(formState) => formState.values.extent}>
                {(extent) =>
                  extent === "blind" ? (
                    <>
                      <form.AppField name="depth">
                        {(field) => (
                          <field.LengthExpressionField
                            id="hole-depth"
                            label={copy.depth}
                            description={copy.depthDescription}
                            suggestions={suggestions}
                            onValueChange={() => {
                              clearSubmissionErrors()
                            }}
                          />
                        )}
                      </form.AppField>
                      <form.AppField name="drillPoint">
                        {(field) => (
                          <field.CheckboxField
                            label={copy.drillPoint}
                            description={copy.drillPointDescription}
                            onValueChange={clearSubmissionErrors}
                          />
                        )}
                      </form.AppField>
                      <form.Subscribe selector={(formState) => formState.values.drillPoint}>
                        {(drillPoint) =>
                          drillPoint ? (
                            <form.AppField name="tipAngle">
                              {(field) => (
                                <field.VariableExpressionField
                                  id="hole-tip-angle"
                                  label={copy.tipAngle}
                                  description={copy.tipAngleDescription}
                                  suggestions={suggestions}
                                  onValueChange={() => {
                                    clearSubmissionErrors()
                                  }}
                                />
                              )}
                            </form.AppField>
                          ) : null
                        }
                      </form.Subscribe>
                    </>
                  ) : null
                }
              </form.Subscribe>
              <form.AppField name="direction">
                {(field) => (
                  <field.ChoiceField
                    presentation="auto"
                    label={copy.direction}
                    onValueChange={() => {
                      clearSubmissionErrors()
                    }}
                    options={[
                      { value: "forward", label: copy.forward },
                      { value: "reverse", label: copy.reverse },
                    ]}
                  />
                )}
              </form.AppField>
            </ParameterPanel>
          )}
        </form.Subscribe>
      </TaskPanelContentProvider>
    </Form>
  )
}
