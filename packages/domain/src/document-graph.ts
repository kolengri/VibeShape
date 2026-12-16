import { isAnyObject, isArray, isString } from "is-what"
import type { ZodError } from "zod"
import { canonicalJson } from "./canonical-json"
import { type DocumentNodeRef, documentNodeRefSchema, type HistoryItemRef } from "./document-node"
import { featureBodyDependencies } from "./feature-dependencies"
import {
  type FeatureRecord,
  type FeatureRecordV1,
  versionedFeatureRecordSchema,
} from "./feature-graph"
import { projectFirstPartyFeatureSemanticInputs } from "./feature-semantic-inputs"
import { featureTypeKey } from "./feature-type-contracts"
import { isMissingInputFeature, missingInputFeatureParametersSchema } from "./history-repair"
import type { FeatureId } from "./identifiers"
import {
  booleanFeatureType,
  boxFeatureType,
  chamferFeatureType,
  chamferFeatureTypeV2,
  coneFeatureType,
  coneFeatureTypeV2,
  cylinderFeatureType,
  expectedRevolveDependencyIds,
  extrusionFeatureType,
  extrusionFeatureTypeV3,
  extrusionFeatureTypeV4,
  extrusionFeatureTypeV5,
  extrusionFeatureTypeV6,
  extrusionFeatureTypeV7,
  extrusionFeatureTypeV8,
  filletFeatureType,
  filletFeatureTypeV2,
  legacyExtrusionFeatureType,
  legacyRevolveFeatureType,
  legacyRevolveFeatureTypeV2,
  legacyRevolveFeatureTypeV3,
  pyramidFeatureType,
  readExtrusionFeatureParameters,
  readRevolveFeatureParameters,
  revolveFeatureType,
  revolveFeatureTypeV5,
  revolveFeatureTypeV6,
  revolveFeatureTypeV7,
  revolveFeatureTypeV8,
  sphereFeatureType,
  torusFeatureType,
} from "./part-design"
import {
  compoundFeatureType,
  compoundFeatureTypeV2,
  isBodyCombinationV2,
  readCompoundFeatureParameters,
  readUnionFeatureParameters,
  unionFeatureType,
  unionFeatureTypeV2,
} from "./part-design-body-combination"
import { chamferFeatureTypeV3, readChamferFeatureParametersV3 } from "./part-design-chamfer"
import { coilFeatureType, readCoilFeatureParameters } from "./part-design-coil"
import { connectMountsFeatureType } from "./part-design-connect-mounts"
import { draftFeatureType, readDraftFeatureParameters } from "./part-design-draft"
import { filletFeatureTypeV3, readFilletFeatureParametersV3 } from "./part-design-fillet"
import {
  expectedHoleDependencyIds,
  holeFeatureType,
  holeFeatureTypeV2,
  holeFeatureTypeV3,
  holeFeatureTypeV4,
  holeFeatureTypeV5,
  readHoleFeatureParameters,
} from "./part-design-hole"
import { importedFeatureType } from "./part-design-import"
import { loftFeatureType, loftFeatureTypeV2, readLoftFeatureParameters } from "./part-design-loft"
import { loftFeatureTypeV3, readLoftFeatureParametersV3 } from "./part-design-loft-v3"
import { meshImportFeatureType } from "./part-design-mesh-import"
import {
  mirrorFeatureType,
  mirrorFeatureTypeV2,
  mirrorFeatureTypeV3,
  readMirrorFeatureParameters,
  readMirrorFeatureParametersV3,
} from "./part-design-mirror"
import {
  patternFeatureType,
  patternFeatureTypeV2,
  readPatternFeatureParameters,
  readPatternFeatureParametersV2,
} from "./part-design-pattern"
import { patternFeatureTypeV3, readPatternFeatureParametersV3 } from "./part-design-pattern-path"
import { placementFeatureType, readPlacementFeatureParameters } from "./part-design-placement"
import {
  pressPullFeatureType,
  pressPullFeatureTypeV2,
  readPressPullFeatureParameters,
} from "./part-design-press-pull"
import { readScaleFeatureParameters, scaleFeatureType } from "./part-design-scale"
import {
  readShellFeatureParameters,
  shellFeatureType,
  shellFeatureTypeV2,
} from "./part-design-shell"
import {
  readSplitFeatureParameters,
  readSplitFeatureParametersV2,
  splitFeatureType,
  splitFeatureTypeV2,
} from "./part-design-split"
import {
  booleanFeatureTypeV2,
  booleanFeatureTypeV3,
  hasCompleteBooleanBodyDependencies,
  readExactBooleanFeatureParameters,
} from "./part-design-subtract"
import {
  readSweepFeatureParameters,
  readSweepFeatureParametersV2,
  sweepFeatureType,
  sweepFeatureTypeV2,
} from "./part-design-sweep"
import { readThickenFeatureParameters, thickenFeatureType } from "./part-design-thicken"
import {
  readThreadFeatureParameters,
  threadFeatureType,
  threadFeatureTypeV2,
} from "./part-design-thread"
import { referenceFrameInvariant } from "./reference-frame"
import {
  datumPlaneFeatureType,
  datumPlaneFeatureTypeV1,
  datumPointFeatureType,
  hasCompleteDatumPlaneDependencyModel,
  hasCompleteDatumPointDependencyModel,
} from "./reference-geometry"
import {
  isOrphanedModelReference,
  isSketchExternalModelReference,
  type SketchRecord,
  sketchRecordSchema,
} from "./sketch"

const MAX_NODES = 100_256
// Keep the retained graph bounded independently of larger per-record schema limits. The aggregate
// check runs before edge objects, keys, or adjacency sets are allocated.
const MAX_EDGES = 100_000
const MAX_DIAGNOSTICS = 8

export type { DocumentNodeRef, HistoryItemRef }
export { documentNodeRefSchema }

export type DocumentGraphNode = Readonly<{
  ref: DocumentNodeRef
  record: SketchRecord | FeatureRecord | FeatureRecordV1
}>

export type DocumentGraphEdgeRelation =
  | "feature-dependency"
  | "feature-topology-reference"
  | "extrusion-profile"
  | "revolve-profile"
  | "sketch-support"
  | "external-sketch"
  | "semantic-input"

export type DocumentGraphEdge = Readonly<{
  source: DocumentNodeRef
  target: DocumentNodeRef
  relation: DocumentGraphEdgeRelation
}>

export type DocumentGraphDependencyBlocker = Readonly<{
  dependent: DocumentNodeRef
  ownerPath: string
  relation: DocumentGraphEdgeRelation
}>

export type DocumentDependencyModelIssue = Readonly<{
  featureId: FeatureRecord["id"]
  ownerPath: string
  typeKey: string
}>

export type DocumentGraphDiagnostic = Readonly<{
  code:
    | "invalid-sketch"
    | "invalid-feature"
    | "invalid-history"
    | "duplicate-node"
    | "duplicate-history"
    | "missing-node"
    | "history-coverage"
    | "forward-reference"
    | "self-reference"
    | "cycle"
    | "node-limit"
    | "edge-limit"
  message: string
  issues: readonly { path: string; message: string }[]
}>

export type DocumentDependencyGraph = Readonly<{
  nodes: readonly DocumentGraphNode[]
  edges: readonly DocumentGraphEdge[]
  history: readonly HistoryItemRef[]
  evaluationOrder: readonly DocumentNodeRef[]
  dependencyModelIssues: readonly DocumentDependencyModelIssue[]
  getNode: (ref: DocumentNodeRef) => DocumentGraphNode | undefined
  dependenciesOf: (ref: DocumentNodeRef) => readonly DocumentNodeRef[]
  dependentsOf: (ref: DocumentNodeRef) => readonly DocumentNodeRef[]
  deletionBlockersFor: (ref: DocumentNodeRef) => readonly DocumentGraphDependencyBlocker[]
}>

