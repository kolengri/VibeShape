import { z } from "zod"
import { exportAssemblyInputSchema } from "./assembly-export"
import {
  assemblyConstraintFailureSchema,
  assemblyInspectionSchema,
  inspectAssemblyInputSchema,
} from "./assembly-inspection"
import { drawingProjectionSchema, drawingProjectionViewsSchema } from "./drawing-projection"
import {
  exportAppearanceSchema,
  extrusionFrameSchema,
  featureEvaluationEngineResultSchema,
  featureMeshPolicySchema,
  geometryExportFormatSchema,
  geometryProgressStageSchema,
  sha256Schema,
} from "./geometry-worker"
import {
  importedSolidSignatureSchema,
  importedSourceContentSchema,
  sourceAssetMaterializationsSchema,
} from "./import-content"
import { type MeshExportQuality, meshExportQualitySchema } from "./mesh-export-quality"
import { inspectMeshImportInputSchema, meshImportInspectionSchema } from "./mesh-import"
import {
  printOptimizationReconstructionInputSchema,
  printOptimizationReconstructionSchema,
} from "./print-optimization"
import { printPreparationResultSchema, printPreparationSettingsSchema } from "./print-preparation"
import {
  sketchDragTargetWireSchema,
  sketchSolveContinuationWireSchema,
  sketchWireIdSchema,
  sketchWireRecordSchema,
  solvedSketchWireSchema,
} from "./sketch"
import {
  type SurfaceTextureExportLayers,
  type SurfaceTextureQuality,
  surfaceTextureExportLayersSchema,
  surfaceTextureQualitySchema,
} from "./surface-texture"

export const DOCUMENT_PROTOCOL_VERSION = 29 as const

const MAX_FEATURES = 100_000
const MAX_SKETCHES = 256
const MAX_SKETCH_DISPLAY_FLOATS = 2_000_000
const MAX_SKETCH_DISPLAY_PROFILES = 2_000
const MAX_SKETCH_DISPLAY_LOOP_SEGMENTS = 2_000
const MAX_SKETCH_DISPLAY_SAMPLE_POINTS = 100_000
const MAX_DOCUMENT_DISPLAY_PROFILES = 2_000
const MAX_DOCUMENT_DISPLAY_SAMPLE_POINTS = 100_000
const MAX_MODEL_REFERENCE_EVIDENCE = 1_000_000
const MAX_VARIABLES = 4_096
const uuidV7Pattern = /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/
const reverseDnsPattern = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*(?:\.[a-z][a-z0-9]*(?:-[a-z0-9]+)*)+$/
const semverPattern =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/
const featureIdSchema = z.string().regex(uuidV7Pattern)
const variableIdSchema = z.string().regex(uuidV7Pattern)
export const documentWorkerDocumentIdSchema = z.string().regex(uuidV7Pattern)
const revisionSchema = z.number().int().nonnegative().safe()
const identifierSchema = z.string().trim().min(1).max(128)
const technicalIdentifierSchema = z.string().min(3).max(128).regex(reverseDnsPattern)
const featureTypeSchema = z
  .object({
    moduleId: technicalIdentifierSchema,
    moduleVersion: z.string().regex(semverPattern),
    typeId: technicalIdentifierSchema,
    schemaVersion: z.number().int().positive().safe(),
  })
  .strict()

const documentVariableSchema = z
  .object({
    schemaVersion: z.literal(0),
    id: variableIdSchema,
    name: z
      .string()
      .min(1)
      .max(64)
      .regex(/^[A-Za-z_][A-Za-z0-9_]*$/),
    expression: z
      .string()
      .min(1)
      .max(256)
      .refine((expression) => expression.trim() === expression),
  })
  .strict()

const documentDisplayUnitsSchema = z
  .object({
    length: z.enum(["um", "mm", "cm", "m", "in", "ft"]),
    angle: z.enum(["rad", "deg"]),
  })
  .strict()

const featureParametersSchema = z
  .record(z.string().min(1).max(128), z.json())
  .refine((parameters) => Object.keys(parameters).length <= 512)
  .refine((parameters) => JSON.stringify(parameters).length <= 1024 * 1024)

