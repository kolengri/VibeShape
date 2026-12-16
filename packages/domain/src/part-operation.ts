import type { BodyReference } from "./body-reference"
import { featureBodyDependencyIds } from "./feature-dependencies"
import type { FeatureRecord, FeatureRecordV1 } from "./feature-graph"
import { featureTypeKey } from "./feature-type-contracts"
import {
  booleanFeatureType,
  boxFeatureType,
  chamferFeatureType,
  chamferFeatureTypeV2,
  coneFeatureType,
  coneFeatureTypeV2,
  cylinderFeatureType,
  filletFeatureType,
  filletFeatureTypeV2,
  pyramidFeatureType,
  readExtrusionFeatureParameters,
  readRevolveFeatureParameters,
  sphereFeatureType,
  torusFeatureType,
} from "./part-design"
import {
  compoundBodyOutputRole,
  readCompoundFeatureParameters,
  readUnionFeatureParameters,
} from "./part-design-body-combination"
import { readChamferFeatureParametersV3 } from "./part-design-chamfer"
import { coilFeatureType, readCoilFeatureParameters } from "./part-design-coil"
import { connectMountsFeatureType } from "./part-design-connect-mounts"
import { readDraftFeatureParameters } from "./part-design-draft"
import { readFdmFeatureParameters } from "./part-design-fdm"
import { readFilletFeatureParametersV3 } from "./part-design-fillet"
import { readHoleBodyTarget, readHoleFeatureParameters } from "./part-design-hole"
import { importedBodyOutputRole, readImportedFeatureParameters } from "./part-design-import"
import { loftFeatureType, loftFeatureTypeV2 } from "./part-design-loft"
import { loftFeatureTypeV3 } from "./part-design-loft-v3"
import { meshImportOutputRole, readMeshImportFeatureParameters } from "./part-design-mesh-import"
import {
  mirrorPreservesSource,
  readMirrorFeatureParameters,
  readMirrorFeatureParametersV3,
} from "./part-design-mirror"
import { patternInstanceOutputRole, patternOutputRoles } from "./part-design-pattern"
import { readAnyPatternFeatureParameters } from "./part-design-pattern-path"
import { readPlacementFeatureParameters } from "./part-design-placement"
import { readPressPullFeatureParameters } from "./part-design-press-pull"
import { readScaleFeatureParameters } from "./part-design-scale"
import { readShellFeatureParameters } from "./part-design-shell"
import {
  readSplitFeatureParameters,
  readSplitFeatureParametersV2,
  SPLIT_NEGATIVE_OUTPUT_ROLE,
  SPLIT_POSITIVE_OUTPUT_ROLE,
} from "./part-design-split"
import { readExactBooleanFeatureParameters } from "./part-design-subtract"
import { sweepFeatureType, sweepFeatureTypeV2 } from "./part-design-sweep"
import { readThickenFeatureParameters, thickenPreservesSource } from "./part-design-thicken"
import { readThreadFeatureParameters } from "./part-design-thread"

export type PartOperation =
  | Readonly<{ kind: "new" }>
  | Readonly<{ kind: "independent-outputs"; outputs: readonly BodyReference[] }>
  | Readonly<{ kind: "modify"; target: BodyReference; consumed: readonly BodyReference[] }>
  | Readonly<{
      kind: "fan-out"
      target: BodyReference
      continuation: BodyReference
      createdOutputs: readonly BodyReference[]
      /** Eligible ordered roots are retained only when their identities were already captured. */
      retainableCreatedOutputs?: readonly BodyReference[]
    }>
  | Readonly<{
      kind: "compound"
      entries: readonly Readonly<{ target: BodyReference; output: BodyReference }>[]
    }>
  | Readonly<{ kind: "unmanaged" }>