export type DocumentDependencyGraphResult =
  | Readonly<{ ok: true; graph: DocumentDependencyGraph }>
  | Readonly<{ ok: false; diagnostic: DocumentGraphDiagnostic }>

export type LegacyDocumentGraphNode = Readonly<{
  ref: DocumentNodeRef
  record: SketchRecord | FeatureRecord
}>

export type LegacyDocumentDependencyGraph = Readonly<
  Omit<DocumentDependencyGraph, "nodes" | "getNode"> & {
    nodes: readonly LegacyDocumentGraphNode[]
    getNode: (ref: DocumentNodeRef) => LegacyDocumentGraphNode | undefined
  }
>

export type LegacyDocumentDependencyGraphResult =
  | Readonly<{ ok: true; graph: LegacyDocumentDependencyGraph }>
  | Readonly<{ ok: false; diagnostic: DocumentGraphDiagnostic }>

// Slice 0 intentionally derives only the durable built-in relation fields; extension parameters
// are opaque unless a trusted built-in reader recognizes them.

type Input = Readonly<{
  sketches: readonly unknown[]
  features: readonly unknown[]
  history: readonly unknown[]
}>
type VersionedFeatureRecord = FeatureRecord | FeatureRecordV1

export type LegacyDocumentSnapshot = Readonly<Pick<Input, "sketches" | "features">>

export type LegacyHistoryResult =
  | Readonly<{ ok: true; history: readonly HistoryItemRef[] }>
  | GraphFailure

function key(ref: DocumentNodeRef) {
  return `${ref.kind}:${ref.id}`
}

const dependencyCompleteFeatureTypeKeys = new Set([
  featureTypeKey(connectMountsFeatureType.type),
  featureTypeKey(boxFeatureType.type),
  featureTypeKey(importedFeatureType.type),
  featureTypeKey(meshImportFeatureType.type),
  featureTypeKey(cylinderFeatureType.type),
  featureTypeKey(sphereFeatureType.type),
  featureTypeKey(coneFeatureType.type),
  featureTypeKey(coneFeatureTypeV2.type),
  featureTypeKey(pyramidFeatureType.type),
  featureTypeKey(torusFeatureType.type),
  featureTypeKey(booleanFeatureType.type),
  featureTypeKey(filletFeatureType.type),
  featureTypeKey(chamferFeatureType.type),
  featureTypeKey(filletFeatureTypeV2.type),
  featureTypeKey(chamferFeatureTypeV2.type),
])
type BodySelectionParameterReader = (
  feature: Pick<FeatureRecord, "type" | "parameters">,
) => object | null
const bodySelectionParameterReaders = new Map<string, BodySelectionParameterReader>([
  [featureTypeKey(booleanFeatureTypeV2.type), readExactBooleanFeatureParameters],
  [featureTypeKey(booleanFeatureTypeV3.type), readExactBooleanFeatureParameters],
  [featureTypeKey(placementFeatureType.type), readPlacementFeatureParameters],
  [featureTypeKey(mirrorFeatureType.type), readMirrorFeatureParameters],
  [featureTypeKey(mirrorFeatureTypeV2.type), readMirrorFeatureParameters],
  [featureTypeKey(mirrorFeatureTypeV3.type), readMirrorFeatureParametersV3],
  [featureTypeKey(threadFeatureType.type), readThreadFeatureParameters],
  [featureTypeKey(threadFeatureTypeV2.type), readThreadFeatureParameters],
  [featureTypeKey(patternFeatureType.type), readPatternFeatureParameters],
  [featureTypeKey(patternFeatureTypeV2.type), readPatternFeatureParametersV2],
  [featureTypeKey(chamferFeatureTypeV3.type), readChamferFeatureParametersV3],
  [featureTypeKey(filletFeatureTypeV3.type), readFilletFeatureParametersV3],
  [featureTypeKey(pressPullFeatureType.type), readPressPullFeatureParameters],
  [featureTypeKey(pressPullFeatureTypeV2.type), readPressPullFeatureParameters],
  [featureTypeKey(shellFeatureType.type), readShellFeatureParameters],
  [featureTypeKey(shellFeatureTypeV2.type), readShellFeatureParameters],
  [featureTypeKey(draftFeatureType.type), readDraftFeatureParameters],
  [featureTypeKey(thickenFeatureType.type), readThickenFeatureParameters],
  [featureTypeKey(scaleFeatureType.type), readScaleFeatureParameters],
  [featureTypeKey(splitFeatureType.type), readSplitFeatureParameters],
  [featureTypeKey(splitFeatureTypeV2.type), readSplitFeatureParametersV2],
  [featureTypeKey(compoundFeatureType.type), readCompoundFeatureParameters],
  [featureTypeKey(compoundFeatureTypeV2.type), readCompoundFeatureParameters],
  [featureTypeKey(unionFeatureType.type), readUnionFeatureParameters],
  [featureTypeKey(unionFeatureTypeV2.type), readUnionFeatureParameters],
])
const revolveTypeKeys = new Set(
  [
    revolveFeatureType,
    revolveFeatureTypeV5,
    revolveFeatureTypeV6,
    revolveFeatureTypeV7,
    revolveFeatureTypeV8,
    legacyRevolveFeatureType,
    legacyRevolveFeatureTypeV2,
    legacyRevolveFeatureTypeV3,
  ].map(({ type }) => featureTypeKey(type)),
)
const extrusionTypeKeys = new Set(
  [
    legacyExtrusionFeatureType,
    extrusionFeatureType,
    extrusionFeatureTypeV3,
    extrusionFeatureTypeV4,
    extrusionFeatureTypeV5,
    extrusionFeatureTypeV6,
    extrusionFeatureTypeV7,
    extrusionFeatureTypeV8,
  ].map(({ type }) => featureTypeKey(type)),
)
const multiProfileResultTypeKeys = new Set([
  featureTypeKey(extrusionFeatureTypeV3.type),
  featureTypeKey(revolveFeatureTypeV5.type),
])
const sketchSolidFeatureTypeKeys = new Set([
  featureTypeKey(loftFeatureType.type),
  featureTypeKey(loftFeatureTypeV2.type),
  featureTypeKey(loftFeatureTypeV3.type),
  featureTypeKey(sweepFeatureType.type),
  featureTypeKey(sweepFeatureTypeV2.type),
  featureTypeKey(patternFeatureTypeV3.type),
])

function sketchSolidSemanticInputs(feature: VersionedFeatureRecord) {
  if (!sketchSolidFeatureTypeKeys.has(featureTypeKey(feature.type))) return null
  const projection = projectFirstPartyFeatureSemanticInputs(feature)
  return projection.recognized && projection.ok ? projection.inputs : null
}

