import {
  booleanFeatureParametersSchema,
  booleanFeatureType,
  type FeatureId,
  type FeatureRecord,
  featureRecordSchema,
} from "@vibeshape/domain"
import type { BodyReference } from "@vibeshape/domain/body-reference"
import {
  booleanBodyDependencyIds,
  booleanFeatureParametersV2Schema,
  booleanFeatureParametersV3Schema,
  booleanFeatureTypeV2,
  booleanFeatureTypeV3,
  readExactBooleanFeatureParameters,
  subtractClearanceMmSchema,
} from "@vibeshape/domain/part-design-subtract"
import { exactBodyOptionId } from "../part-design/exact-body-options"

export type BooleanInputOption = Readonly<{ id: string; label: string; body?: BodyReference }>
export type BooleanFormMode =
  | Readonly<{ kind: "create"; createFeatureId: () => FeatureId; featureLabel: string }>
  | Readonly<{ kind: "edit"; feature: FeatureRecord }>
export type BooleanFormValues = Readonly<{
  targetFeatureId: string
  toolFeatureId: string
  keepTools: boolean
  clearanceMm: string
}>
type InputField = "targetFeatureId" | "toolFeatureId"
function selectedId(featureId: string | undefined, body: BodyReference | undefined) {
  return body ? exactBodyOptionId(body) : (featureId ?? "")
}
export function defaultBooleanValues(
  mode: BooleanFormMode,
  options: readonly BooleanInputOption[],
): BooleanFormValues {
  if (mode.kind === "create")
    return {
      targetFeatureId: options[0]?.id ?? "",
      toolFeatureId: options[1]?.id ?? "",
      keepTools: false,
      clearanceMm: "0",
    }
  const parameters = readExactBooleanFeatureParameters(mode.feature)
  return {
    targetFeatureId: selectedId(mode.feature.dependencies[0], parameters?.targetBody),
    toolFeatureId: selectedId(mode.feature.dependencies[1], parameters?.toolBody),
    keepTools:
      parameters?.keepTools ??
      booleanFeatureParametersSchema.safeParse(mode.feature.parameters).data?.keepTools ??
      false,
    clearanceMm: String(parameters?.clearanceMm ?? 0),
  }
}
export function parseBooleanValues(
  values: BooleanFormValues,
  options: readonly BooleanInputOption[],
  copy: {
    missingInput: string
    sameInput: string
    invalidClearance: string
    clearanceRequiresExactBodies: string
  },
) {
  const target = options.find(({ id }) => id === values.targetFeatureId)
  const tool = options.find(({ id }) => id === values.toolFeatureId)
  const issues: Partial<Record<InputField | "clearanceMm", string>> = {}
  const clearanceMm = values.clearanceMm.trim() ? Number(values.clearanceMm) : Number.NaN
  if (!target) issues.targetFeatureId = copy.missingInput
  if (!tool || Boolean(target?.body) !== Boolean(tool.body))
    issues.toolFeatureId = copy.missingInput
  if (target && tool && target.id === tool.id) issues.toolFeatureId = copy.sameInput
  if (clearanceMm !== 0 && !subtractClearanceMmSchema.safeParse(clearanceMm).success)
    issues.clearanceMm = copy.invalidClearance
  else if (clearanceMm > 0 && target && tool && (!target.body || !tool.body))
    issues.clearanceMm = copy.clearanceRequiresExactBodies
  if (target && tool && Object.keys(issues).length === 0)
    return { ok: true as const, target, tool, clearanceMm }
  return { ok: false as const, issues }
}
export function booleanFeatureRecord(
  mode: BooleanFormMode,
  featureId: FeatureId,
  target: BooleanInputOption,
  tool: BooleanInputOption,
  keepTools: boolean,
  clearanceMm: number,
) {
  const exact = target.body && tool.body
  const authored = {
    operation: "subtract",
    ...(keepTools ? { keepTools: true } : {}),
    ...(exact ? { targetBody: target.body, toolBody: tool.body } : {}),
    ...(clearanceMm > 0 ? { clearanceMm } : {}),
  }
  const [type, schema] =
    clearanceMm > 0
      ? ([booleanFeatureTypeV3.type, booleanFeatureParametersV3Schema] as const)
      : exact
        ? ([booleanFeatureTypeV2.type, booleanFeatureParametersV2Schema] as const)
        : ([booleanFeatureType.type, booleanFeatureParametersSchema] as const)
  const dependencies = exact
    ? booleanBodyDependencyIds([target.body as BodyReference, tool.body as BodyReference])
    : [target.id, tool.id]
  return featureRecordSchema.parse({
    ...(mode.kind === "edit"
      ? mode.feature
      : { schemaVersion: 0, id: featureId, suppressed: false, label: mode.featureLabel }),
    type,
    parameters: schema.parse(authored),
    dependencies,
    references: [],
  })
}