const documentFeatureSchema = z
  .object({
    schemaVersion: z.literal(0),
    id: featureIdSchema,
    type: featureTypeSchema,
    parameters: featureParametersSchema,
    dependencies: z.array(featureIdSchema).max(1_024),
    references: z.array(z.json()).max(4_096),
    suppressed: z.boolean(),
    label: z.string().min(1).max(120).optional(),
  })
  .strict()

export const documentRebuildSnapshotSchema = z
  .object({
    schemaVersion: z.literal(0),
    id: documentWorkerDocumentIdSchema,
    revision: revisionSchema,
    name: z.string().min(1).max(120),
    displayUnits: documentDisplayUnitsSchema,
    variables: z.array(documentVariableSchema).max(MAX_VARIABLES).default([]),
    sketches: z.array(sketchWireRecordSchema).max(MAX_SKETCHES).default([]),
    features: z.array(documentFeatureSchema).max(MAX_FEATURES),
    createdAt: z.iso.datetime({ offset: true }),
    updatedAt: z.iso.datetime({ offset: true }),
  })
  .strict()
  .refine((document) => JSON.stringify(document).length <= 32 * 1024 * 1024)

const requestEnvelopeSchema = z
  .object({
    protocolVersion: z.literal(DOCUMENT_PROTOCOL_VERSION),
    requestId: identifierSchema,
    documentId: documentWorkerDocumentIdSchema,
    revision: revisionSchema,
    generation: revisionSchema,
  })
  .strict()

const rebuildDocumentRequestSchema = requestEnvelopeSchema
  .extend({
    type: z.literal("rebuildDocument"),
    sourceAssets: sourceAssetMaterializationsSchema.optional(),
    document: documentRebuildSnapshotSchema,
    mesh: featureMeshPolicySchema,
  })
  .superRefine((request, context) => {
    if (request.document.id !== request.documentId) {
      context.addIssue({
        code: "custom",
        path: ["document", "id"],
        message: "The document snapshot must match the request document.",
      })
    }
    if (request.document.revision !== request.revision) {
      context.addIssue({
        code: "custom",
        path: ["document", "revision"],
        message: "The document snapshot must match the request revision.",
      })
    }
  })

const disposeDocumentRequestSchema = requestEnvelopeSchema.extend({
  type: z.literal("disposeDocument"),
})

const healthCheckRequestSchema = requestEnvelopeSchema.extend({ type: z.literal("healthCheck") })

export const documentExportBodiesSchema = z
  .array(
    z
      .object({
        featureId: featureIdSchema,
        outputRole: z
          .string()
          .min(1)
          .max(128)
          .regex(/^[a-z][a-z0-9]*(?:[.-][a-z0-9]+)*$/)
          .optional(),
        name: z.string().trim().min(1).max(120).optional(),
        appearance: exportAppearanceSchema.optional(),
      })
      .strict(),
  )
  .min(1)
  .max(4_096)
  .superRefine((bodies, context) => {
    const keys = bodies.map((body) => `${body.featureId}:${body.outputRole ?? "result"}`)
    if (new Set(keys).size !== keys.length)
      context.addIssue({ code: "custom", message: "Export bodies must be unique." })
  })
export type DocumentExportBodies = z.infer<typeof documentExportBodiesSchema>
const printPlateOffsetSchema = z.number().min(-10_000).max(10_000)
const printPlateAngleSchema = z.number().min(-180).max(180)
const printPlateExportSchema = z.strictObject({
  title: z.string().trim().min(1).max(128),
  bed: z
    .strictObject({
      width: z.number().positive().max(100_000),
      depth: z.number().positive().max(100_000),
      height: z.number().positive().max(100_000),
      margin: z.number().nonnegative(),
    })
    .refine(({ width, depth, margin }) => margin * 2 < Math.min(width, depth)),
  poses: z
    .array(
      z.strictObject({
        x: printPlateOffsetSchema,
        y: printPlateOffsetSchema,
        rotationX: printPlateAngleSchema,
        rotationY: printPlateAngleSchema,
        rotationZ: printPlateAngleSchema,
      }),
    )
    .min(1)
    .max(64),
})
export type PrintPlateExport = z.infer<typeof printPlateExportSchema>