const dependencyModelParameterReaders = new Map<string, (feature: FeatureRecord) => object | null>([
  [featureTypeKey(holeFeatureType.type), readHoleFeatureParameters],
  [featureTypeKey(holeFeatureTypeV2.type), readHoleFeatureParameters],
  [featureTypeKey(holeFeatureTypeV3.type), readHoleFeatureParameters],
  [featureTypeKey(holeFeatureTypeV4.type), readHoleFeatureParameters],
  [featureTypeKey(holeFeatureTypeV5.type), readHoleFeatureParameters],
  [featureTypeKey(loftFeatureType.type), readLoftFeatureParameters],
  [featureTypeKey(loftFeatureTypeV2.type), readLoftFeatureParameters],
  [featureTypeKey(loftFeatureTypeV3.type), readLoftFeatureParametersV3],
  [featureTypeKey(sweepFeatureType.type), readSweepFeatureParameters],
  [featureTypeKey(sweepFeatureTypeV2.type), readSweepFeatureParametersV2],
  [featureTypeKey(coilFeatureType.type), readCoilFeatureParameters],
  [featureTypeKey(patternFeatureTypeV3.type), readPatternFeatureParametersV3],
  ...[...extrusionTypeKeys].map((typeKey) => [typeKey, readExtrusionFeatureParameters] as const),
  ...[...revolveTypeKeys].map((typeKey) => [typeKey, readRevolveFeatureParameters] as const),
])

function referenceBodySelectionParameters(feature: FeatureRecord) {
  const thread = readThreadFeatureParameters(feature)
  const draft = readDraftFeatureParameters(feature)
  return (
    (draft && { targetBody: draft.targetBody, plane: draft.neutralPlane }) ??
    readMirrorFeatureParametersV3(feature) ??
    readSplitFeatureParametersV2(feature) ??
    readPatternFeatureParametersV2(feature) ??
    (thread && typeof thread.axis !== "string" ? thread : null)
  )
}

function hasCompleteBodySelectionDependencies(
  feature: FeatureRecord,
  readParameters: BodySelectionParameterReader,
) {
  if (readExactBooleanFeatureParameters(feature)) return hasCompleteBooleanBodyDependencies(feature)
  const bodies = featureBodyDependencies(feature).map(({ featureId }) => featureId)
  const referenceParameters = referenceBodySelectionParameters(feature)
  if (referenceParameters) {
    const support =
      "plane" in referenceParameters ? referenceParameters.plane : referenceParameters.axis
    return (
      referenceFrameInvariant(feature, referenceParameters.targetBody.featureId, support).length ===
      0
    )
  }
  return (
    readParameters(feature) !== null &&
    orderedIdsMatch(
      feature.dependencies,
      isBodyCombinationV2(feature) ? [...new Set(bodies)] : bodies,
    )
  )
}

function hasCompleteDependencyModel(feature: FeatureRecord | FeatureRecordV1) {
  if (isMissingInputFeature(feature))
    return missingInputFeatureParametersSchema.safeParse(feature.parameters).success
  if (feature.schemaVersion === 1) return feature.semanticInputs !== null
  const typeKey = featureTypeKey(feature.type)
  const readBodySelectionParameters = bodySelectionParameterReaders.get(typeKey)
  if (readBodySelectionParameters)
    return hasCompleteBodySelectionDependencies(feature, readBodySelectionParameters)
  const readParameters = dependencyModelParameterReaders.get(typeKey)
  if (readParameters) return readParameters(feature) !== null
  if (
    typeKey === featureTypeKey(datumPlaneFeatureTypeV1.type) ||
    typeKey === featureTypeKey(datumPlaneFeatureType.type)
  ) {
    return hasCompleteDatumPlaneDependencyModel(feature)
  }
  if (typeKey === featureTypeKey(datumPointFeatureType.type))
    return hasCompleteDatumPointDependencyModel(feature)
  return dependencyCompleteFeatureTypeKeys.has(typeKey)
}

function dependencyModelIssues(features: readonly VersionedFeatureRecord[]) {
  return features.flatMap((feature, index): readonly DocumentDependencyModelIssue[] =>
    hasCompleteDependencyModel(feature)
      ? []
      : [
          {
            featureId: feature.id,
            ownerPath: `features.${index}.type`,
            typeKey: featureTypeKey(feature.type),
          },
        ],
  )
}

function diagnostic(
  code: DocumentGraphDiagnostic["code"],
  message: string,
  issues: readonly { path: string; message: string }[] = [],
): GraphFailure {
  return { ok: false, diagnostic: { code, message, issues: issues.slice(0, MAX_DIAGNOSTICS) } }
}

function invalidRecord(code: "invalid-sketch" | "invalid-feature", index: number, error: ZodError) {
  return diagnostic(
    code,
    `The ${code === "invalid-sketch" ? "sketch" : "feature"} at index ${index} is invalid.`,
    error.issues.map((issue) => ({
      path: `${index}.${issue.path.join(".")}`,
      message: issue.message,
    })),
  )
}

function asRef(value: unknown) {
  const parsed = documentNodeRefSchema.safeParse(value)
  return parsed.success ? parsed.data : undefined
}

type IndexedDocument = Readonly<{
  sketches: readonly SketchRecord[]
  features: readonly VersionedFeatureRecord[]
  nodes: readonly DocumentGraphNode[]
  byKey: ReadonlyMap<string, DocumentGraphNode>
}>

type IndexedHistory = Readonly<{
  history: readonly HistoryItemRef[]
  historyIndex: ReadonlyMap<string, number>
}>

type CollectedEdges = Readonly<{
  edges: readonly DocumentGraphEdge[]
  dependencies: ReadonlyMap<string, ReadonlySet<string>>
  dependents: ReadonlyMap<string, ReadonlySet<string>>
  ownerPathByEdge: ReadonlyMap<string, string>
}>

type GraphFailure = Extract<DocumentDependencyGraphResult, { ok: false }>

function isFailure<T>(value: GraphFailure | T): value is GraphFailure {
  return isAnyObject(value) && "ok" in value && value.ok === false
}

function parseSketches(values: readonly unknown[]): GraphFailure | readonly SketchRecord[] {
  const sketches: SketchRecord[] = []
  for (const [index, value] of values.entries()) {
    const parsed = sketchRecordSchema.safeParse(value)
    if (!parsed.success) return invalidRecord("invalid-sketch", index, parsed.error)
    sketches.push(parsed.data)
  }
  return sketches
}

function selfFeatureDependencyIndex(value: unknown) {
  if (!isAnyObject(value) || !isString(value.id) || !isArray(value.dependencies)) return
  const index = value.dependencies.indexOf(value.id)
  return index >= 0 ? index : undefined
}

function parseFeatures(
  values: readonly unknown[],
): GraphFailure | readonly VersionedFeatureRecord[] {
  const features: VersionedFeatureRecord[] = []
  for (const [index, value] of values.entries()) {
    const dependencyIndex = selfFeatureDependencyIndex(value)
    if (dependencyIndex !== undefined)
      return diagnostic("self-reference", "A node cannot reference itself.", [
        {
          path: `features.${index}.dependencies.${dependencyIndex}`,
          message: "A feature cannot depend on itself.",
        },
      ])
    const parsed = versionedFeatureRecordSchema.safeParse(value)
    if (!parsed.success) return invalidRecord("invalid-feature", index, parsed.error)
    features.push(parsed.data)
  }
  return features
}

function indexNodes(
  sketches: readonly SketchRecord[],
  features: readonly VersionedFeatureRecord[],
): GraphFailure | Pick<IndexedDocument, "nodes" | "byKey"> {
  const nodes: DocumentGraphNode[] = [
    ...sketches.map((record) => ({
      ref: { kind: "sketch", id: record.id } as DocumentNodeRef,
      record,
    })),
    ...features.map((record) => ({
      ref: { kind: "feature", id: record.id } as DocumentNodeRef,
      record,
    })),
  ]
  const byKey = new Map<string, DocumentGraphNode>()
  for (const node of nodes) {
    if (byKey.has(key(node.ref)))
      return diagnostic("duplicate-node", `Duplicate ${node.ref.kind} ID.`, [
        { path: node.ref.id, message: "IDs must be unique." },
      ])
    byKey.set(key(node.ref), node)
  }
  return { nodes, byKey }
}