const newTypes = new Set(
  [
    boxFeatureType,
    cylinderFeatureType,
    loftFeatureType,
    loftFeatureTypeV2,
    loftFeatureTypeV3,
    sweepFeatureType,
    sweepFeatureTypeV2,
    coilFeatureType,
    sphereFeatureType,
    connectMountsFeatureType,
    coneFeatureType,
    coneFeatureTypeV2,
    torusFeatureType,
    pyramidFeatureType,
  ].map((descriptor) => featureTypeKey(descriptor.type)),
)
const modifierTypes = new Set(
  [filletFeatureType, filletFeatureTypeV2, chamferFeatureType, chamferFeatureTypeV2].map(
    (descriptor) => featureTypeKey(descriptor.type),
  ),
)

export function featureResultBody(feature: Pick<FeatureRecord, "id">): BodyReference {
  return { schemaVersion: 0, featureId: feature.id, outputRole: "result" }
}

function classifyFanOutOperation(
  feature: FeatureRecordV1,
  resolvedPatternCount?: number,
): PartOperation | null {
  const pattern = readAnyPatternFeatureParameters(feature)
  if (pattern) {
    const count =
      resolvedPatternCount ??
      (pattern.count.source.expression === null ? pattern.count.value : null)
    if (count === null) return { kind: "unmanaged" }
    const output = (outputRole: string): BodyReference => ({
      schemaVersion: 0,
      featureId: feature.id,
      outputRole,
    })
    return {
      kind: "fan-out",
      target: pattern.targetBody,
      continuation: output(patternInstanceOutputRole(0)),
      createdOutputs: patternOutputRoles(count).slice(1).map(output),
      retainableCreatedOutputs: patternOutputRoles(256).slice(1).map(output),
    }
  }
  const split = readSplitFeatureParameters(feature) ?? readSplitFeatureParametersV2(feature)
  if (split)
    return {
      kind: "fan-out",
      target: split.targetBody,
      continuation: {
        schemaVersion: 0,
        featureId: feature.id,
        outputRole: SPLIT_NEGATIVE_OUTPUT_ROLE,
      },
      createdOutputs: [
        { schemaVersion: 0, featureId: feature.id, outputRole: SPLIT_POSITIVE_OUTPUT_ROLE },
      ],
    }
  return null
}

function classifyExactSubtract(feature: FeatureRecordV1): PartOperation | null {
  const boolean = readExactBooleanFeatureParameters(feature)
  if (boolean)
    return {
      kind: "modify",
      target: boolean.targetBody,
      consumed: boolean.keepTools ? [] : [boolean.toolBody],
    }
  return null
}
const bodyTargetReaders = [
  readThreadFeatureParameters,
  readPressPullFeatureParameters,
  readShellFeatureParameters,
  readDraftFeatureParameters,
  readScaleFeatureParameters,
  readThickenFeatureParameters,
  readChamferFeatureParametersV3,
  readFilletFeatureParametersV3,
  readPlacementFeatureParameters,
]
/** Features that rebuild one exact target body, or add a new body beside it. */
function classifyTargetOperation(feature: FeatureRecordV1): PartOperation | null {
  if (thickenPreservesSource(feature)) return { kind: "new" }
  const target =
    bodyTargetReaders.map((read) => read(feature)?.targetBody).find((body) => body !== undefined) ??
    readCoilFeatureParameters(feature)?.targetBody
  return target ? { kind: "modify", target, consumed: [] } : null
}
function classifyBodySelectionOperation(feature: FeatureRecordV1): PartOperation | null {
  const boolean = classifyExactSubtract(feature)
  if (boolean) return boolean
  const targeted = classifyTargetOperation(feature)
  if (targeted) return targeted
  const mirror = classifyMirrorOperation(feature)
  if (mirror) return mirror
  const compound = readCompoundFeatureParameters(feature)
  if (compound)
    return {
      kind: "compound",
      entries: compound.slots.map(({ slotId, targetBody }) => ({
        target: targetBody,
        output: {
          schemaVersion: 0,
          featureId: feature.id,
          outputRole: compoundBodyOutputRole(slotId),
        },
      })),
    }
  const union = readUnionFeatureParameters(feature)
  const unionTarget = union?.bodies[0]
  if (union && unionTarget)
    return { kind: "modify", target: unionTarget, consumed: union.bodies.slice(1) }
  return null
}