export type DocumentExportOptions = Readonly<{
  bodies?: DocumentExportBodies
  surfaceTextures?: SurfaceTextureExportLayers
  textureQuality?: SurfaceTextureQuality
  meshQuality?: MeshExportQuality
  printPlate?: PrintPlateExport
}>

const exportDocumentRequestSchema = requestEnvelopeSchema
  .extend({
    type: z.literal("exportDocument"),
    format: geometryExportFormatSchema,
    bodies: documentExportBodiesSchema.optional(),
    printPreparation: printPreparationSettingsSchema.optional(),
    printPlate: printPlateExportSchema.optional(),
    surfaceTextures: surfaceTextureExportLayersSchema.optional(),
    textureQuality: surfaceTextureQualitySchema.optional(),
    meshQuality: meshExportQualitySchema.optional(),
  })
  .refine((request) => !request.printPreparation || request.format === "3mf", {
    message: "Print preparation is available only for 3MF export.",
  })
  .refine(
    (request) =>
      !request.printPlate ||
      (request.format === "3mf" &&
        !request.printPreparation &&
        request.bodies?.length === request.printPlate.poses.length),
    { message: "A 3MF print plate needs one placement for every explicitly selected body." },
  )
  .refine((request) => !request.meshQuality || request.format !== "step", {
    message: "Mesh quality is available only for mesh export formats.",
  })

/** Exact hidden-line projection of the selected terminal bodies at the rebuilt revision. */
const projectDrawingRequestSchema = requestEnvelopeSchema.extend({
  type: z.literal("projectDrawing"),
  views: drawingProjectionViewsSchema,
  bodies: documentExportBodiesSchema.optional(),
})

const solveSketchRequestSchema = requestEnvelopeSchema
  .extend({
    type: z.literal("solveSketch"),
    sketchId: sketchWireIdSchema,
    draftSketch: sketchWireRecordSchema.nullable().default(null),
    continuation: sketchSolveContinuationWireSchema.nullable().default(null),
    draggedPoints: z.array(sketchDragTargetWireSchema).max(128).default([]),
  })
  .superRefine((request, context) => {
    if (request.draftSketch && request.draftSketch.id !== request.sketchId) {
      context.addIssue({
        code: "custom",
        path: ["draftSketch", "id"],
        message: "A transient sketch draft must match the requested sketch identity.",
      })
    }
  })

export const inspectSourceImportInputSchema = z
  .object({
    source: importedSourceContentSchema,
    bytes: z.instanceof(Uint8Array).transform((bytes) => Uint8Array.from(bytes)),
    mesh: featureMeshPolicySchema,
  })
  .strict()
  .refine(({ source, bytes }) => source.byteLength === bytes.byteLength, {
    message: "Source inspection bytes must match their declared size.",
  })
const inspectSourceImportRequestSchema = requestEnvelopeSchema.extend({
  type: z.literal("inspectSourceImport"),
  input: inspectSourceImportInputSchema,
})
export type InspectSourceImportInput = z.infer<typeof inspectSourceImportInputSchema>

export const documentWorkerRequestSchema = z.discriminatedUnion("type", [
  rebuildDocumentRequestSchema,
  inspectSourceImportRequestSchema,
  requestEnvelopeSchema
    .extend({
      type: z.literal("reconstructPrintOptimization"),
      input: printOptimizationReconstructionInputSchema,
    })
    .refine(({ documentId, input }) => documentId === input.source.documentId, {
      message: "Exact reconstruction must use the active document source.",
    }),
  requestEnvelopeSchema.extend({
    type: z.literal("inspectMeshImport"),
    input: inspectMeshImportInputSchema,
  }),
  requestEnvelopeSchema.extend({
    type: z.literal("inspectAssembly"),
    input: inspectAssemblyInputSchema,
  }),
  requestEnvelopeSchema.extend({
    type: z.literal("exportAssembly"),
    input: exportAssemblyInputSchema,
  }),
  solveSketchRequestSchema,
  exportDocumentRequestSchema,
  projectDrawingRequestSchema,
  disposeDocumentRequestSchema,
  healthCheckRequestSchema,
])

