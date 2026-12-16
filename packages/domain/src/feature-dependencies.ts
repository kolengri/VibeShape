import { readDatumPointFeatureParameters } from "./datum-point"
import type { FeatureRecord } from "./feature-graph"
import { featureTypeKey } from "./feature-type-contracts"
import type { FeatureId } from "./identifiers"
import {
  booleanFeatureParametersSchema,
  booleanFeatureType,
  chamferFeatureType,
  chamferFeatureTypeV2,
  filletFeatureType,
  filletFeatureTypeV2,
  readExtrusionFeatureParameters,
  readRevolveFeatureParameters,
} from "./part-design"
import {
  readCompoundFeatureParameters,
  readUnionFeatureParameters,
} from "./part-design-body-combination"
import { readChamferFeatureParametersV3 } from "./part-design-chamfer"
import { readCoilFeatureParameters } from "./part-design-coil"
import { readDraftFeatureParameters } from "./part-design-draft"
import { readFdmFeatureParameters } from "./part-design-fdm"
import { readFilletFeatureParametersV3 } from "./part-design-fillet"
import { readHoleBodyTarget, readHoleFeatureParameters } from "./part-design-hole"
import { readImportedFeatureParameters } from "./part-design-import"
import { readLoftFeatureParameters } from "./part-design-loft"
import { loftV3SupportBodies, readLoftFeatureParametersV3 } from "./part-design-loft-v3"
import { readMeshImportFeatureParameters } from "./part-design-mesh-import"
import {
  mirrorPreservesSource,
  readMirrorFeatureParameters,
  readMirrorFeatureParametersV3,
} from "./part-design-mirror"
import { readPatternFeatureParameters, readPatternFeatureParametersV2 } from "./part-design-pattern"
import { readPatternFeatureParametersV3 } from "./part-design-pattern-path"
import { readPlacementFeatureParameters } from "./part-design-placement"
import { readPressPullFeatureParameters } from "./part-design-press-pull"
import { readScaleFeatureParameters } from "./part-design-scale"
import { readShellFeatureParameters } from "./part-design-shell"
import { readSplitFeatureParameters, readSplitFeatureParametersV2 } from "./part-design-split"
import { booleanBodyDependencyIds, readExactBooleanFeatureParameters } from "./part-design-subtract"
import { readSweepFeatureParameters, readSweepFeatureParametersV2 } from "./part-design-sweep"
import { readThickenFeatureParameters, thickenPreservesSource } from "./part-design-thicken"
import { readThreadFeatureParameters } from "./part-design-thread"
import { isReferenceGeometryFeature, readDatumPlaneFeatureParameters } from "./reference-geometry"