function shallowFeatureRelationCount(features: readonly unknown[]) {
  // Reserve one possible sketch-profile relation per feature before feature-specific parsing.
  let count = features.length
  for (const feature of features) {
    if (!isAnyObject(feature)) continue
    if (isArray(feature.dependencies)) count += feature.dependencies.length
    if (isArray(feature.references)) count += feature.references.length
    if (isArray(feature.semanticInputs)) count += feature.semanticInputs.length
    if (count > MAX_EDGES) return count
  }
  return count
}

function shallowSketchRelationCount(sketches: readonly unknown[]) {
  let count = 0
  for (const sketch of sketches) {
    if (!isAnyObject(sketch)) continue
    if (sketch.support !== undefined) count += 1
    if (isArray(sketch.externalReferences)) count += sketch.externalReferences.length
    if (count > MAX_EDGES) return count
  }
  return count
}

type RawRecordInput = Readonly<Pick<Input, "sketches" | "features">>

function boundedRecordInput(input: Input): GraphFailure | RawRecordInput {
  if (!isArray(input?.sketches) || !isArray(input?.features))
    return diagnostic(
      "invalid-history",
      "Document graph input must contain sketches, features, and history arrays.",
    )
  if (input.sketches.length + input.features.length > MAX_NODES)
    return diagnostic("node-limit", `Document graph nodes are limited to ${MAX_NODES}.`)
  const relationCount =
    shallowFeatureRelationCount(input.features) + shallowSketchRelationCount(input.sketches)
  if (relationCount > MAX_EDGES)
    return diagnostic("edge-limit", `Document graph edges are limited to ${MAX_EDGES}.`)
  return input
}

function parseRecords(input: Input): GraphFailure | IndexedDocument {
  const bounded = boundedRecordInput(input)
  if (isFailure(bounded)) return bounded
  const sketches = parseSketches(bounded.sketches)
  if (isFailure(sketches)) return sketches
  const features = parseFeatures(bounded.features)
  if (isFailure(features)) return features
  const index = indexNodes(sketches, features)
  if (isFailure(index)) return index
  return { sketches, features, ...index }
}

function indexHistory(
  historyInput: readonly unknown[],
  document: IndexedDocument,
): GraphFailure | IndexedHistory {
  const history: HistoryItemRef[] = []
  const historyKeys = new Set<string>()
  for (const [index, value] of historyInput.entries()) {
    const ref = asRef(value)
    if (!ref)
      return diagnostic("invalid-history", "History contains a malformed item.", [
        { path: `${index}`, message: "Expected a sketch or feature reference." },
      ])
    const refKey = key(ref)
    if (historyKeys.has(refKey))
      return diagnostic("duplicate-history", "History contains a duplicate item.", [
        { path: `${index}`, message: "History IDs must be unique." },
      ])
    if (!document.byKey.has(refKey))
      return diagnostic("missing-node", "History references a missing document node.", [
        { path: `${index}`, message: "Referenced node does not exist." },
      ])
    historyKeys.add(refKey)
    history.push(ref)
  }
  if (
    history.length !== document.nodes.length ||
    document.nodes.some((node) => !historyKeys.has(key(node.ref)))
  )
    return diagnostic("history-coverage", "History must cover every document node exactly once.")
  return { history, historyIndex: new Map(history.map((item, index) => [key(item), index])) }
}

type EdgeState = {
  edges: DocumentGraphEdge[]
  edgeSet: Set<string>
  ownerPathByEdge: Map<string, string>
}

type RelationCandidate = Readonly<{
  source: DocumentNodeRef
  target: DocumentNodeRef
  relation: DocumentGraphEdgeRelation
  missingMessage: string
  issue: Readonly<{ path: string; message: string }>
}>

function declaredSemanticInputs(feature: VersionedFeatureRecord) {
  return feature.schemaVersion === 1 ? feature.semanticInputs : sketchSolidSemanticInputs(feature)
}

function featureRelationCount(feature: VersionedFeatureRecord) {
  return (
    feature.dependencies.length +
    feature.references.length +
    (declaredSemanticInputs(feature)?.length ?? 0) +
    (extrusionProfileCandidate(feature as FeatureRecord, 0).length ||
      (hasProfileRelation(feature as FeatureRecord) ? 1 : 0))
  )
}

function relationCount(document: IndexedDocument) {
  const featureCount = document.features.reduce(
    (count, feature) => count + featureRelationCount(feature),
    0,
  )
  return document.sketches.reduce(
    (count, sketch) => count + (sketch.support ? 1 : 0) + (sketch.externalReferences?.length ?? 0),
    featureCount,
  )
}

function hasProfileRelation(feature: FeatureRecord) {
  return Boolean(
    readExtrusionFeatureParameters(feature) ||
      readRevolveFeatureParameters(feature) ||
      (feature.schemaVersion === 0 && readHoleFeatureParameters(feature)),
  )
}

function addEdge(state: EdgeState, candidate: RelationCandidate): void {
  const relationKey = edgeKey(candidate.source, candidate.target, candidate.relation)
  if (state.edgeSet.has(relationKey)) return
  state.edgeSet.add(relationKey)
  state.ownerPathByEdge.set(relationKey, candidate.issue.path)
  state.edges.push({
    source: candidate.source,
    target: candidate.target,
    relation: candidate.relation,
  })
}

function edgeKey(
  source: DocumentNodeRef,
  target: DocumentNodeRef,
  relation: DocumentGraphEdgeRelation,
) {
  return `${key(source)}>${key(target)}:${relation}`
}

function validateRelationSource(
  document: IndexedDocument,
  candidate: RelationCandidate,
): GraphFailure | undefined {
  if (
    candidate.source.kind === candidate.target.kind &&
    candidate.source.id === candidate.target.id
  )
    return diagnostic("self-reference", "A node cannot reference itself.", [candidate.issue])
  if (!document.byKey.has(key(candidate.source)))
    return diagnostic("missing-node", candidate.missingMessage, [candidate.issue])
}

function featureTopologyCandidates(feature: FeatureRecord, featureIndex: number) {
  const target: DocumentNodeRef = { kind: "feature", id: feature.id }
  return feature.references.map(
    (reference, index): RelationCandidate => ({
      source: { kind: "feature", id: reference.featureId },
      target,
      relation: "feature-topology-reference",
      missingMessage: "A topology reference references a missing feature.",
      issue: {
        path: `features.${featureIndex}.references.${index}.featureId`,
        message: "Referenced feature does not exist.",
      },
    }),
  )
}

function featureDependencyCandidates(feature: FeatureRecord, featureIndex: number) {
  const target: DocumentNodeRef = { kind: "feature", id: feature.id }
  return feature.dependencies.map(
    (dependencyId, index): RelationCandidate => ({
      source: { kind: "feature", id: dependencyId },
      target,
      relation: "feature-dependency",
      missingMessage: "A feature dependency references a missing feature.",
      issue: {
        path: `features.${featureIndex}.dependencies.${index}`,
        message: "Referenced feature does not exist.",
      },
    }),
  )
}