const featureDiagnosticSchema = z
  .object({
    code: technicalIdentifierSchema,
    values: z.record(z.string().min(1).max(128), z.json()),
  })
  .strict()

const featureEvaluationRecordSchema = z.discriminatedUnion("status", [
  z
    .object({
      featureId: featureIdSchema,
      status: z.literal("succeeded"),
      contentHash: sha256Schema,
    })
    .strict(),
  z
    .object({
      featureId: featureIdSchema,
      status: z.literal("failed"),
      diagnostics: z.array(featureDiagnosticSchema).min(1).max(32),
    })
    .strict(),
  z
    .object({
      featureId: featureIdSchema,
      status: z.literal("blocked"),
      blockedBy: z.array(featureIdSchema).min(1).max(32),
    })
    .strict(),
  z.object({ featureId: featureIdSchema, status: z.literal("suppressed") }).strict(),
])

export const documentFeatureEvaluationSchema = z
  .object({
    records: z.array(featureEvaluationRecordSchema).max(MAX_FEATURES),
    dirtyFeatureIds: z.array(featureIdSchema).max(MAX_FEATURES),
    evaluatedFeatureIds: z.array(featureIdSchema).max(MAX_FEATURES),
    reusedFeatureIds: z.array(featureIdSchema).max(MAX_FEATURES),
  })
  .strict()

export const documentFeatureGeometrySchema = z
  .object({
    featureId: featureIdSchema,
    contentHash: sha256Schema,
    meshPolicy: featureMeshPolicySchema,
    geometry: featureEvaluationEngineResultSchema,
  })
  .strict()

const sketchDisplayLinePositionsSchema = z
  .instanceof(Float32Array)
  .refine((positions) => positions.length % 6 === 0, {
    message: "Sketch display line positions must contain complete 3D segment pairs.",
  })
  .refine((positions) => positions.length <= MAX_SKETCH_DISPLAY_FLOATS, {
    message: "Sketch display line positions exceed the transfer budget.",
  })

const sketchDisplayPointPositionsSchema = z
  .instanceof(Float32Array)
  .refine((positions) => positions.length % 3 === 0, {
    message: "Sketch display point positions must contain complete 3D points.",
  })
  .refine((positions) => positions.length <= MAX_SKETCH_DISPLAY_FLOATS, {
    message: "Sketch display point positions exceed the transfer budget.",
  })

const sketchDisplaySampleSchema = z.tuple([
  z.number().finite().min(-1_000_000).max(1_000_000),
  z.number().finite().min(-1_000_000).max(1_000_000),
])
const sketchProfileBoundaryWireSchema = z
  .array(sketchWireIdSchema)
  .min(1)
  .max(MAX_SKETCH_DISPLAY_LOOP_SEGMENTS)
  .refine((ids) => ids.every((id, index) => index === 0 || (ids[index - 1] ?? "") < id))
const sketchProfileSelectorWireSchema = z
  .object({
    schemaVersion: z.literal(0),
    sketchId: sketchWireIdSchema,
    outerBoundaryEntityIds: sketchProfileBoundaryWireSchema,
    holeBoundaryEntityIds: z
      .array(sketchProfileBoundaryWireSchema)
      .max(MAX_SKETCH_DISPLAY_LOOP_SEGMENTS),
  })
  .strict()
  .refine(
    (selector) => {
      const ids = [selector.outerBoundaryEntityIds, ...selector.holeBoundaryEntityIds].flat()
      return new Set(ids).size === ids.length
    },
    { message: "Profile selector boundaries must be disjoint." },
  )
  .refine(
    (selector) => {
      const keys = selector.holeBoundaryEntityIds.map((ids) => ids.join(":"))
      return keys.every((key, index) => index === 0 || (keys[index - 1] ?? "") < key)
    },
    { message: "Profile selector holes must be canonically ordered." },
  )
  .refine(
    (selector) =>
      selector.outerBoundaryEntityIds.length +
        selector.holeBoundaryEntityIds.reduce((total, ids) => total + ids.length, 0) <=
      MAX_SKETCH_DISPLAY_LOOP_SEGMENTS,
    { message: "Profile selector boundaries exceed the entity budget." },
  )