function classifyMirrorOperation(feature: FeatureRecordV1): PartOperation | null {
  const mirror = readMirrorFeatureParameters(feature) ?? readMirrorFeatureParametersV3(feature)
  if (!mirror) return null
  return mirrorPreservesSource(feature)
    ? { kind: "new" }
    : { kind: "modify", target: mirror.targetBody, consumed: [] }
}

/** Exact first-party type identity owns this policy; unknown/aggregate outputs are not inferred. */
export function classifyPartOperation(
  feature: FeatureRecordV1,
  resolvedPatternCount?: number,
): PartOperation {
  const meshImport = readMeshImportFeatureParameters(feature)
  if (meshImport)
    return {
      kind: "independent-outputs",
      outputs: meshImport.outputs.map(({ outputId }) => ({
        schemaVersion: 0,
        featureId: feature.id,
        outputRole: meshImportOutputRole(outputId),
      })),
    }
  const imported = readImportedFeatureParameters(feature)
  if (imported)
    return {
      kind: "independent-outputs",
      outputs: imported.outputs.map(({ outputId }) => ({
        schemaVersion: 0,
        featureId: feature.id,
        outputRole: importedBodyOutputRole(outputId),
      })),
    }
  const fdm = classifyFdmOperation(feature)
  if (fdm) return fdm
  const typeKey = featureTypeKey(feature.type)
  const fanOut = classifyFanOutOperation(feature, resolvedPatternCount)
  if (fanOut) return fanOut
  const bodySelection = classifyBodySelectionOperation(feature)
  if (bodySelection) return bodySelection
  if (newTypes.has(typeKey)) return { kind: "new" }
  return classifyLegacyModifier(feature, typeKey)
}
function classifyFdmOperation(feature: FeatureRecordV1): PartOperation | null {
  const parameters = readFdmFeatureParameters(feature)
  if (!parameters) return null
  const target = "targetBody" in parameters ? parameters.targetBody : undefined
  return target ? { kind: "modify", target, consumed: [] } : { kind: "new" }
}
function classifyNewProfile(
  profile:
    | ReturnType<typeof readRevolveFeatureParameters>
    | ReturnType<typeof readExtrusionFeatureParameters>,
): PartOperation | null {
  if (profile?.operation !== "new") return null
  return (profile.profiles?.profiles.length ?? 1) === 1 ? { kind: "new" } : { kind: "unmanaged" }
}
function legacyModifierTarget(feature: FeatureRecordV1, targetId: FeatureRecord["id"]) {
  const legacy: FeatureRecord = { ...feature, schemaVersion: 0 }
  return (
    readExtrusionFeatureParameters(legacy)?.targetBody ??
    readHoleBodyTarget(legacy) ??
    readRevolveFeatureParameters(legacy)?.targetBody ??
    featureResultBody({ id: targetId })
  )
}
function classifyLegacyModifier(feature: FeatureRecordV1, typeKey: string): PartOperation {
  const legacy: FeatureRecord = { ...feature, schemaVersion: 0 }
  const profile = readExtrusionFeatureParameters(legacy) ?? readRevolveFeatureParameters(legacy)
  const newProfile = classifyNewProfile(profile)
  if (newProfile) return newProfile
  const hole = readHoleFeatureParameters(feature)
  const isBoolean = typeKey === featureTypeKey(booleanFeatureType.type)
  if (!profile && !hole && !isBoolean && !modifierTypes.has(typeKey)) return { kind: "unmanaged" }
  const targetId = feature.dependencies[0]
  if (!targetId) return { kind: "unmanaged" }
  const target = legacyModifierTarget(feature, targetId)
  return {
    kind: "modify",
    target,
    consumed: isBoolean
      ? featureBodyDependencyIds(legacy)
          .slice(1)
          .map((id) => featureResultBody({ id }))
      : [],
  }
}

export function sameBodyReference(left: BodyReference, right: BodyReference): boolean {
  return left.featureId === right.featureId && left.outputRole === right.outputRole
}