function extrusionProfileCandidate(
  feature: FeatureRecord,
  featureIndex: number,
): RelationCandidate[] {
  const extrusion = readExtrusionFeatureParameters(feature)
  if (!extrusion) return []
  const candidates: RelationCandidate[] = []
  const seen = new Set<string>()
  const profiles = extrusion.profiles?.profiles ?? [extrusion.profile]
  for (const [index, { sketchId }] of profiles.entries()) {
    if (seen.has(sketchId)) continue
    seen.add(sketchId)
    candidates.push({
      source: { kind: "sketch", id: sketchId },
      target: { kind: "feature", id: feature.id },
      relation: "extrusion-profile",
      missingMessage: "An extrusion profile references a missing sketch.",
      issue: {
        path: `features.${featureIndex}.parameters.${extrusion.profiles ? `profiles.profiles.${index}` : "profile"}.sketchId`,
        message: "Referenced sketch does not exist.",
      },
    })
  }
  return candidates
}

function revolveProfileCandidate(
  feature: FeatureRecord,
  featureIndex: number,
): RelationCandidate | undefined {
  const revolve = readRevolveFeatureParameters(feature)
  if (!revolve) return
  return {
    source: { kind: "sketch", id: revolve.profile.sketchId },
    target: { kind: "feature", id: feature.id },
    relation: "revolve-profile",
    missingMessage: "A revolve profile references a missing sketch.",
    issue: {
      path: `features.${featureIndex}.parameters.${revolve.profiles ? "profiles.profiles.0" : "profile"}.sketchId`,
      message: "Referenced sketch does not exist.",
    },
  }
}

function holeSketchCandidate(
  feature: VersionedFeatureRecord,
  index: number,
): RelationCandidate | undefined {
  if (feature.schemaVersion !== 0) return
  const parameters = readHoleFeatureParameters(feature)
  if (!parameters) return
  return {
    source: { kind: "sketch", id: parameters.sketchId },
    target: { kind: "feature", id: feature.id },
    relation: "semantic-input",
    missingMessage: "A hole references a missing sketch.",
    issue: {
      path: `features.${index}.parameters.sketchId`,
      message: "Referenced sketch does not exist.",
    },
  }
}

function semanticInputCandidates(
  feature: VersionedFeatureRecord,
  featureIndex: number,
): RelationCandidate[] {
  const inputs = declaredSemanticInputs(feature)
  return inputs
    ? inputs.map(
        (input, index): RelationCandidate => ({
          source: input,
          target: { kind: "feature", id: feature.id },
          relation: "semantic-input",
          missingMessage: "A semantic input references a missing document node.",
          issue: {
            path: `features.${featureIndex}.${feature.schemaVersion === 1 ? "semanticInputs" : "parameters"}.${index}`,
            message: "Referenced document node does not exist.",
          },
        }),
      )
    : []
}

function featureCandidates(feature: VersionedFeatureRecord, featureIndex: number) {
  const profile = extrusionProfileCandidate(feature as FeatureRecord, featureIndex)
  const revolveProfile = revolveProfileCandidate(feature as FeatureRecord, featureIndex)
  const holeSketch = holeSketchCandidate(feature, featureIndex)
  return [
    ...featureDependencyCandidates(feature as FeatureRecord, featureIndex),
    ...featureTopologyCandidates(feature as FeatureRecord, featureIndex),
    ...profile,
    ...(revolveProfile ? [revolveProfile] : []),
    ...(holeSketch ? [holeSketch] : []),
    ...semanticInputCandidates(feature, featureIndex),
  ]
}

function sketchCandidates(sketch: SketchRecord, sketchIndex: number) {
  const target: DocumentNodeRef = { kind: "sketch", id: sketch.id }
  const support: RelationCandidate[] = sketch.support
    ? [
        {
          source: { kind: "feature", id: sketch.support.reference.featureId },
          target,
          relation: "sketch-support",
          missingMessage: "Sketch support references a missing feature.",
          issue: {
            path: `sketches.${sketchIndex}.support.reference.featureId`,
            message: "Referenced feature does not exist.",
          },
        },
      ]
    : []
  const external = (sketch.externalReferences ?? []).flatMap(
    (reference, index): RelationCandidate[] => {
      if (isOrphanedModelReference(reference)) return []
      if (isSketchExternalModelReference(reference)) {
        return [
          {
            source: { kind: "feature", id: reference.reference.featureId },
            target,
            relation: "feature-topology-reference",
            missingMessage: "External model reference is missing its source feature.",
            issue: {
              path: `sketches.${sketchIndex}.externalReferences.${index}.reference.featureId`,
              message: "Referenced feature does not exist.",
            },
          },
        ]
      }
      return [
        {
          source: { kind: "sketch", id: reference.sourceSketchId },
          target,
          relation: "external-sketch",
          missingMessage: "External sketch reference is missing its source sketch.",
          issue: {
            path: `sketches.${sketchIndex}.externalReferences.${index}.sourceSketchId`,
            message: "Referenced sketch does not exist.",
          },
        },
      ]
    },
  )
  return [...support, ...external]
}

function collectRelationCandidates(document: IndexedDocument) {
  return [
    ...document.features.flatMap(featureCandidates),
    ...document.sketches.flatMap(sketchCandidates),
  ]
}

function validateCandidates(
  document: IndexedDocument,
  candidates: readonly RelationCandidate[],
): GraphFailure | undefined {
  for (const candidate of candidates) {
    const invalid = validateRelationSource(document, candidate)
    if (invalid) return invalid
  }
}

function validateFirstPartySemanticInputs(
  feature: FeatureRecordV1,
  index: number,
): GraphFailure | undefined {
  const projection = projectFirstPartyFeatureSemanticInputs(feature)
  if (!projection.recognized) return
  if (!projection.ok)
    return diagnostic("invalid-feature", projection.message, [
      { path: `features.${index}.parameters`, message: projection.message },
    ])
  if (sameDocumentNodeRefs(feature.semanticInputs, projection.inputs)) return
  return diagnostic(
    "invalid-feature",
    "A first-party feature semantic-input declaration does not match its parameters.",
    [
      {
        path: `features.${index}.semanticInputs`,
        message: "Semantic inputs must exactly match the first-party feature parameters.",
      },
    ],
  )
}

function validateFeatureIntent(
  document: IndexedDocument,
  feature: VersionedFeatureRecord,
  index: number,
) {
  const semanticFailure =
    feature.schemaVersion === 1 ? validateFirstPartySemanticInputs(feature, index) : undefined
  return (
    semanticFailure ??
    validateExtrusionSupportIntent(document, feature, index) ??
    validateRevolveSupportIntent(document, feature, index) ??
    validateHoleSupportIntent(document, feature, index) ??
    validateShellOpeningIntent(document, feature, index) ??
    validateMultiProfileResultInputs(document, feature, index)
  )
}

function validateShellOpeningIntent(
  document: IndexedDocument,
  feature: VersionedFeatureRecord,
  index: number,
): GraphFailure | undefined {
  if (featureTypeKey(feature.type) !== featureTypeKey(shellFeatureTypeV2.type)) return
  const shell = readShellFeatureParameters(feature)
  if (!shell) return
  const source = document.byKey.get(key({ kind: "feature", id: shell.targetBody.featureId }))
  if (source?.ref.kind !== "feature" || !("type" in source.record)) return
  const extrusion = readExtrusionFeatureParameters(source.record)
  if (!extrusion || extrusion.operation === "new") return
  const unsafeOpening = shell.openings.findIndex(({ semanticRole }) => semanticRole !== undefined)
  if (unsafeOpening < 0) return
  return diagnostic(
    "invalid-feature",
    "Shell openings on modifier Extrusions require signatures or native history.",
    [
      {
        path: `features.${index}.parameters.openings.${unsafeOpening}.semanticRole`,
        message: "Modifier Extrusion face roles cannot be persisted as durable Shell identities.",
      },
    ],
  )
}