const sketchDisplayProfileSegmentSchema = z
  .object({
    entityId: sketchWireIdSchema,
    type: z.enum(["line", "arc", "circle", "ellipse", "elliptical-arc", "cubic-bezier"]),
    reversed: z.boolean(),
    samples: z.array(sketchDisplaySampleSchema).min(2).max(MAX_SKETCH_DISPLAY_SAMPLE_POINTS),
  })
  .strict()
const sketchDisplayProfileLoopSchema = z
  .object({
    segments: z
      .array(sketchDisplayProfileSegmentSchema)
      .min(1)
      .max(MAX_SKETCH_DISPLAY_LOOP_SEGMENTS),
  })
  .strict()
function sketchDisplayProfileBoundariesMatch(
  profile: Readonly<{
    selector: z.infer<typeof sketchProfileSelectorWireSchema>
    outerLoop: z.infer<typeof sketchDisplayProfileLoopSchema>
    holeLoops: readonly z.infer<typeof sketchDisplayProfileLoopSchema>[]
  }>,
) {
  const boundaryIds = (loop: z.infer<typeof sketchDisplayProfileLoopSchema>) =>
    [...new Set(loop.segments.map(({ entityId }) => entityId))].sort()
  const outer = boundaryIds(profile.outerLoop)
  if (
    outer.length !== profile.outerLoop.segments.length ||
    outer.join(":") !== profile.selector.outerBoundaryEntityIds.join(":") ||
    profile.holeLoops.length !== profile.selector.holeBoundaryEntityIds.length
  ) {
    return false
  }
  return profile.holeLoops.every((loop, index) => {
    const ids = boundaryIds(loop)
    return (
      ids.length === loop.segments.length &&
      ids.join(":") === profile.selector.holeBoundaryEntityIds[index]?.join(":")
    )
  })
}
const sketchDisplayProfileSchema = z
  .object({
    selector: sketchProfileSelectorWireSchema,
    outerLoop: sketchDisplayProfileLoopSchema,
    holeLoops: z.array(sketchDisplayProfileLoopSchema).max(2_000),
  })
  .strict()
  .refine(sketchDisplayProfileBoundariesMatch, {
    message: "Sketch display loop entities must match the stable profile selector boundaries.",
  })
  .refine(
    (profile) =>
      [profile.outerLoop, ...profile.holeLoops].reduce(
        (total, loop) =>
          total + loop.segments.reduce((count, segment) => count + segment.samples.length, 0),
        0,
      ) <= MAX_SKETCH_DISPLAY_SAMPLE_POINTS,
    { message: "Sketch display profile samples exceed the transfer budget." },
  )

function sketchDisplayProfileSampleCount(
  profiles: readonly z.infer<typeof sketchDisplayProfileSchema>[],
) {
  return profiles.reduce(
    (profileTotal, profile) =>
      profileTotal +
      [profile.outerLoop, ...profile.holeLoops].reduce(
        (loopTotal, loop) =>
          loopTotal +
          loop.segments.reduce((segmentTotal, segment) => segmentTotal + segment.samples.length, 0),
        0,
      ),
    0,
  )
}

function documentSketchDisplayProfileCount(sketches: readonly SketchDisplay[]) {
  return sketches.reduce((total, sketch) => total + sketch.profiles.length, 0)
}

function documentSketchDisplaySampleCount(sketches: readonly SketchDisplay[]) {
  return sketches.reduce(
    (total, sketch) => total + sketchDisplayProfileSampleCount(sketch.profiles),
    0,
  )
}

function sketchDisplayProfilesMatchSketch(
  sketchId: string,
  profiles: readonly z.infer<typeof sketchDisplayProfileSchema>[],
) {
  const keys = profiles.map(({ selector }) =>
    [
      selector.sketchId,
      selector.outerBoundaryEntityIds.join(":"),
      ...selector.holeBoundaryEntityIds.map((ids) => ids.join(":")),
    ].join("|"),
  )
  return (
    profiles.every(({ selector }) => selector.sketchId === sketchId) &&
    new Set(keys).size === keys.length
  )
}