const independentBodyReaders = [
  readDatumPlaneFeatureParameters,
  readDatumPointFeatureParameters,
  readImportedFeatureParameters,
  readMeshImportFeatureParameters,
  readLoftFeatureParameters,
  readLoftFeatureParametersV3,
  readSweepFeatureParameters,
  readSweepFeatureParametersV2,
]
const edgeModifierTypes = new Set(
  [filletFeatureType, chamferFeatureType, filletFeatureTypeV2, chamferFeatureTypeV2].map(
    ({ type }) => featureTypeKey(type),
  ),
)
const exactTargetReaders = [
  (feature: FeatureRecord) => readPressPullFeatureParameters(feature)?.targetBody,
  (feature: FeatureRecord) => readChamferFeatureParametersV3(feature)?.targetBody,
  (feature: FeatureRecord) => readFilletFeatureParametersV3(feature)?.targetBody,
  (feature: FeatureRecord) => {
    const parameters = readFdmFeatureParameters(feature)
    return parameters && "targetBody" in parameters ? parameters.targetBody : undefined
  },
  (feature: FeatureRecord) => readExtrusionFeatureParameters(feature)?.targetBody,
  (feature: FeatureRecord) => readRevolveFeatureParameters(feature)?.targetBody,
  (feature: FeatureRecord) => readThreadFeatureParameters(feature)?.targetBody,
  (feature: FeatureRecord) => readCoilFeatureParameters(feature)?.targetBody ?? undefined,
  readHoleBodyTarget,
  (feature: FeatureRecord) => readPlacementFeatureParameters(feature)?.targetBody,
  (feature: FeatureRecord) => readMirrorFeatureParameters(feature)?.targetBody,
  (feature: FeatureRecord) => readMirrorFeatureParametersV3(feature)?.targetBody,
  (feature: FeatureRecord) => readPatternFeatureParameters(feature)?.targetBody,
  (feature: FeatureRecord) => readPatternFeatureParametersV2(feature)?.targetBody,
  (feature: FeatureRecord) => readPatternFeatureParametersV3(feature)?.targetBody,
  (feature: FeatureRecord) => readShellFeatureParameters(feature)?.targetBody,
  (feature: FeatureRecord) => readDraftFeatureParameters(feature)?.targetBody,
  (feature: FeatureRecord) => readThickenFeatureParameters(feature)?.targetBody,
  (feature: FeatureRecord) => readScaleFeatureParameters(feature)?.targetBody,
  (feature: FeatureRecord) => readSplitFeatureParameters(feature)?.targetBody,
  (feature: FeatureRecord) => readSplitFeatureParametersV2(feature)?.targetBody,
]
const supportAwareTargetReaders = [
  readDraftFeatureParameters,
  readMirrorFeatureParametersV3,
  readChamferFeatureParametersV3,
  readFilletFeatureParametersV3,
  readSplitFeatureParametersV2,
  readPatternFeatureParametersV2,
  readPatternFeatureParametersV3,
]
function exactBodyTarget(feature: FeatureRecord) {
  for (const read of exactTargetReaders) {
    const target = read(feature)
    if (target) return target
  }
  return null
}
function consumedSubtractBodies(
  parameters: NonNullable<ReturnType<typeof readExactBooleanFeatureParameters>>,
) {
  return parameters.keepTools
    ? [parameters.targetBody]
    : [parameters.targetBody, parameters.toolBody]
}
function declaredBodyDependencyIds(feature: FeatureRecord): readonly FeatureId[] | null {
  const fdm = readFdmFeatureParameters(feature)
  if (fdm) return fdmTargetDependencyIds(fdm)
  const coil = readCoilFeatureParameters(feature)
  if (coil) return coil.targetBody ? [coil.targetBody.featureId] : []
  const boolean = readExactBooleanFeatureParameters(feature)
  if (boolean) return booleanBodyDependencyIds(consumedSubtractBodies(boolean))
  if (mirrorPreservesSource(feature)) return []
  if (thickenPreservesSource(feature)) return []
  if (independentBodyReaders.some((read) => read(feature) !== null)) return []
  return null
}
function fdmTargetDependencyIds(fdm: NonNullable<ReturnType<typeof readFdmFeatureParameters>>) {
  return "targetBody" in fdm && fdm.targetBody ? [fdm.targetBody.featureId] : []
}
function firstInputIsConsumed(feature: FeatureRecord) {
  return (
    readHoleFeatureParameters(feature) ||
    readThreadFeatureParameters(feature) ||
    edgeModifierTypes.has(featureTypeKey(feature.type)) ||
    supportAwareTargetReaders.some((read) => read(feature) !== null)
  )
}
export function featureBodyDependencyIds(feature: FeatureRecord): readonly FeatureId[] {
  const declared = declaredBodyDependencyIds(feature)
  if (declared) return declared
  if (featureTypeKey(feature.type) === featureTypeKey(booleanFeatureType.type))
    return booleanFeatureParametersSchema.safeParse(feature.parameters).data?.keepTools
      ? feature.dependencies.slice(0, 1)
      : feature.dependencies
  if (firstInputIsConsumed(feature)) return feature.dependencies.slice(0, 1)
  const profile = readRevolveFeatureParameters(feature) ?? readExtrusionFeatureParameters(feature)
  if (!profile) return feature.dependencies
  return profile.operation === "new" ? [] : feature.dependencies.slice(0, 1)
}

export function featureBodyDependencies(
  feature: FeatureRecord,
): readonly { featureId: FeatureId; outputRole?: string }[] {
  const loft = readLoftFeatureParametersV3(feature)
  if (loft) return loftV3SupportBodies(loft)
  const compound = readCompoundFeatureParameters(feature)
  if (compound) return compound.slots.map(({ targetBody }) => targetBody)
  const union = readUnionFeatureParameters(feature)
  if (union) return union.bodies
  const boolean = readExactBooleanFeatureParameters(feature)
  if (boolean) return consumedSubtractBodies(boolean)
  const target = exactBodyTarget(feature)
  if (target) return [{ featureId: target.featureId, outputRole: target.outputRole }]
  return featureBodyDependencyIds(feature).map((featureId) => ({ featureId }))
}

function endSupportBody(feature: FeatureRecord) {
  const extrusion = readExtrusionFeatureParameters(feature)?.endCondition
  if (extrusion) return extrusion.kind === "distance" ? null : extrusion.targetBody
  const revolve = readRevolveFeatureParameters(feature)?.endCondition
  return revolve && revolve.kind !== "angle" ? revolve.targetBody : null
}

/** Exact geometry inputs include retained end supports without consuming their bodies. */
export function featureGeometryDependencies(feature: FeatureRecord) {
  const bodies = featureBodyDependencies(feature)
  const end = endSupportBody(feature)
  return end && !bodies.some(({ featureId }) => featureId === end.featureId)
    ? [...bodies, end]
    : bodies
}

/** Feature outputs that remain after downstream body-consuming operations. */
export function terminalFeatureIds(features: readonly FeatureRecord[]): ReadonlySet<string> {
  const consumed = new Set(features.flatMap(featureBodyDependencyIds))
  return new Set(
    features
      .filter((feature) => !consumed.has(feature.id) && !isReferenceGeometryFeature(feature))
      .map(({ id }) => id),
  )
}