function validateFeatureSources(document: IndexedDocument): GraphFailure | undefined {
  for (const [index, feature] of document.features.entries()) {
    const intentFailure = validateFeatureIntent(document, feature, index)
    if (intentFailure) return intentFailure
    const profile = extrusionProfileCandidate(feature as FeatureRecord, index)
    const revolveProfile = revolveProfileCandidate(feature as FeatureRecord, index)
    const holeSketch = holeSketchCandidate(feature, index)
    const invalid = validateCandidates(document, [
      ...featureTopologyCandidates(feature as FeatureRecord, index),
      ...featureDependencyCandidates(feature as FeatureRecord, index),
      ...profile,
      ...(revolveProfile ? [revolveProfile] : []),
      ...(holeSketch ? [holeSketch] : []),
      ...semanticInputCandidates(feature, index),
    ])
    if (invalid) return invalid
  }
}

function legacyProfileNeedsTarget(feature: FeatureRecord) {
  const profile = readExtrusionFeatureParameters(feature) ?? readRevolveFeatureParameters(feature)
  return profile !== null && profile.operation !== "new"
}
function modifyingInputIndexes(feature: VersionedFeatureRecord) {
  if (readExactBooleanFeatureParameters(feature)) return []
  const revolve = readRevolveFeatureParameters(feature as FeatureRecord)
  if (revolve?.targetBody) return []
  if (readHoleFeatureParameters(feature)) return [0]
  if (featureTypeKey(feature.type) === featureTypeKey(booleanFeatureType.type))
    return feature.dependencies.map((_, index) => index)
  return legacyProfileNeedsTarget(feature as FeatureRecord) ? [0] : []
}

function validateMultiProfileResultInputs(
  document: IndexedDocument,
  feature: VersionedFeatureRecord,
  featureIndex: number,
): GraphFailure | undefined {
  const invalidDependencyIndex = modifyingInputIndexes(feature).find((dependencyIndex) => {
    const dependencyId = feature.dependencies[dependencyIndex]
    if (!dependencyId) return false
    const source = document.byKey.get(key({ kind: "feature", id: dependencyId }))
    if (source?.ref.kind !== "feature" || !("type" in source.record)) return false
    const sourceTypeKey = featureTypeKey(source.record.type)
    if (multiProfileResultTypeKeys.has(sourceTypeKey)) return true
    if (sourceTypeKey !== featureTypeKey(extrusionFeatureTypeV5.type)) return false
    const extrusion = readExtrusionFeatureParameters(source.record as FeatureRecord)
    return extrusion?.operation === "new" && (extrusion.profiles?.profiles.length ?? 0) > 1
  })
  if (invalidDependencyIndex === undefined) return
  return diagnostic(
    "invalid-feature",
    "Multi-profile results cannot be used as modifying feature inputs.",
    [
      {
        path: `features.${featureIndex}.dependencies.${invalidDependencyIndex}`,
        message:
          "Select a single-solid result until stable per-solid multi-profile result identity is available.",
      },
    ],
  )
}

function validateHoleSupportIntent(
  document: IndexedDocument,
  feature: VersionedFeatureRecord,
  index: number,
): GraphFailure | undefined {
  const parameters = readHoleFeatureParameters(feature)
  if (!parameters) return
  const sketch = document.sketches.find(({ id }) => id === parameters.sketchId)
  if (!sketch) return
  const target = feature.dependencies[0]
  const references = sketch.support ? [sketch.support.reference] : []
  if (
    target &&
    orderedIdsMatch(
      feature.dependencies,
      expectedHoleDependencyIds(target, sketch.support?.reference.featureId ?? null),
    ) &&
    canonicalJson(feature.references) === canonicalJson(references)
  )
    return
  return diagnostic(
    "invalid-feature",
    "A hole must retain its target and source sketch support intent.",
    [
      {
        path: `features.${index}`,
        message:
          "Hole inputs must contain the target first and distinct sketch support, with matching support references.",
      },
    ],
  )
}

function validateExtrusionSupportIntent(
  document: IndexedDocument,
  feature: VersionedFeatureRecord,
  index: number,
): GraphFailure | undefined {
  if (feature.type.schemaVersion !== 8) return
  const extrusion = readExtrusionFeatureParameters(feature)
  if (!extrusion) return
  const references = (extrusion.profiles?.profiles ?? [extrusion.profile])
    .flatMap(({ sketchId }) => {
      const reference = document.sketches.find(({ id }) => id === sketchId)?.support?.reference
      return reference ? [reference] : []
    })
    .filter(
      (reference, position, values) =>
        values.findIndex((candidate) => canonicalJson(candidate) === canonicalJson(reference)) ===
        position,
    )
  if (canonicalJson(feature.references) === canonicalJson(references)) return
  return diagnostic("invalid-feature", "Extrusion must retain every selected sketch support.", [
    {
      path: `features.${index}.references`,
      message:
        "Extrusion references must match all selected sketch supports in canonical selector order.",
    },
  ])
}

function validateRevolveSupportIntent(
  document: IndexedDocument,
  feature: VersionedFeatureRecord,
  featureIndex: number,
): GraphFailure | undefined {
  const revolve = readRevolveFeatureParameters(feature as FeatureRecord)
  if (!revolve) return
  const sketch = document.sketches.find(({ id }) => id === revolve.profile.sketchId)
  if (!sketch) return
  const expectedReferences = sketch.support ? [sketch.support.reference] : []
  const supportFeatureId = sketch.support?.reference.featureId
  const issues = [
    revolveReferenceIssue(feature, featureIndex, expectedReferences),
    revolveDependencyOrderIssue(feature, featureIndex, revolve, supportFeatureId),
  ].flatMap((issue) => (issue ? [issue] : []))
  if (issues.length === 0) return
  return diagnostic(
    "invalid-feature",
    "A revolve must retain its source sketch support intent.",
    issues,
  )
}

function revolveReferenceIssue(
  feature: VersionedFeatureRecord,
  featureIndex: number,
  expectedReferences: readonly unknown[],
) {
  if (canonicalJson(feature.references) === canonicalJson(expectedReferences)) return null
  return {
    path: `features.${featureIndex}.references`,
    message: "Revolve references must exactly match the selected profile sketch support.",
  }
}

function revolveDependencyOrderIssue(
  feature: VersionedFeatureRecord,
  featureIndex: number,
  revolve: NonNullable<ReturnType<typeof readRevolveFeatureParameters>>,
  supportFeatureId: FeatureId | undefined,
) {
  const targetFeatureId = revolve.operation === "new" ? null : (feature.dependencies[0] ?? null)
  const expectedDependencyOrder = expectedRevolveDependencyIds(
    revolve,
    targetFeatureId,
    supportFeatureId ? [supportFeatureId] : [],
  )
  const matches = !(
    (revolve.operation !== "new" && targetFeatureId === null) ||
    !orderedIdsMatch(feature.dependencies, expectedDependencyOrder)
  )
  if (matches) return null
  return {
    path: `features.${featureIndex}.dependencies`,
    message:
      revolve.operation === "new"
        ? "New-body revolve dependencies must contain the profile support owner and model-edge axis source in canonical order."
        : "Modifying revolve dependencies must contain the target first, followed by distinct profile support and model-edge axis sources.",
  }
}

function orderedIdsMatch(actual: readonly FeatureId[], expected: readonly FeatureId[]) {
  return (
    actual.length === expected.length &&
    actual.every((dependency, index) => dependency === expected[index])
  )
}