const documentSketchSolvedPointSchema = z
  .object({
    entityId: sketchWireIdSchema,
    position: z.tuple([
      z.number().finite().min(-1_000_000).max(1_000_000),
      z.number().finite().min(-1_000_000).max(1_000_000),
      z.number().finite().min(-1_000_000).max(1_000_000),
    ]),
  })
  .strict()

export const documentSketchDisplaySchema = z
  .object({
    sketchId: sketchWireIdSchema,
    curvePositions: sketchDisplayLinePositionsSchema,
    constructionCurvePositions: sketchDisplayLinePositionsSchema,
    pointPositions: sketchDisplayPointPositionsSchema,
    constructionPointPositions: sketchDisplayPointPositionsSchema,
    solvedPoints: z
      .array(documentSketchSolvedPointSchema)
      .max(MAX_SKETCH_DISPLAY_SAMPLE_POINTS)
      .optional(),
    /** Solved circle radii; a radius constraint or variable can differ from the authored value. */
    solvedCircles: z
      .array(
        z.object({ entityId: sketchWireIdSchema, radius: z.number().finite().positive() }).strict(),
      )
      .max(MAX_SKETCH_DISPLAY_SAMPLE_POINTS)
      .optional(),
    frame: extrusionFrameSchema,
    profiles: z.array(sketchDisplayProfileSchema).max(MAX_SKETCH_DISPLAY_PROFILES),
  })
  .strict()
  .refine(
    (sketch) =>
      sketchDisplayProfileSampleCount(sketch.profiles) <= MAX_SKETCH_DISPLAY_SAMPLE_POINTS,
    { message: "Aggregate sketch display profile samples exceed the transfer budget." },
  )
  .refine((sketch) => sketchDisplayProfilesMatchSketch(sketch.sketchId, sketch.profiles), {
    message: "Sketch display profiles must have unique selectors owned by the display sketch.",
  })
  .refine(
    (sketch) =>
      !sketch.solvedPoints ||
      new Set(sketch.solvedPoints.map(({ entityId }) => entityId)).size ===
        sketch.solvedPoints.length,
    { message: "Sketch display solved points must have unique entity IDs." },
  )
  .refine(
    (sketch) =>
      !sketch.solvedCircles ||
      new Set(sketch.solvedCircles.map(({ entityId }) => entityId)).size ===
        sketch.solvedCircles.length,
    { message: "Sketch display solved circles must have unique entity IDs." },
  )

const responseEnvelopeSchema = requestEnvelopeSchema

const progressResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("progress"),
  featureId: featureIdSchema,
  stage: geometryProgressStageSchema,
  fraction: z.number().finite().min(0).max(1),
})

type ValidationContext = {
  addIssue(issue: { code: "custom"; path: PropertyKey[]; message: string }): void
}
type EvaluationRecord = z.infer<typeof featureEvaluationRecordSchema>
type FeatureGeometry = z.infer<typeof documentFeatureGeometrySchema>
type SketchDisplay = z.infer<typeof documentSketchDisplaySchema>

function successfulEvaluationHashes(
  records: readonly EvaluationRecord[],
  context: ValidationContext,
) {
  const recordIds = new Set<string>()
  const successfulHashes = new Map<string, string>()
  for (const [index, record] of records.entries()) {
    if (recordIds.has(record.featureId)) {
      context.addIssue({
        code: "custom",
        path: ["evaluation", "records", index, "featureId"],
        message: "Evaluation feature IDs must be unique.",
      })
    }
    recordIds.add(record.featureId)
    if (record.status === "succeeded") successfulHashes.set(record.featureId, record.contentHash)
  }
  return successfulHashes
}

function geometryFeatureIds(
  geometryRecords: readonly FeatureGeometry[],
  successfulHashes: ReadonlyMap<string, string>,
  context: ValidationContext,
) {
  const geometryIds = new Set<string>()
  for (const [index, geometry] of geometryRecords.entries()) {
    if (geometryIds.has(geometry.featureId)) {
      context.addIssue({
        code: "custom",
        path: ["geometry", index, "featureId"],
        message: "Geometry feature IDs must be unique.",
      })
    }
    geometryIds.add(geometry.featureId)
    if (successfulHashes.get(geometry.featureId) !== geometry.contentHash) {
      context.addIssue({
        code: "custom",
        path: ["geometry", index, "contentHash"],
        message: "Geometry must match a successful evaluation record and content hash.",
      })
    }
  }
  return geometryIds
}

function validateSuccessfulGeometry(
  successfulHashes: ReadonlyMap<string, string>,
  geometryIds: ReadonlySet<string>,
  context: ValidationContext,
) {
  for (const featureId of successfulHashes.keys()) {
    if (geometryIds.has(featureId)) continue
    context.addIssue({
      code: "custom",
      path: ["geometry"],
      message: `Successful feature ${featureId} must include geometry.`,
    })
  }
}

function validateSketchDisplayIds(sketches: readonly SketchDisplay[], context: ValidationContext) {
  const sketchIds = new Set<string>()
  for (const [index, sketch] of sketches.entries()) {
    if (sketchIds.has(sketch.sketchId)) {
      context.addIssue({
        code: "custom",
        path: ["sketches", index, "sketchId"],
        message: "Sketch display IDs must be unique.",
      })
    }
    sketchIds.add(sketch.sketchId)
  }
}

function validateModelReferenceEvidenceKeys(
  evidence: readonly DocumentModelReferenceEvidence[],
  context: ValidationContext,
) {
  const keys = new Set<string>()
  for (const [index, record] of evidence.entries()) {
    const key = `${record.sketchId}:${record.referenceId}`
    if (keys.has(key)) {
      context.addIssue({
        code: "custom",
        path: ["modelReferenceEvidence", index],
        message: "Model reference evidence keys must be unique.",
      })
    }
    keys.add(key)
  }
}

export const documentModelReferenceEvidenceSchema = z
  .object({
    sketchId: sketchWireIdSchema,
    referenceId: sketchWireIdSchema,
    status: z.enum(["resolved", "broken"]),
  })
  .strict()

export type DocumentModelReferenceEvidence = z.infer<typeof documentModelReferenceEvidenceSchema>

const documentRebuiltResponseSchema = responseEnvelopeSchema
  .extend({
    type: z.literal("documentRebuilt"),
    evaluation: documentFeatureEvaluationSchema,
    geometry: z.array(documentFeatureGeometrySchema).max(MAX_FEATURES),
    sketches: z.array(documentSketchDisplaySchema).max(MAX_SKETCHES),
    modelReferenceEvidence: z
      .array(documentModelReferenceEvidenceSchema)
      .max(MAX_MODEL_REFERENCE_EVIDENCE),
  })
  .superRefine((response, context) => {
    const successfulHashes = successfulEvaluationHashes(response.evaluation.records, context)
    const geometryIds = geometryFeatureIds(response.geometry, successfulHashes, context)
    validateSuccessfulGeometry(successfulHashes, geometryIds, context)
    validateSketchDisplayIds(response.sketches, context)
    validateModelReferenceEvidenceKeys(response.modelReferenceEvidence, context)
    if (documentSketchDisplayProfileCount(response.sketches) > MAX_DOCUMENT_DISPLAY_PROFILES) {
      context.addIssue({
        code: "custom",
        path: ["sketches"],
        message: "Aggregate sketch display profiles exceed the transfer budget.",
      })
    }
    if (documentSketchDisplaySampleCount(response.sketches) > MAX_DOCUMENT_DISPLAY_SAMPLE_POINTS) {
      context.addIssue({
        code: "custom",
        path: ["sketches"],
        message: "Aggregate sketch display profile samples exceed the transfer budget.",
      })
    }
  })

const documentDisposedResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("documentDisposed"),
  ownedShapeCount: revisionSchema,
})

const healthResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("health"),
  initialized: z.boolean(),
  activeDocuments: revisionSchema,
  ownedShapeCount: revisionSchema,
  wasmHeapBytes: revisionSchema,
})