function sameDocumentNodeRefs(
  actual: readonly DocumentNodeRef[] | null,
  expected: readonly DocumentNodeRef[],
) {
  return (
    actual !== null &&
    actual.length === expected.length &&
    actual.every((ref, index) => {
      const expectedRef = expected[index]
      return expectedRef !== undefined && key(ref) === key(expectedRef)
    })
  )
}

function validateSketchSources(document: IndexedDocument): GraphFailure | undefined {
  for (const [index, sketch] of document.sketches.entries()) {
    const invalid = validateCandidates(document, sketchCandidates(sketch, index))
    if (invalid) return invalid
  }
}

function validateDocumentSources(document: IndexedDocument) {
  return validateFeatureSources(document) ?? validateSketchSources(document)
}

function buildAdjacency(
  nodes: readonly DocumentGraphNode[],
  edges: readonly DocumentGraphEdge[],
): Pick<CollectedEdges, "dependencies" | "dependents"> {
  const dependencies = new Map<string, Set<string>>()
  const dependents = new Map<string, Set<string>>()
  for (const node of nodes) {
    dependencies.set(key(node.ref), new Set())
    dependents.set(key(node.ref), new Set())
  }
  for (const edge of edges) {
    dependencies.get(key(edge.target))?.add(key(edge.source))
    dependents.get(key(edge.source))?.add(key(edge.target))
  }
  return { dependencies, dependents }
}

function collectEdges(document: IndexedDocument): GraphFailure | CollectedEdges {
  if (relationCount(document) > MAX_EDGES)
    return diagnostic("edge-limit", `Document graph edges are limited to ${MAX_EDGES}.`)
  const invalidSource = validateDocumentSources(document)
  if (invalidSource) return invalidSource
  const candidates = collectRelationCandidates(document)
  const state: EdgeState = { edges: [], edgeSet: new Set(), ownerPathByEdge: new Map() }
  for (const candidate of candidates) addEdge(state, candidate)
  return {
    edges: state.edges,
    ownerPathByEdge: state.ownerPathByEdge,
    ...buildAdjacency(document.nodes, state.edges),
  }
}

function residualIndegree(
  history: IndexedHistory,
  collected: CollectedEdges,
): ReadonlyMap<string, number> {
  const indegree = new Map(
    [...collected.dependencies].map(([nodeKey, dependencies]) => [nodeKey, dependencies.size]),
  )
  const queue = history.history.filter((ref) => indegree.get(key(ref)) === 0).map(key)
  for (let index = 0; index < queue.length; index += 1) {
    const nodeKey = queue[index] as string
    for (const dependent of collected.dependents.get(nodeKey) ?? []) {
      const degree = (indegree.get(dependent) ?? 1) - 1
      indegree.set(dependent, degree)
      if (degree === 0) queue.push(dependent)
    }
  }
  return indegree
}

type CyclePair = Readonly<{ sourceKey: string; targetKey: string }>

function cyclePairs(
  history: IndexedHistory,
  collected: CollectedEdges,
  indegree: ReadonlyMap<string, number>,
): readonly CyclePair[] {
  const start = history.history.find((ref) => (indegree.get(key(ref)) ?? 0) > 0)
  if (!start) return []
  const seenAt = new Map<string, number>()
  const transitions: CyclePair[] = []
  let current = key(start)
  while (!seenAt.has(current)) {
    seenAt.set(current, transitions.length)
    const source = [...(collected.dependencies.get(current) ?? [])].find(
      (candidate) => (indegree.get(candidate) ?? 0) > 0,
    )
    if (!source) return []
    transitions.push({ sourceKey: source, targetKey: current })
    current = source
  }
  const cycleStart = seenAt.get(current) ?? 0
  return transitions.slice(cycleStart, cycleStart + MAX_DIAGNOSTICS)
}

function pairKey(sourceKey: string, targetKey: string) {
  return `${sourceKey}>${targetKey}`
}

function cycleIssues(
  history: IndexedHistory,
  collected: CollectedEdges,
  indegree: ReadonlyMap<string, number>,
) {
  const firstEdgeByPair = new Map<string, DocumentGraphEdge>()
  for (const edge of collected.edges) {
    const pair = pairKey(key(edge.source), key(edge.target))
    if (!firstEdgeByPair.has(pair)) firstEdgeByPair.set(pair, edge)
  }
  return cyclePairs(history, collected, indegree).flatMap(({ sourceKey, targetKey }) => {
    const edge = firstEdgeByPair.get(pairKey(sourceKey, targetKey))
    if (!edge) return []
    return [
      {
        path:
          collected.ownerPathByEdge.get(edgeKey(edge.source, edge.target, edge.relation)) ??
          targetKey,
        message: `Dependency ${sourceKey} -> ${targetKey} participates in a cycle.`,
      },
    ]
  })
}

function forwardReference(
  history: IndexedHistory,
  edges: readonly DocumentGraphEdge[],
): DocumentGraphEdge | undefined {
  return edges.find((edge) => {
    const sourceIndex = history.historyIndex.get(key(edge.source)) ?? -1
    const targetIndex = history.historyIndex.get(key(edge.target)) ?? -1
    return sourceIndex >= targetIndex
  })
}

function validateGraph(
  history: IndexedHistory,
  collected: CollectedEdges,
): GraphFailure | undefined {
  const indegree = residualIndegree(history, collected)
  if ([...indegree.values()].some((degree) => degree > 0))
    return diagnostic(
      "cycle",
      "Document dependencies must form an acyclic graph.",
      cycleIssues(history, collected, indegree),
    )
  const invalid = forwardReference(history, collected.edges)
  if (!invalid) return
  return diagnostic("forward-reference", "References must precede their consumers in history.", [
    {
      path:
        collected.ownerPathByEdge.get(edgeKey(invalid.source, invalid.target, invalid.relation)) ??
        key(invalid.target),
      message: `Source ${key(invalid.source)} must precede target.`,
    },
  ])
}

function assembleGraph(
  document: IndexedDocument,
  history: IndexedHistory,
  collected: CollectedEdges,
): DocumentDependencyGraph {
  const refForKey = (nodeKey: string) => document.byKey.get(nodeKey)?.ref
  const refsFor = (values: ReadonlySet<string>) =>
    [...values].map(refForKey).filter((ref): ref is DocumentNodeRef => Boolean(ref))
  const deletionBlockersFor = (ref: DocumentNodeRef) =>
    collected.edges.flatMap((edge): readonly DocumentGraphDependencyBlocker[] =>
      key(edge.source) === key(ref)
        ? [
            {
              dependent: edge.target,
              ownerPath:
                collected.ownerPathByEdge.get(edgeKey(edge.source, edge.target, edge.relation)) ??
                key(edge.target),
              relation: edge.relation,
            },
          ]
        : [],
    )
  return {
    nodes: document.nodes,
    edges: collected.edges,
    history: history.history,
    evaluationOrder: history.history
      .map((ref) => refForKey(key(ref)))
      .filter((ref): ref is DocumentNodeRef => Boolean(ref)),
    dependencyModelIssues: dependencyModelIssues(document.features),
    getNode: (ref) => document.byKey.get(key(ref)),
    dependenciesOf: (ref) => refsFor(collected.dependencies.get(key(ref)) ?? new Set()),
    dependentsOf: (ref) => refsFor(collected.dependents.get(key(ref)) ?? new Set()),
    deletionBlockersFor,
  }
}

type HeapItem = Readonly<{ nodeKey: string; ref: DocumentNodeRef }>
type HeapCompare = (left: HeapItem, right: HeapItem) => number