function exportedResponseSchema<T extends "documentExported" | "assemblyExported">(type: T) {
  return responseEnvelopeSchema
    .extend({
      type: z.literal(type),
      format: geometryExportFormatSchema,
      file: z.instanceof(Uint8Array),
      bodyCount: z.number().int().positive().safe(),
      printPreparation: printPreparationResultSchema.optional(),
    })
    .superRefine((response, context) => {
      if (
        response.printPreparation &&
        (response.format !== "3mf" ||
          response.bodyCount !== response.printPreparation.report.bodyCount)
      ) {
        context.addIssue({
          code: "custom",
          message: "A prepared print must be a 3MF with matching source body counts.",
        })
      }
      if (response.file.byteLength === 0) {
        context.addIssue({
          code: "custom",
          path: ["file"],
          message: "An exported document file must not be empty.",
        })
      }
    })
}
const documentExportedResponseSchema = exportedResponseSchema("documentExported")
const assemblyExportedResponseSchema = exportedResponseSchema("assemblyExported")

const sketchSolvedResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("sketchSolved"),
  solution: solvedSketchWireSchema,
})

export const documentWorkerDiagnosticCodeSchema = z.enum([
  "invalid-request",
  "unsupported-protocol-version",
  "stale-generation",
  "engine-initialization-failed",
  "invalid-document-snapshot",
  "invalid-previous-feature-state",
  "invalid-rebuild-identity",
  "previous-document-mismatch",
  "future-previous-revision",
  "invalid-feature-content-environment",
  "invalid-feature-mesh-policy",
  "invalid-dirty-feature",
  "invalid-previous-feature-result",
  "export-state-unavailable",
  "no-exportable-bodies",
  "export-failed",
  "drawing-too-complex",
  "sketch-state-unavailable",
  "sketch-not-found",
  "sketch-solver-unavailable",
  "sketch-solve-invalid",
  "sketch-solve-failed",
  "assembly-solve-failed",
  "internal-error",
])

const failureResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("failure"),
  diagnostic: z
    .object({
      code: documentWorkerDiagnosticCodeSchema,
      message: z.string().min(1).max(1_024),
      retryable: z.boolean(),
      assembly: assemblyConstraintFailureSchema.optional(),
    })
    .strict(),
})

export const sourceImportInspectionSchema = z
  .object({
    unitEvidence: z.literal("explicit-source-metadata"),
    outputs: z
      .array(
        z
          .object({
            signature: importedSolidSignatureSchema,
            mesh: featureEvaluationEngineResultSchema.shape.mesh,
          })
          .strict(),
      )
      .min(1)
      .max(128),
  })
  .strict()
  .superRefine(({ outputs }, context) => {
    if (outputs.reduce((total, output) => total + output.mesh.positions.length, 0) > 2_000_000)
      context.addIssue({
        code: "custom",
        message: "Source inspection exceeds its aggregate mesh transfer budget.",
      })
  })
export type SourceImportInspection = z.infer<typeof sourceImportInspectionSchema>
const sourceImportInspectedResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("sourceImportInspected"),
  inspection: sourceImportInspectionSchema,
})

export const documentWorkerResponseSchema = z.discriminatedUnion("type", [
  progressResponseSchema,
  documentRebuiltResponseSchema,
  sourceImportInspectedResponseSchema,
  responseEnvelopeSchema.extend({
    type: z.literal("printOptimizationReconstructed"),
    reconstruction: printOptimizationReconstructionSchema,
  }),
  responseEnvelopeSchema.extend({
    type: z.literal("meshImportInspected"),
    inspection: meshImportInspectionSchema,
  }),
  responseEnvelopeSchema.extend({
    type: z.literal("assemblyInspected"),
    inspection: assemblyInspectionSchema,
  }),
  assemblyExportedResponseSchema,
  sketchSolvedResponseSchema,
  documentExportedResponseSchema,
  responseEnvelopeSchema.extend({
    type: z.literal("drawingProjected"),
    projection: drawingProjectionSchema,
  }),
  documentDisposedResponseSchema,
  healthResponseSchema,
  failureResponseSchema,
])

export type DocumentWorkerRequest = z.infer<typeof documentWorkerRequestSchema>
export type DocumentWorkerResponse = z.infer<typeof documentWorkerResponseSchema>
export type DocumentWorkerTerminalResponse = Exclude<DocumentWorkerResponse, { type: "progress" }>
export type DocumentWorkerDiagnosticCode = z.infer<typeof documentWorkerDiagnosticCodeSchema>