function legacyOrdinalMap(document: IndexedDocument) {
  const ordinal = new Map<string, number>()
  document.sketches.forEach((record, index) => {
    ordinal.set(`sketch:${record.id}`, index)
  })
  document.features.forEach((record, index) => {
    ordinal.set(`feature:${record.id}`, index)
  })
  return ordinal
}

function preferredOrdinalMap(history: readonly HistoryItemRef[]) {
  return new Map(history.map((ref, index) => [key(ref), index]))
}

function legacyHeapCompare(ordinal: ReadonlyMap<string, number>): HeapCompare {
  return (left, right) => {
    const ordinalDifference =
      (ordinal.get(left.nodeKey) ?? Number.MAX_SAFE_INTEGER) -
      (ordinal.get(right.nodeKey) ?? Number.MAX_SAFE_INTEGER)
    if (ordinalDifference !== 0) return ordinalDifference
    const kindDifference =
      left.ref.kind < right.ref.kind ? -1 : left.ref.kind > right.ref.kind ? 1 : 0
    if (kindDifference !== 0) return kindDifference
    return left.ref.id < right.ref.id ? -1 : left.ref.id > right.ref.id ? 1 : 0
  }
}

function heapPush(heap: HeapItem[], item: HeapItem, compare: HeapCompare) {
  heap.push(item)
  let index = heap.length - 1
  while (index > 0) {
    const parent = Math.floor((index - 1) / 2)
    if (compare(heap[parent] as HeapItem, item) <= 0) break
    heap[index] = heap[parent] as HeapItem
    index = parent
  }
  heap[index] = item
}

function heapPop(heap: HeapItem[], compare: HeapCompare): HeapItem | undefined {
  const first = heap[0]
  const last = heap.pop()
  if (!first || !last || heap.length === 0) return first
  let index = 0
  while (true) {
    const left = index * 2 + 1
    if (left >= heap.length) break
    const right = left + 1
    const child =
      right < heap.length && compare(heap[right] as HeapItem, heap[left] as HeapItem) < 0
        ? right
        : left
    if (compare(heap[child] as HeapItem, last) >= 0) break
    heap[index] = heap[child] as HeapItem
    index = child
  }
  heap[index] = last
  return first
}

function legacyIndegree(collected: CollectedEdges) {
  return new Map(
    [...collected.dependencies].map(([nodeKey, dependencies]) => [nodeKey, dependencies.size]),
  )
}

function enqueueLegacyRoots(
  document: IndexedDocument,
  indegree: ReadonlyMap<string, number>,
  heap: HeapItem[],
  compare: HeapCompare,
) {
  for (const node of document.nodes) {
    if (indegree.get(key(node.ref)) === 0)
      heapPush(heap, { nodeKey: key(node.ref), ref: node.ref }, compare)
  }
}

function releaseLegacyDependents(
  item: HeapItem,
  document: IndexedDocument,
  collected: CollectedEdges,
  indegree: Map<string, number>,
  heap: HeapItem[],
  compare: HeapCompare,
) {
  for (const dependent of collected.dependents.get(item.nodeKey) ?? []) {
    const degree = (indegree.get(dependent) ?? 1) - 1
    indegree.set(dependent, degree)
    if (degree !== 0) continue
    const ref = document.byKey.get(dependent)?.ref
    if (ref) heapPush(heap, { nodeKey: dependent, ref }, compare)
  }
}

function legacyCycleFailure(
  document: IndexedDocument,
  collected: CollectedEdges,
  indegree: ReadonlyMap<string, number>,
) {
  const temporaryHistory: IndexedHistory = {
    history: document.nodes.map((node) => node.ref),
    historyIndex: new Map(document.nodes.map((node, index) => [key(node.ref), index])),
  }
  return diagnostic(
    "cycle",
    "Document dependencies must form an acyclic graph.",
    cycleIssues(temporaryHistory, collected, indegree),
  )
}

function deriveHeapOrder(
  document: IndexedDocument,
  collected: CollectedEdges,
  ordinal: ReadonlyMap<string, number>,
): LegacyHistoryResult {
  const compare = legacyHeapCompare(ordinal)
  const heap: HeapItem[] = []
  const indegree = legacyIndegree(collected)
  enqueueLegacyRoots(document, indegree, heap, compare)
  const order: DocumentNodeRef[] = []
  while (heap.length > 0) {
    const item = heapPop(heap, compare)
    if (!item) break
    order.push(item.ref)
    releaseLegacyDependents(item, document, collected, indegree, heap, compare)
  }
  if (order.length === document.nodes.length) return { ok: true, history: order }
  return legacyCycleFailure(document, collected, indegree)
}

function prepareLegacyGraph(input: LegacyDocumentSnapshot) {
  const document = parseRecords({ ...input, history: [] })
  if (isFailure(document)) return document
  const collected = collectEdges(document)
  if (isFailure(collected)) return collected
  const order = deriveHeapOrder(document, collected, legacyOrdinalMap(document))
  return isFailure(order) ? order : { document, collected, history: order.history }
}

export function deriveLegacyHistory(input: LegacyDocumentSnapshot): LegacyHistoryResult {
  try {
    const prepared = prepareLegacyGraph(input)
    return isFailure(prepared) ? prepared : { ok: true, history: prepared.history }
  } catch {
    return diagnostic("invalid-history", "Document graph input could not be evaluated safely.")
  }
}

export function deriveLegacyHistoryWithPreferredOrder(
  input: LegacyDocumentSnapshot,
  preferredHistory: readonly unknown[],
): LegacyHistoryResult {
  try {
    const document = parseRecords({ ...input, history: [] })
    if (isFailure(document)) return document
    const preferred = indexHistory(preferredHistory, document)
    if (isFailure(preferred)) return preferred
    const collected = collectEdges(document)
    if (isFailure(collected)) return collected
    return deriveHeapOrder(document, collected, preferredOrdinalMap(preferred.history))
  } catch {
    return diagnostic("invalid-history", "Document graph input could not be evaluated safely.")
  }
}

export function createDocumentDependencyGraphFromSnapshot(
  input: Readonly<{
    sketches: readonly SketchRecord[]
    features: readonly FeatureRecord[]
  }>,
): LegacyDocumentDependencyGraphResult
export function createDocumentDependencyGraphFromSnapshot(
  input: LegacyDocumentSnapshot,
): DocumentDependencyGraphResult
export function createDocumentDependencyGraphFromSnapshot(
  input: LegacyDocumentSnapshot,
): DocumentDependencyGraphResult {
  try {
    const prepared = prepareLegacyGraph(input)
    if (isFailure(prepared)) return prepared
    const { document, collected } = prepared
    const history = indexHistory(prepared.history, document)
    if (isFailure(history)) return history
    const validation = validateGraph(history, collected)
    if (validation) return validation
    return { ok: true, graph: assembleGraph(document, history, collected) }
  } catch {
    return diagnostic("invalid-history", "Document graph input could not be evaluated safely.")
  }
}

export function createDocumentDependencyGraph(input: Input): DocumentDependencyGraphResult {
  try {
    if (!isArray(input?.history))
      return diagnostic(
        "invalid-history",
        "Document graph input must contain sketches, features, and history arrays.",
      )
    const document = parseRecords(input)
    if (isFailure(document)) return document
    const history = indexHistory(input.history, document)
    if (isFailure(history)) return history
    const collected = collectEdges(document)
    if (isFailure(collected)) return collected
    const validation = validateGraph(history, collected)
    if (validation) return validation
    return { ok: true, graph: assembleGraph(document, history, collected) }
  } catch {
    return diagnostic("invalid-history", "Document graph input could not be evaluated safely.")
  }
}
