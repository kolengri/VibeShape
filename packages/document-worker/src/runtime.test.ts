import { describe, expect, it } from "bun:test"
import { featureGeometryRecordSchema } from "@vibeshape/application/feature-rebuild"
import { terminalBodyGeometry } from "@vibeshape/application/model-bodies"
import { createModelBodyMeasurementEvidence } from "@vibeshape/application/model-measurements"
import {
  booleanFeatureType,
  boxFeatureType,
  createAngleQuantity,
  createLengthQuantity,
  createScalarQuantity,
  cylinderFeatureType,
  datumPlaneFeatureType,
  extrusionFeatureType,
  type FeatureId,
  type FeatureRecord,
  featureEvaluationRecordSchema,
  featureIdSchema,
  featureRecordSchema,
  filletFeatureType,
} from "@vibeshape/domain"
import { documentSnapshotSchema } from "@vibeshape/domain/document"
import { terminalBodyOutputs } from "@vibeshape/domain/model-bodies"
import { bodyMeasurementOutputs } from "@vibeshape/domain/model-body-measurements"
import { draftFeatureType } from "@vibeshape/domain/part-design-draft"
import {
  loftFeatureParametersV3Schema,
  loftFeatureTypeV3,
} from "@vibeshape/domain/part-design-loft-v3"
import { scaleFeatureType } from "@vibeshape/domain/part-design-scale"
import { DrawingBudgetError } from "@vibeshape/geometry-worker/drawing-budget"
import type {
  FeatureEvaluationInput,
  FeatureEvaluationResult,
  GeometryKernelEngine,
} from "@vibeshape/geometry-worker/engine"
import {
  DOCUMENT_PROTOCOL_VERSION,
  type DocumentWorkerRequest,
  type DocumentWorkerResponse,
  DRAWING_CHORD_TOLERANCE_MM,
  type DrawingProjection,
  documentRebuildSnapshotSchema,
  documentWorkerResponseSchema,
  type FeatureContentEnvironment,
  featureEvaluationEngineResultSchema,
  type GeometryEngineMetadata,
  type GeometryProgressStage,
} from "@vibeshape/protocol"
import {
  type NativeSketchSolverModule,
  SKETCH_SOLVER_ABI,
  solveSketchRecord,
} from "@vibeshape/sketch-solver"
import { strFromU8, unzipSync } from "fflate"
import { createLoftV3Project, loftFixtureId as id } from "../../../tests/support/loft-v3-fixture"
import { vi } from "../../../tests/unit/support/bun-test"
import { matchValue } from "../../../tests/unit/support/match-value"
import { type DocumentWorkerEndpoint, DocumentWorkerRuntime, type SketchSolvePort } from "./runtime"

const documentIds = {
  primary: "0195b5ac-b213-7f2c-9c33-67a36a7f21ac",
  other: "0195b5ac-b213-7f2c-9c33-67a36a7f21ad",
} as const
const featureIds = {
  box: featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3101"),
  cylinder: featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3102"),
  boolean: featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3103"),
  datum: featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3104"),
  extrusion: featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3105"),
} as const
const sketchIds = {
  sketch: "0195b5ac-b220-7a2c-8c33-67a36a7f3201",
  point: "0195b5ac-b220-7a2c-8c33-67a36a7f3202",
} as const
const environment: FeatureContentEnvironment = {
  schemaVersion: 0,
  hostApiVersion: "0.1.0",
  geometry: {
    adapterId: "org.vibeshape.geometry.fake",
    adapterVersion: "test-build",
    kernelId: "org.opencascade.occt",
    kernelVersion: "7.9.2",
    kernelSourceRevision: null,
  },
  modelingTolerancePolicyVersion: 1,
  provider: { kind: "built-in" },
}
const engineMetadata: GeometryEngineMetadata = {
  adapter: "replicad",
  adapterVersion: "test-build",
  replicadVersion: "0.23.1",
  opencascadePackageVersion: "0.23.0",
  opencascadeSourceRevision: null,
  wasmBytes: 1,
  initializedInMs: 1,
  featureContentEnvironment: environment,
}

function box(): FeatureRecord {
  return {
    schemaVersion: 0,
    id: featureIds.box,
    type: boxFeatureType.type,
    parameters: {
      width: createLengthQuantity(20),
      depth: createLengthQuantity(30),
      height: createLengthQuantity(40),
      centered: false,
    },
    dependencies: [],
    references: [],
    suppressed: false,
  }
}

function cylinder(height = 60): FeatureRecord {
  return {
    schemaVersion: 0,
    id: featureIds.cylinder,
    type: cylinderFeatureType.type,
    parameters: {
      radius: createLengthQuantity(5),
      height: createLengthQuantity(height),
      centered: true,
    },
    dependencies: [],
    references: [],
    suppressed: false,
  }
}

function boolean(): FeatureRecord {
  return {
    schemaVersion: 0,
    id: featureIds.boolean,
    type: booleanFeatureType.type,
    parameters: { operation: "subtract" },
    dependencies: [featureIds.box, featureIds.cylinder],
    references: [],
    suppressed: false,
  }
}

function datum(): FeatureRecord {
  return {
    schemaVersion: 0,
    id: featureIds.datum,
    type: datumPlaneFeatureType.type,
    parameters: {
      mode: "offset",
      support: { kind: "origin-plane", plane: "xy" },
      offset: createLengthQuantity(10),
    },
    dependencies: [],
    references: [],
    suppressed: false,
  }
}

function document(documentId: string, revision = 1, cylinderHeight = 60) {
  return documentRebuildSnapshotSchema.parse({
    schemaVersion: 0,
    id: documentId,
    revision,
    name: "Runtime test",
    displayUnits: { length: "mm", angle: "deg" },
    features: [boolean(), cylinder(cylinderHeight), box()],
    createdAt: "2026-08-09T00:00:00.000Z",
    updatedAt: "2026-08-09T00:00:00.000Z",
  })
}

function sketch() {
  return {
    schemaVersion: 0,
    id: sketchIds.sketch,
    label: "Worker profile",
    plane: "xy",
    entities: [
      {
        schemaVersion: 0,
        id: sketchIds.point,
        type: "point",
        x: 1,
        y: 2,
        construction: false,
      },
    ],
    constraints: [],
  } as const
}

function geometry() {
  return featureEvaluationEngineResultSchema.parse({
    engine: engineMetadata,
    shape: {
      valid: true,
      volume: 1,
      surfaceArea: 6,
      bounds: { min: [0, 0, 0], max: [1, 1, 1] },
      faceCount: 6,
      edgeCount: 12,
      solidCount: 1,
    },
    topologyCandidates: [],
    mesh: {
      positions: new Float32Array([0, 0, 0]),
      normals: new Float32Array([0, 0, 1]),
      indices: new Uint32Array([0, 0, 0]),
      triangleFaceIds: new Uint32Array([1]),
    },
    cache: { brepHit: false },
    timings: { evaluationMs: 1, tessellationMs: 1, totalMs: 2 },
  })
}

class FakeEngine implements GeometryKernelEngine {
  reconstructPrintOptimization: NonNullable<GeometryKernelEngine["reconstructPrintOptimization"]> =
    vi.fn(async (input) => ({
      source: input.source,
      stepBytes: new Uint8Array([1, 2, 3]),
      verificationMesh: {
        positions: new Float64Array([0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1]),
        indices: new Uint32Array([0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3]),
      },
      sourceVolumeMm3: 1,
      volumeMm3: 0.5,
      preservedFaceCount: input.preserveFaceIds.length,
    }))
  sectionPlanarFace: NonNullable<GeometryKernelEngine["sectionPlanarFace"]> = async () => {
    throw new Error("Section is not configured for this fixture.")
  }
  readonly evaluatedFeatureIds: FeatureId[] = []
  readonly evaluatedInputs: FeatureEvaluationInput[] = []
  initialized = false
  disposedDocuments: string[] = []
  synchronizedFeatures: Array<{
    documentId: string
    retainedFeatures: readonly { featureId: string; contentHash: string }[]
  }> = []
  exportedFeatures: Array<{ featureId: string; contentHash: string }[]> = []
  printMeshExportedFeatures: Array<{ featureId: string; contentHash: string }[]> = []
  printMeshFeatureIdOverride: string | null = null
  printMeshOutputRoleOverride: string | null = null
  bodyRoles: string[] | null = null
  precisePositions: Float64Array | undefined

  async initialize() {
    this.initialized = true
    return engineMetadata
  }

  isInitialized() {
    return this.initialized
  }

  getFeatureContentEnvironment() {
    return this.initialized ? environment : null
  }

  async evaluateFeature(
    input: FeatureEvaluationInput,
    reportProgress: (stage: GeometryProgressStage, fraction: number) => void,
  ): Promise<FeatureEvaluationResult> {
    this.evaluatedFeatureIds.push(featureIdSchema.parse(input.featureId))
    this.evaluatedInputs.push(input)
    reportProgress("feature-validation", 0.1)
    reportProgress("feature-evaluation", 0.35)
    reportProgress("feature-tessellation", 0.7)
    reportProgress("complete", 1)
    const result = geometry()
    if (this.precisePositions) {
      result.mesh.precisePositions = this.precisePositions.slice()
      result.mesh.positions = new Float32Array(this.precisePositions)
    }
    if (this.bodyRoles) {
      result.bodies = this.bodyRoles.map((outputRole) => ({
        outputRole,
        shape: result.shape,
        mesh: result.mesh,
        topologyCandidates: result.topologyCandidates,
      }))
      result.shape = {
        ...result.shape,
        volume: this.bodyRoles.length,
        solidCount: this.bodyRoles.length,
      }
    }
    return { ok: true, result }
  }

  async exportDocument(input: Parameters<GeometryKernelEngine["exportDocument"]>[0]) {
    this.exportedFeatures.push([...input.features])
    return {
      file: input.format === "step" ? new Uint8Array([1, 2, 3]) : new Uint8Array([4, 5]),
      bodyCount: input.features.length,
    }
  }

  readonly drawnFeatures: unknown[] = []
  async projectDrawing(
    input: Parameters<NonNullable<GeometryKernelEngine["projectDrawing"]>>[0],
  ): Promise<DrawingProjection> {
    this.drawnFeatures.push({ features: [...input.features], views: [...input.views] })
    return {
      chordTolerance: DRAWING_CHORD_TOLERANCE_MM,
      bodyCount: input.features.length,
      views: input.views.map((view) => ({
        view,
        bounds: { min: [0, 0] as [number, number], max: [10, 5] as [number, number] },
        edges: [
          {
            visibility: "visible" as const,
            edgeClass: "sharp" as const,
            curve: {
              kind: "line" as const,
              start: [0, 0] as [number, number],
              end: [10, 5] as [number, number],
            },
          },
        ],
      })),
    }
  }

  async exportPrintMeshes(input: Parameters<GeometryKernelEngine["exportPrintMeshes"]>[0]) {
    this.printMeshExportedFeatures.push([...input.features])
    return {
      meshes: input.features.map(({ featureId, outputRole }) => ({
        featureId: this.printMeshFeatureIdOverride ?? featureId,
        ...(outputRole === undefined
          ? {}
          : { outputRole: this.printMeshOutputRoleOverride ?? outputRole }),
        vertices: [
          0, 0, 0, 1, 1, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1, 0, 0, 0, 1, 1, 0, 1, 1, 1, 1, 0, 0, 1,
          1, 1, 1, 0, 1, 1, 0, 0, 0, 1, 0, 0, 1, 0, 1, 0, 0, 0, 1, 0, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0,
          1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 0, 1, 1, 1, 0, 0, 1, 0, 0, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 1,
          0, 1, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 1, 0, 1, 1,
        ],
        triangles: Array.from({ length: 12 }, (_, index) => [
          index * 3,
          index * 3 + 1,
          index * 3 + 2,
        ]).flat(),
      })),
    }
  }

  async runKernelSpike(): Promise<never> {
    throw new Error("Kernel spikes are not used by the document worker.")
  }

  async runTopologySpike(): Promise<never> {
    throw new Error("Topology spikes are not used by the document worker.")
  }

  getHealth() {
    return { initialized: this.initialized, ownedShapeCount: 3, wasmHeapBytes: 1 }
  }

  synchronizeDocumentFeatures(
    documentId: string,
    retainedFeatures: readonly { featureId: string; contentHash: string }[],
  ) {
    this.synchronizedFeatures.push({ documentId, retainedFeatures })
    return retainedFeatures.length
  }

  disposeDocument(documentId: string) {
    this.disposedDocuments.push(documentId)
    return 0
  }
}

function request(
  requestId: string,
  options: { documentId?: string; revision?: number; generation?: number; height?: number } = {},
): DocumentWorkerRequest {
  const documentId = options.documentId ?? documentIds.primary
  const revision = options.revision ?? 1
  return {
    protocolVersion: DOCUMENT_PROTOCOL_VERSION,
    requestId,
    documentId,
    revision,
    generation: options.generation ?? 1,
    type: "rebuildDocument",
    document: document(documentId, revision, options.height),
    mesh: { chordTolerance: 0.05, angularTolerance: 0.1 },
  }
}

function createHarness(solveSketch: SketchSolvePort | null = null, transferBuffers = false) {
  const messages: DocumentWorkerResponse[] = []
  const transfers: Transferable[][] = []
  const engine = new FakeEngine()
  const endpoint: DocumentWorkerEndpoint = {
    postMessage(message, transfer = []) {
      messages.push(transferBuffers ? structuredClone(message, { transfer }) : message)
      transfers.push(transfer)
    },
  }
  return {
    engine,
    messages,
    transfers,
    runtime: new DocumentWorkerRuntime(engine, endpoint, undefined, solveSketch),
  }
}

it("routes exact reconstruction only to the active source revision and transfers its owned buffers", async () => {
  const { runtime, engine, messages, transfers } = createHarness(null, true)
  await runtime.handle(request("exact-source"))
  const sourceHash = rebuilt(messages, "exact-source").geometry.find(
    (item) => item.featureId === featureIds.box,
  )?.contentHash
  if (!sourceHash) throw new Error("Missing source fixture hash.")
  const input = {
    source: {
      documentId: documentIds.primary,
      featureId: featureIds.box,
      contentHash: sourceHash,
      outputRole: "result",
    },
    preserveFaceIds: [27],
    voxelGrid: { originMm: [0, 0, 0], cellSizeMm: 1, cells: [[0, 0, 0]] },
    sourceToPrintFrame: { originMm: [0, 0, 0], rotation: [0, 0, 0, 1] },
    protectedBoxes: [],
    preserveDepthMm: 2,
  }
  const operation = {
    protocolVersion: DOCUMENT_PROTOCOL_VERSION,
    requestId: "exact-cut",
    documentId: documentIds.primary,
    revision: 1,
    generation: 1,
    type: "reconstructPrintOptimization",
    input,
  }
  await runtime.handle(operation)
  const response = messages.at(-1)
  expect(response?.type).toBe("printOptimizationReconstructed")
  if (response?.type !== "printOptimizationReconstructed")
    throw new Error("Missing exact reconstruction response.")
  expect(response.reconstruction.verificationMesh.positions).toBeInstanceOf(Float64Array)
  expect(response.reconstruction.verificationMesh.positions.length).toBe(12)
  expect(transfers.at(-1)?.length).toBe(3)
  expect(engine.reconstructPrintOptimization).toHaveBeenCalledTimes(1)
  expect(engine.reconstructPrintOptimization).toHaveBeenCalledWith(input)
  await runtime.handle({ ...operation, requestId: "stale-revision", revision: 0 })
  expect(messages.at(-1)).toMatchObject({
    type: "failure",
    diagnostic: { message: expect.stringContaining("revision is stale") },
  })
  await runtime.handle({ ...operation, requestId: "stale-generation", generation: 2 })
  expect(messages.at(-1)?.type).toBe("failure")
  expect(engine.reconstructPrintOptimization).toHaveBeenCalledTimes(1)
  expect(engine.disposedDocuments).toEqual([])
})

function sketchSolverModule(): NativeSketchSolverModule {
  return {
    PARAMETER_METADATA_STRIDE: SKETCH_SOLVER_ABI.parameterMetadataStride,
    ENTITY_RECORD_STRIDE: SKETCH_SOLVER_ABI.entityRecordStride,
    CONSTRAINT_RECORD_STRIDE: SKETCH_SOLVER_ABI.constraintRecordStride,
    solveFlatSystem: vi.fn(
      (
        _parameterMetadata,
        parameterValues,
        _entityRecords,
        _constraintRecords,
        _constraintValues,
        _draggedParameters,
      ) => ({
        abiStatus: 0,
        solverStatus: 0,
        degreesOfFreedom: 2,
        maximumResidual: 1e-10,
        parameterValues: parameterValues.slice(),
        failedConstraints: new Uint32Array(),
      }),
    ),
    getHeapCapacityBytes: () => 16 * 1024 * 1024,
  }
}

function rebuilt(messages: readonly DocumentWorkerResponse[], requestId: string) {
  const response = messages.find(
    (message) => message.requestId === requestId && message.type === "documentRebuilt",
  )
  expect(response?.type).toBe("documentRebuilt")
  if (response?.type !== "documentRebuilt") throw new Error("Expected a rebuilt document response.")
  return response
}

describe("DocumentWorkerRuntime", () => {
  const filletId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3199")
  const draftId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3198")
  const forwardedFeatures = {
    fillet: {
      id: filletId,
      record: () =>
        featureRecordSchema.parse({
          schemaVersion: 0,
          id: filletId,
          type: filletFeatureType.type,
          parameters: { radius: createLengthQuantity(40) },
          dependencies: [featureIds.box],
          references: [],
          suppressed: false,
        }),
      message:
        "Fillet failed at radius 40 mm. Radius 5 mm built a valid single solid; this is not a maximum.",
    },
    draft: {
      id: draftId,
      record: () =>
        featureRecordSchema.parse({
          schemaVersion: 0,
          id: draftId,
          type: draftFeatureType.type,
          parameters: {
            targetBody: { schemaVersion: 0, featureId: featureIds.box, outputRole: "result" },
            faces: [
              {
                schemaVersion: 1,
                featureId: featureIds.box,
                outputRole: "result",
                kind: "face",
                semanticRole: "primitive.box.face.x-max",
                signature: {
                  kind: "face",
                  geometryClass: "PLANE",
                  measure: 1,
                  centroid: [1, 0.5, 0.5],
                  bounds: { min: [1, 0, 0], max: [1, 1, 1] },
                  boundaryCount: 4,
                  adjacentGeometryClasses: ["PLANE", "PLANE", "PLANE", "PLANE"],
                  direction: [1, 0, 0],
                  directionMode: "oriented",
                },
              },
            ],
            neutralPlane: { kind: "origin-plane", plane: "XY" },
            angle: createAngleQuantity(5, "deg"),
            flip: false,
          },
          dependencies: [featureIds.box],
          references: [],
          suppressed: false,
        }),
      message: "Draft cannot tilt selected face 2 or a face tangent to it.",
    },
  } as const

  /** Rebuilds a box and one forwarding feature whose kernel evaluation fails with `diagnostic`. */
  async function rebuildFailedFeature(
    kind: keyof typeof forwardedFeatures,
    diagnostic: Readonly<{ message: string; userActionable?: true }>,
  ) {
    const { runtime, engine, messages } = createHarness()
    const target = forwardedFeatures[kind]
    const evaluate = engine.evaluateFeature.bind(engine)
    engine.evaluateFeature = async (input, progress) =>
      input.featureId === target.id
        ? { ok: false, diagnostic: { code: "invalid-feature-geometry", ...diagnostic } }
        : evaluate(input, progress)
    const requestId = `${kind}-diagnostic`
    const input = request(requestId)
    if (input.type !== "rebuildDocument") throw new Error("Expected rebuild request.")
    input.document = documentRebuildSnapshotSchema.parse({
      ...input.document,
      features: [box(), target.record()],
    })
    await runtime.handle(input)
    return rebuilt(messages, requestId).evaluation.records.find(
      ({ featureId }) => featureId === target.id,
    )
  }

  it.each(["fillet", "draft"] as const)(
    "forwards the typed, user-actionable %s kernel message",
    async (kind) => {
      const { message } = forwardedFeatures[kind]
      expect(await rebuildFailedFeature(kind, { message, userActionable: true })).toMatchObject({
        status: "failed",
        diagnostics: [{ values: { reason: "invalid-feature-geometry", message } }],
      })
    },
  )

  it.each(["fillet", "draft"] as const)(
    "keeps the catalog advice for an untyped %s kernel failure",
    async (kind) => {
      const record = await rebuildFailedFeature(kind, {
        message: "Feature geometry evaluation failed.",
      })
      expect(record).toMatchObject({
        status: "failed",
        diagnostics: [{ values: { reason: "invalid-feature-geometry" } }],
      })
      if (record?.status !== "failed") throw new Error("Expected a failed evaluation record.")
      expect(record.diagnostics[0]?.values).not.toHaveProperty("message")
    },
  )

  it("stops stale evidence scanning before probing later model references", async () => {
    const { engine, messages, runtime } = createHarness()
    const featureId = featureIds.box
    const signature = {
      kind: "face" as const,
      geometryClass: "PLANE" as const,
      measure: 1,
      centroid: [0, 0, 0] as [number, number, number],
      bounds: {
        min: [0, 0, 0] as [number, number, number],
        max: [1, 1, 0] as [number, number, number],
      },
      direction: [0, 0, 1] as [number, number, number],
      directionMode: "oriented" as const,
      boundaryCount: 4,
      adjacentGeometryClasses: [],
    }
    const modelReference = (index: number) => ({
      schemaVersion: 0 as const,
      id: `0195b5ac-b220-7a2c-8c33-67a36a7f33${String(index).padStart(2, "0")}`,
      kind: "model-intersection" as const,
      reference: {
        schemaVersion: 0 as const,
        featureId,
        kind: "face" as const,
        semanticRole: "test.face",
        signature,
      },
      projectedLineId: `0195b5ac-b220-7a2c-8c33-67a36a7f34${String(index).padStart(2, "0")}`,
      projectedStartPointId: `0195b5ac-b220-7a2c-8c33-67a36a7f35${String(index).padStart(2, "0")}`,
      projectedEndPointId: `0195b5ac-b220-7a2c-8c33-67a36a7f36${String(index).padStart(2, "0")}`,
    })
    const modelSketch = {
      ...sketch(),
      externalReferences: [modelReference(1), modelReference(2)],
    }
    const snapshot = documentRebuildSnapshotSchema.parse({
      ...document(documentIds.primary),
      sketches: [modelSketch],
    })
    const modelGeometry = {
      ...geometry(),
      topologyCandidates: [
        {
          candidateId: "face:test",
          kind: "face" as const,
          meshFaceId: 1,
          semanticRole: "test.face",
          lineageTokens: [],
          signature,
        },
      ],
    }
    vi.spyOn(engine, "evaluateFeature").mockImplementation(async (_input, reportProgress) => {
      reportProgress("complete", 1)
      return { ok: true as const, result: modelGeometry }
    })
    let releaseFirst!: () => void
    let firstStarted!: () => void
    const firstProbe = new Promise<void>((resolve) => {
      releaseFirst = resolve
    })
    const started = new Promise<void>((resolve) => {
      firstStarted = resolve
    })
    let probeCount = 0
    engine.sectionPlanarFace = vi.fn(async () => {
      probeCount += 1
      if (probeCount === 1) {
        firstStarted()
        await firstProbe
      }
      return {
        ok: true as const,
        endpoints: [
          [0, 0, 0],
          [1, 0, 0],
        ] as const,
      }
    })
    const first = runtime.handle({
      ...request("stale-evidence", { generation: 1 }),
      document: snapshot,
    })
    await started
    const second = runtime.handle({
      ...request("fresh-evidence", { generation: 2 }),
      document: snapshot,
    })
    expect(probeCount).toBe(1)
    releaseFirst()
    await Promise.all([first, second])

    expect(probeCount).toBe(3)
    expect(
      messages.some(
        (message) => message.requestId === "stale-evidence" && message.type === "documentRebuilt",
      ),
    ).toBe(false)
    expect(messages).toContainEqual(
      expect.objectContaining({
        requestId: "stale-evidence",
        type: "failure",
        diagnostic: expect.objectContaining({ code: "stale-generation" }),
      }),
    )
    expect(rebuilt(messages, "fresh-evidence").modelReferenceEvidence).toEqual([
      expect.objectContaining({ referenceId: modelReference(1).id, status: "resolved" }),
      expect.objectContaining({ referenceId: modelReference(2).id, status: "resolved" }),
    ])
  })

  it("contains an orphaned sketch consumer while rebuilding independent features", async () => {
    const solveSketch = vi.fn<SketchSolvePort>()
    const { engine, messages, runtime } = createHarness(solveSketch)
    const deletedFeatureId = featureIds.datum
    const orphanReferenceId = "0195b5ac-b220-7a2c-8c33-67a36a7f3371"
    const circleId = "0195b5ac-b220-7a2c-8c33-67a36a7f3372"
    const sectionPlanarFace = vi.spyOn(engine, "sectionPlanarFace")
    const modelSketch = {
      ...sketch(),
      entities: [
        ...sketch().entities,
        {
          schemaVersion: 0 as const,
          id: circleId,
          type: "circle" as const,
          centerPointId: sketchIds.point,
          radius: 5,
          construction: false,
        },
      ],
      externalReferences: [
        {
          schemaVersion: 1 as const,
          id: orphanReferenceId,
          kind: "model-intersection" as const,
          reference: {
            schemaVersion: 0 as const,
            featureId: deletedFeatureId,
            kind: "face" as const,
            signature: {
              kind: "face" as const,
              geometryClass: "PLANE" as const,
              measure: 1,
              centroid: [0, 0, 0] as const,
              bounds: { min: [0, 0, 0] as const, max: [1, 1, 0] as const },
              direction: [0, 0, 1] as const,
              directionMode: "oriented" as const,
              boundaryCount: 4,
              adjacentGeometryClasses: [],
            },
          },
          projectedLineId: "0195b5ac-b220-7a2c-8c33-67a36a7f3471",
          projectedStartPointId: "0195b5ac-b220-7a2c-8c33-67a36a7f3571",
          projectedEndPointId: "0195b5ac-b220-7a2c-8c33-67a36a7f3671",
          orphanedSource: { kind: "deleted-feature" as const, featureId: deletedFeatureId },
        },
      ],
    }
    const extrusion: FeatureRecord = {
      schemaVersion: 0,
      id: featureIds.extrusion,
      type: extrusionFeatureType.type,
      parameters: {
        profile: {
          schemaVersion: 0,
          sketchId: modelSketch.id,
          outerBoundaryEntityIds: [circleId],
          holeBoundaryEntityIds: [],
        },
        distance: createLengthQuantity(10),
        symmetric: false,
        operation: "new",
      },
      dependencies: [],
      references: [],
      suppressed: false,
    }
    const baseDocument = document(documentIds.primary)
    await runtime.handle({
      ...request("orphaned-reference-rebuild"),
      document: documentRebuildSnapshotSchema.parse({
        ...baseDocument,
        sketches: [modelSketch],
        features: [extrusion, ...baseDocument.features],
      }),
    })

    const response = rebuilt(messages, "orphaned-reference-rebuild")
    expect(response.evaluation.records).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ featureId: featureIds.extrusion, status: "failed" }),
        expect.objectContaining({ featureId: featureIds.box, status: "succeeded" }),
      ]),
    )
    expect(engine.evaluatedFeatureIds).not.toContain(featureIds.extrusion)
    expect(engine.evaluatedFeatureIds).toContain(featureIds.box)
    expect(response.modelReferenceEvidence).toEqual([
      {
        sketchId: modelSketch.id,
        referenceId: orphanReferenceId,
        status: "broken",
      },
    ])
    expect(solveSketch).not.toHaveBeenCalled()
    expect(sectionPlanarFace).not.toHaveBeenCalled()
  })

  it("prepares only the adjacent source of a bounded final enlargement", async () => {
    for (const [factor, expression, expected] of [
      [1.5, null, true],
      [1.5, "1.5", true],
      [2, "2", true],
      [1.5, "3 / 2", false],
      [2.5, "2.5", false],
      [0.8, "0.8", false],
    ] as const) {
      const { engine, messages, runtime } = createHarness()
      const kernel: GeometryKernelEngine = engine
      const calls = vi.spyOn(kernel, "evaluateFeature")
      const scale = {
        ...box(),
        id: featureIds.boolean,
        type: scaleFeatureType.type,
        dependencies: [featureIds.box],
        parameters: {
          targetBody: { schemaVersion: 0, featureId: featureIds.box, outputRole: "result" },
          factor: createScalarQuantity(factor, expression),
          center: { kind: "origin" },
        },
      }
      const input = {
        ...request("scale"),
        document: { ...document(documentIds.primary), features: [box(), scale] },
      }
      await runtime.handle(input)
      expect(rebuilt(messages, "scale").evaluation.records.map(({ status }) => status)).toEqual([
        "succeeded",
        "succeeded",
      ])
      expect(calls.mock.calls.map((args) => args[3])).toEqual([expected, false])
      await runtime.handle({ ...input, requestId: "unchanged" })
      expect(calls).toHaveBeenCalledTimes(2)
      calls.mockRestore()
    }
  })

  it("owns incremental rebuild state and transfers cloned mesh buffers", async () => {
    const { engine, messages, runtime, transfers } = createHarness()

    await runtime.handle(request("initial"))
    await runtime.handle(request("clean"))
    await runtime.handle(request("changed", { revision: 2, height: 20 }))

    expect(engine.evaluatedFeatureIds).toEqual([
      featureIds.cylinder,
      featureIds.box,
      featureIds.boolean,
      featureIds.cylinder,
      featureIds.boolean,
    ])
    const initial = rebuilt(messages, "initial")
    expect(initial.evaluation.evaluatedFeatureIds).toEqual([
      featureIds.cylinder,
      featureIds.box,
      featureIds.boolean,
    ])
    expect(
      documentWorkerResponseSchema.safeParse({
        ...initial,
        geometry: initial.geometry.map((record, index) =>
          index === 0 ? { ...record, contentHash: "f".repeat(64) } : record,
        ),
      }).success,
    ).toBe(false)
    expect(rebuilt(messages, "clean").evaluation.reusedFeatureIds).toEqual([
      featureIds.cylinder,
      featureIds.box,
      featureIds.boolean,
    ])
    expect(rebuilt(messages, "changed").evaluation.evaluatedFeatureIds).toEqual([
      featureIds.cylinder,
      featureIds.boolean,
    ])
    expect(
      transfers.filter((transfer) => transfer.length > 0).map((transfer) => transfer.length),
    ).toEqual([12, 12, 12])
    expect(matchValue(engine.synchronizedFeatures.at(-1))).toMatchObject({
      documentId: documentIds.primary,
      retainedFeatures: expect.arrayContaining([
        expect.objectContaining({ featureId: featureIds.box }),
        expect.objectContaining({ featureId: featureIds.cylinder }),
        expect.objectContaining({ featureId: featureIds.boolean }),
      ]),
    })
  })

  it("transfers shared body mesh buffers without detaching or changing the cached mesh", async () => {
    const { engine, messages, runtime, transfers } = createHarness(null, true)
    engine.bodyRoles = ["result"]
    engine.precisePositions = new Float64Array([0.125, 1.5, -2.25])

    await runtime.handle(request("shared-mesh"))
    const initial = rebuilt(messages, "shared-mesh")
    const first = initial.geometry[0]?.geometry
    const precise = first?.mesh.precisePositions
    if (!first || !precise) throw new Error("Expected transferred geometry with precise positions.")
    expect(first.bodies?.[0]?.mesh.precisePositions?.buffer).toBe(precise.buffer)
    expect([...precise]).toEqual([0.125, 1.5, -2.25])
    expect(transfers.at(-1)).toHaveLength(15)
    expect(
      transfers.at(-1)?.every((buffer) => buffer instanceof ArrayBuffer && buffer.byteLength === 0),
    ).toBe(true)
    precise[0] = 100
    first.mesh.positions[0] = 100

    await runtime.handle(request("cached-shared-mesh", { revision: 2 }))
    const cached = rebuilt(messages, "cached-shared-mesh")
    expect(cached.evaluation.evaluatedFeatureIds).toEqual([])
    expect(cached.geometry[0]?.geometry.mesh.precisePositions).toEqual(
      new Float64Array([0.125, 1.5, -2.25]),
    )
    expect(cached.geometry[0]?.geometry.mesh.positions).toEqual(
      new Float32Array([0.125, 1.5, -2.25]),
    )
  })

  it("stops scheduling kernel evaluations when an in-flight rebuild is superseded", async () => {
    const { engine, messages, runtime } = createHarness()
    await runtime.handle(request("original"))
    engine.evaluatedFeatureIds.length = 0
    const started = Promise.withResolvers<void>()
    const released = Promise.withResolvers<void>()
    const evaluate = engine.evaluateFeature.bind(engine)
    vi.spyOn(engine, "evaluateFeature").mockImplementation(async (input, progress) => {
      if (engine.evaluatedFeatureIds.length === 0) {
        started.resolve()
        await released.promise
      }
      return evaluate(input, progress)
    })

    const stale = runtime.handle(
      request("stale-kernel", { revision: 2, generation: 2, height: 75 }),
    )
    await started.promise
    const fresh = runtime.handle(request("fresh-kernel", { revision: 3, generation: 3 }))
    released.resolve()
    await Promise.all([stale, fresh])

    // The superseded native call replaced the cylinder. Undo needs the original shape again.
    expect(engine.evaluatedFeatureIds).toEqual([
      featureIds.cylinder,
      featureIds.cylinder,
      featureIds.box,
      featureIds.boolean,
    ])
    expect(messages.filter(({ requestId }) => requestId === "stale-kernel")).toEqual([
      expect.objectContaining({
        type: "failure",
        diagnostic: expect.objectContaining({ code: "stale-generation", retryable: false }),
      }),
    ])
    expect(rebuilt(messages, "fresh-kernel").geometry).toHaveLength(3)
  })

  it("releases native feature content removed from the rebuilt document", async () => {
    const { engine, runtime } = createHarness()
    await runtime.handle(request("before-remove"))
    await runtime.handle({
      ...request("after-remove", { revision: 2, generation: 2 }),
      document: documentRebuildSnapshotSchema.parse({
        ...document(documentIds.primary, 2),
        features: [box(), cylinder()],
      }),
    })

    expect(matchValue(engine.synchronizedFeatures.at(-1))).toMatchObject({
      documentId: documentIds.primary,
      retainedFeatures: expect.arrayContaining([
        expect.objectContaining({ featureId: featureIds.box }),
        expect.objectContaining({ featureId: featureIds.cylinder }),
      ]),
    })
    expect(engine.synchronizedFeatures.at(-1)?.retainedFeatures).toHaveLength(2)
  })

  it("evaluates document variables before incremental geometry scheduling", async () => {
    const { engine, messages, runtime } = createHarness()
    const variableId = "0195b5ac-b240-7a2c-8c33-67a36a7f21ac"
    const authoredBox: FeatureRecord = {
      ...box(),
      parameters: {
        ...box().parameters,
        width: createLengthQuantity(20, "mm", "#width"),
      },
    }
    const rebuildRequest = (requestId: string, revision: number, expression: string) => ({
      ...request(requestId, { revision }),
      document: documentRebuildSnapshotSchema.parse({
        ...document(documentIds.primary, revision),
        variables: [{ schemaVersion: 0, id: variableId, name: "width", expression }],
        features: [authoredBox],
      }),
    })

    await runtime.handle(rebuildRequest("variable-initial", 1, "20 mm"))
    await runtime.handle(rebuildRequest("variable-changed", 2, "24 mm"))
    await runtime.handle(rebuildRequest("variable-equivalent", 3, "12 * 2 mm"))

    expect(engine.evaluatedInputs).toHaveLength(2)
    expect(engine.evaluatedInputs.map(({ content }) => content.feature.parameters)).toEqual([
      { width: 20, depth: 30, height: 40, centered: false, origin: [0, 0, 0] },
      { width: 24, depth: 30, height: 40, centered: false, origin: [0, 0, 0] },
    ])
    expect(rebuilt(messages, "variable-equivalent").evaluation.reusedFeatureIds).toEqual([
      featureIds.box,
    ])
  })

  it("isolates document state and disposes native ownership", async () => {
    const { engine, messages, runtime } = createHarness()
    await runtime.handle(request("primary"))
    await runtime.handle(request("other", { documentId: documentIds.other }))
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "health",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "healthCheck",
    })
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "dispose",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "disposeDocument",
    })

    expect(messages.find(({ requestId }) => requestId === "health")).toMatchObject({
      type: "health",
      activeDocuments: 2,
    })
    expect(engine.disposedDocuments).toEqual([documentIds.primary])
    expect(messages.at(-1)).toMatchObject({ type: "documentDisposed", ownedShapeCount: 0 })
  })

  it("exports only successful terminal bodies and transfers the exact file", async () => {
    const { engine, messages, runtime, transfers } = createHarness()
    await runtime.handle(request("rebuild-for-export"))
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "export-step",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "exportDocument",
      format: "step",
    })

    const booleanRecord = rebuilt(messages, "rebuild-for-export").evaluation.records.find(
      ({ featureId }) => featureId === featureIds.boolean,
    )
    expect(booleanRecord?.status).toBe("succeeded")
    if (booleanRecord?.status !== "succeeded") throw new Error("Expected successful Boolean.")
    expect(engine.exportedFeatures).toEqual([
      [{ featureId: featureIds.boolean, contentHash: booleanRecord.contentHash }],
    ])
    expect(messages.at(-1)).toMatchObject({
      type: "documentExported",
      format: "step",
      file: new Uint8Array([1, 2, 3]),
      bodyCount: 1,
    })
    expect(transfers.at(-1)).toEqual([expect.any(ArrayBuffer)])
    const exportedTransfer = transfers.at(-1)?.[0]
    if (!(exportedTransfer instanceof ArrayBuffer)) throw new Error("Expected export transfer.")
    expect(exportedTransfer.byteLength).toBe(3)
  })

  it.each(["stl", "3mf"] as const)(
    "forwards resolved texture masks and the triangle budget to %s export",
    async (format) => {
      const { engine, runtime } = createHarness()
      await runtime.handle(request("rebuild-texture-export"))
      const stlExport = vi.spyOn(engine, "exportDocument")
      const printExport = vi.spyOn(engine, "exportPrintMeshes")
      const surfaceTextures = [
        {
          featureId: featureIds.boolean,
          outputRole: "result",
          layers: [
            {
              id: "layer",
              enabled: true,
              targetFaceIds: null,
              mask: { base: "all" as const, strokes: [] },
              map: { kind: "builtin" as const, pattern: "ridges" as const },
              mapping: { kind: "planar" as const, axis: "z" as const },
              heightMm: 0.3,
              sizeUMm: 5,
              sizeVMm: 5,
              rotationDeg: 0,
              offsetUMm: 0,
              offsetVMm: 0,
              direction: "outward" as const,
              invert: false,
              boundaryFadeMm: 0,
              blend: "add" as const,
            },
          ],
        },
      ]
      const textureQuality = { maxEdgeLengthMm: 1, maxTriangles: 2_000 }
      const meshQuality = { chordTolerance: 0.01, angularTolerance: 0.05 }
      await runtime.handle({
        protocolVersion: DOCUMENT_PROTOCOL_VERSION,
        requestId: `texture-${format}`,
        documentId: documentIds.primary,
        revision: 1,
        generation: 1,
        type: "exportDocument",
        format,
        surfaceTextures,
        textureQuality,
        meshQuality,
      })
      expect(format === "stl" ? stlExport : printExport).toHaveBeenCalledWith(
        expect.objectContaining({ surfaceTextures, textureQuality, meshQuality }),
      )
    },
  )

  it("writes a 3MF archive from print meshes with matching terminal body identities", async () => {
    const { engine, messages, runtime, transfers } = createHarness()
    await runtime.handle(request("rebuild-for-3mf-export"))
    const rebuild = rebuilt(messages, "rebuild-for-3mf-export")
    const terminalRecord = rebuild.evaluation.records.find(
      ({ featureId }) => featureId === featureIds.boolean,
    )
    expect(terminalRecord?.status).toBe("succeeded")
    if (terminalRecord?.status !== "succeeded") throw new Error("Expected successful Boolean.")

    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "export-3mf",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "exportDocument",
      format: "3mf",
    })

    expect(engine.printMeshExportedFeatures).toEqual([
      [{ featureId: featureIds.boolean, contentHash: terminalRecord.contentHash }],
    ])
    expect(messages.at(-1)).toMatchObject({
      type: "documentExported",
      format: "3mf",
      bodyCount: 1,
    })
    const response = messages.at(-1)
    if (response?.type !== "documentExported") throw new Error("Expected 3MF export response.")
    expect([...response.file.slice(0, 2)]).toEqual([80, 75])
    expect(transfers.at(-1)).toEqual([expect.any(ArrayBuffer)])
  })

  it("writes named, colored GLB and OBJ archives from the same print meshes", async () => {
    const { messages, runtime } = createHarness()
    await runtime.handle(request("rebuild-for-visual-export"))
    const appearance = { color: "#ff0000", metalness: 0.5, roughness: 0.25, opacity: 1 }
    const exported = async (format: "glb" | "obj") => {
      await runtime.handle({
        protocolVersion: DOCUMENT_PROTOCOL_VERSION,
        requestId: `export-${format}`,
        documentId: documentIds.primary,
        revision: 1,
        generation: 1,
        type: "exportDocument",
        format,
        bodies: [{ featureId: featureIds.boolean, name: "Housing", appearance }],
      })
      const response = messages.at(-1)
      if (response?.type !== "documentExported") throw new Error(`Expected ${format} export.`)
      expect(response).toMatchObject({ format, bodyCount: 1 })
      return response.file
    }
    const glb = await exported("glb")
    const view = new DataView(glb.buffer, glb.byteOffset, glb.byteLength)
    expect(view.getUint32(0, true)).toBe(0x46546c67)
    const json = JSON.parse(strFromU8(glb.subarray(20, 20 + view.getUint32(12, true))))
    expect(json.nodes).toEqual([{ name: "Housing", mesh: 0 }])
    expect(json.materials[0].pbrMetallicRoughness).toEqual({
      baseColorFactor: [1, 0, 0, 1],
      metallicFactor: 0.5,
      roughnessFactor: 0.25,
    })
    const archive = unzipSync(await exported("obj"))
    expect(strFromU8(archive["model.obj"] as Uint8Array)).toContain("o Housing\n")
    expect(strFromU8(archive["model.mtl"] as Uint8Array)).toContain("Kd 1 0 0")
  })

  it("prepares an oriented print copy without changing the rebuilt design revision", async () => {
    const { messages, runtime } = createHarness()
    await runtime.handle(request("rebuild-for-print-preparation"))
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "prepared-print",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "exportDocument",
      format: "3mf",
      printPreparation: {
        rotationX: 45,
        rotationY: 0,
        layerHeight: 0.2,
        clearance: 0.2,
        thickness: 0.6,
        spacing: 8,
        reach: 6,
        supports: true,
      },
    })
    const prepared = messages.at(-1)
    expect(prepared).toMatchObject({
      type: "documentExported",
      revision: 1,
      printPreparation: { report: { bodyCount: 1 } },
    })
    if (prepared?.type !== "documentExported" || !prepared.printPreparation)
      throw new Error("Expected prepared print.")
    expect([...prepared.file.slice(0, 2)]).toEqual([80, 75])
    const [preparedBody] = prepared.printPreparation.meshes
    if (!preparedBody) throw new Error("Expected a prepared body mesh.")
    const minZ = preparedBody.vertices
      .filter((_, index) => index % 3 === 2)
      .reduce((a, b) => Math.min(a, b), Infinity)
    expect(minZ).toBeCloseTo(0, 7)
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "design-export-after-print",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "exportDocument",
      format: "3mf",
    })
    expect(messages.at(-1)).toMatchObject({ type: "documentExported", revision: 1, bodyCount: 1 })
    expect(messages.at(-1)).not.toHaveProperty("printPreparation")
  })

  it("never exports datum-plane display geometry as a printable body", async () => {
    const { engine, runtime } = createHarness()
    const datumDocument = documentRebuildSnapshotSchema.parse({
      ...document(documentIds.primary),
      features: [datum(), boolean(), cylinder(), box()],
    })
    const rebuildWithDatum = request("rebuild-with-datum")
    if (rebuildWithDatum.type !== "rebuildDocument") {
      throw new Error("Expected a document rebuild request.")
    }
    await runtime.handle({ ...rebuildWithDatum, document: datumDocument })
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "export-with-datum",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "exportDocument",
      format: "step",
    })

    expect(engine.exportedFeatures.at(-1)?.map(({ featureId }) => featureId)).toEqual([
      featureIds.boolean,
    ])
  })

  it("rejects print meshes whose identities do not match terminal bodies", async () => {
    const { engine, messages, runtime } = createHarness()
    engine.printMeshFeatureIdOverride = featureIds.box
    await runtime.handle(request("rebuild-for-mismatched-3mf-export"))
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "export-mismatched-3mf",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "exportDocument",
      format: "3mf",
    })

    expect(messages.at(-1)).toMatchObject({
      type: "failure",
      diagnostic: {
        code: "export-failed",
        message: "Print mesh export returned mismatched feature bodies.",
        retryable: true,
      },
    })
  })

  it("solves the exact rebuilt sketch through the production flat ABI boundary", async () => {
    const module = sketchSolverModule()
    const solvePort = vi.fn((input: Parameters<SketchSolvePort>[0]) =>
      solveSketchRecord(module, input),
    )
    const { messages, runtime } = createHarness(solvePort)
    await runtime.handle({
      ...request("rebuild-for-sketch"),
      document: documentRebuildSnapshotSchema.parse({
        ...document(documentIds.primary),
        sketches: [sketch()],
      }),
    })
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "solve-sketch",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "solveSketch",
      sketchId: sketchIds.sketch,
      continuation: null,
      draggedPoints: [{ entityId: sketchIds.point, x: 10, y: 20 }],
    })

    const rebuild = messages.find(
      ({ requestId, type }) => requestId === "rebuild-for-sketch" && type === "documentRebuilt",
    )
    expect(rebuild).toMatchObject({
      type: "documentRebuilt",
      sketches: [{ sketchId: sketchIds.sketch }],
    })
    expect(
      Array.from(
        rebuild?.type === "documentRebuilt" ? (rebuild.sketches[0]?.pointPositions ?? []) : [],
      ),
    ).toEqual([1, 2, 0])
    expect(module.solveFlatSystem).toHaveBeenCalledTimes(2)
    expect(messages.find(({ requestId }) => requestId === "solve-sketch")).toMatchObject({
      type: "sketchSolved",
      solution: {
        sketchId: sketchIds.sketch,
        sourceRevision: 1,
        status: "under-constrained",
        points: [{ entityId: sketchIds.point, x: 10, y: 20 }],
      },
    })
  })

  it("solves a validated transient sketch without adding it to committed worker state", async () => {
    const solvePort = vi.fn((input: Parameters<SketchSolvePort>[0]) =>
      solveSketchRecord(sketchSolverModule(), input),
    )
    const { messages, runtime } = createHarness(solvePort)
    await runtime.handle({
      ...request("rebuild-before-draft-sketch"),
      document: documentRebuildSnapshotSchema.parse({
        ...document(documentIds.primary),
        sketches: [],
      }),
    })
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "solve-draft-sketch",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "solveSketch",
      sketchId: sketchIds.sketch,
      draftSketch: { ...sketch(), label: "Unsaved worker profile" },
      continuation: null,
      draggedPoints: [],
    })
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "solve-uncommitted-sketch-without-draft",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "solveSketch",
      sketchId: sketchIds.sketch,
      draftSketch: null,
      continuation: null,
      draggedPoints: [],
    })

    expect(solvePort).toHaveBeenCalledTimes(1)
    expect(solvePort.mock.calls[0]?.[0]).toMatchObject({
      revision: 1,
      sketch: { id: sketchIds.sketch, label: "Unsaved worker profile" },
    })
    expect(messages.find(({ requestId }) => requestId === "solve-draft-sketch")).toMatchObject({
      type: "sketchSolved",
      solution: { sketchId: sketchIds.sketch, sourceRevision: 1 },
    })
    expect(
      messages.find(({ requestId }) => requestId === "solve-uncommitted-sketch-without-draft"),
    ).toMatchObject({ type: "failure", diagnostic: { code: "sketch-not-found" } })
  })

  it("projects a persisted external point through world space into a different sketch frame", async () => {
    const module = sketchSolverModule()
    const solvePort = vi.fn((input: Parameters<SketchSolvePort>[0]) =>
      solveSketchRecord(module, input),
    )
    const dependent = {
      schemaVersion: 0,
      id: "0195b5ac-b220-7a2c-8c33-67a36a7f3203",
      label: "Attached profile",
      plane: "xz",
      entities: [
        {
          schemaVersion: 0,
          id: "0195b5ac-b220-7a2c-8c33-67a36a7f3204",
          type: "point",
          x: 0,
          y: 0,
          construction: false,
        },
      ],
      constraints: [
        {
          schemaVersion: 0,
          id: "0195b5ac-b220-7a2c-8c33-67a36a7f3205",
          type: "coincident",
          firstPointId: "0195b5ac-b220-7a2c-8c33-67a36a7f3204",
          secondPointId: "0195b5ac-b220-7a2c-8c33-67a36a7f3207",
        },
      ],
      externalReferences: [
        {
          schemaVersion: 0,
          id: "0195b5ac-b220-7a2c-8c33-67a36a7f3206",
          sourceSketchId: sketchIds.sketch,
          sourcePointId: sketchIds.point,
          projectedPointId: "0195b5ac-b220-7a2c-8c33-67a36a7f3207",
        },
      ],
    } as const
    const { messages, runtime } = createHarness(solvePort)
    await runtime.handle({
      ...request("rebuild-for-external-point"),
      document: documentRebuildSnapshotSchema.parse({
        ...document(documentIds.primary),
        sketches: [sketch(), dependent],
      }),
    })
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "solve-external-point",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "solveSketch",
      sketchId: dependent.id,
      continuation: null,
      draggedPoints: [],
    })

    expect(messages.find(({ requestId }) => requestId === "solve-external-point")).toMatchObject({
      type: "sketchSolved",
      solution: { sketchId: dependent.id },
    })
    expect(
      solvePort.mock.calls.find(([input]) => input.sketch.id === dependent.id)?.[0].externalPoints,
    ).toEqual([
      {
        schemaVersion: 0,
        id: dependent.externalReferences[0].projectedPointId,
        type: "point",
        construction: true,
        x: 1,
        y: 0,
      },
    ])
  })

  it("projects a persisted external line as fixed construction geometry", async () => {
    const module = sketchSolverModule()
    const solvePort = vi.fn((input: Parameters<SketchSolvePort>[0]) =>
      solveSketchRecord(module, input),
    )
    const sourceEndPointId = "0195b5ac-b220-7a2c-8c33-67a36a7f3221"
    const sourceLineId = "0195b5ac-b220-7a2c-8c33-67a36a7f3222"
    const source = {
      ...sketch(),
      entities: [
        ...sketch().entities,
        {
          schemaVersion: 0,
          id: sourceEndPointId,
          type: "point",
          x: 6,
          y: 2,
          construction: false,
        },
        {
          schemaVersion: 0,
          id: sourceLineId,
          type: "line",
          startPointId: sketchIds.point,
          endPointId: sourceEndPointId,
          construction: false,
        },
      ],
    } as const
    const dependent = {
      schemaVersion: 0,
      id: "0195b5ac-b220-7a2c-8c33-67a36a7f3223",
      label: "Projected layout",
      plane: "xz",
      entities: [],
      constraints: [],
      externalReferences: [
        {
          schemaVersion: 0,
          id: "0195b5ac-b220-7a2c-8c33-67a36a7f3224",
          kind: "line",
          sourceSketchId: source.id,
          sourceLineId,
          projectedLineId: "0195b5ac-b220-7a2c-8c33-67a36a7f3225",
          projectedStartPointId: "0195b5ac-b220-7a2c-8c33-67a36a7f3226",
          projectedEndPointId: "0195b5ac-b220-7a2c-8c33-67a36a7f3227",
        },
      ],
    } as const
    const { runtime } = createHarness(solvePort)
    await runtime.handle({
      ...request("rebuild-for-external-line"),
      document: documentRebuildSnapshotSchema.parse({
        ...document(documentIds.primary),
        sketches: [source, dependent],
      }),
    })

    expect(
      solvePort.mock.calls.find(([input]) => input.sketch.id === dependent.id)?.[0].externalLines,
    ).toEqual([
      {
        startPoint: {
          schemaVersion: 0,
          id: dependent.externalReferences[0].projectedStartPointId,
          type: "point",
          construction: true,
          x: 1,
          y: 0,
        },
        endPoint: {
          schemaVersion: 0,
          id: dependent.externalReferences[0].projectedEndPointId,
          type: "point",
          construction: true,
          x: 6,
          y: 0,
        },
        line: {
          schemaVersion: 0,
          id: dependent.externalReferences[0].projectedLineId,
          type: "line",
          construction: true,
          startPointId: dependent.externalReferences[0].projectedStartPointId,
          endPointId: dependent.externalReferences[0].projectedEndPointId,
        },
      },
    ])
  })

  it("rejects unavailable, stale, missing, and invalid sketch solve state without mutation", async () => {
    const unavailable = createHarness()
    await unavailable.runtime.handle({
      ...request("rebuild-without-solver"),
      document: documentRebuildSnapshotSchema.parse({
        ...document(documentIds.primary),
        sketches: [sketch()],
      }),
    })
    await unavailable.runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "unavailable-solver",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "solveSketch",
      sketchId: sketchIds.sketch,
      continuation: null,
      draggedPoints: [],
    })
    expect(unavailable.messages.at(-1)).toMatchObject({
      type: "failure",
      diagnostic: { code: "sketch-solver-unavailable", retryable: false },
    })
    const unavailableRebuild = unavailable.messages.find(
      ({ requestId, type }) => requestId === "rebuild-without-solver" && type === "documentRebuilt",
    )
    expect(
      Array.from(
        unavailableRebuild?.type === "documentRebuilt"
          ? (unavailableRebuild.sketches[0]?.pointPositions ?? [])
          : [],
      ),
    ).toEqual([1, 2, 0])

    const module = sketchSolverModule()
    const harness = createHarness((input) => solveSketchRecord(module, input))
    await harness.runtime.handle({
      ...request("rebuild-valid-sketch"),
      document: documentRebuildSnapshotSchema.parse({
        ...document(documentIds.primary),
        sketches: [sketch()],
      }),
    })
    vi.mocked(module.solveFlatSystem).mockClear()
    await harness.runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "stale-sketch",
      documentId: documentIds.primary,
      revision: 2,
      generation: 1,
      type: "solveSketch",
      sketchId: sketchIds.sketch,
      continuation: null,
      draggedPoints: [],
    })
    await harness.runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "missing-sketch",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "solveSketch",
      sketchId: "0195b5ac-b220-7a2c-8c33-67a36a7f3299",
      continuation: null,
      draggedPoints: [],
    })
    await harness.runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "future-continuation",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "solveSketch",
      sketchId: sketchIds.sketch,
      continuation: {
        schemaVersion: 0,
        sketchId: sketchIds.sketch,
        sourceRevision: 2,
        points: [],
        circles: [],
      },
      draggedPoints: [],
    })
    expect(harness.messages.find(({ requestId }) => requestId === "stale-sketch")).toMatchObject({
      type: "failure",
      diagnostic: { code: "sketch-state-unavailable" },
    })
    expect(harness.messages.find(({ requestId }) => requestId === "missing-sketch")).toMatchObject({
      type: "failure",
      diagnostic: { code: "sketch-not-found" },
    })
    expect(
      harness.messages.find(({ requestId }) => requestId === "future-continuation"),
    ).toMatchObject({ type: "failure", diagnostic: { code: "sketch-solve-invalid" } })
    expect(module.solveFlatSystem).not.toHaveBeenCalled()
  })

  it("projects drawing views of the exported terminal bodies at the rebuilt revision", async () => {
    const { engine, messages, runtime } = createHarness()
    await runtime.handle(request("rebuild-for-drawing"))
    const operation = {
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "draw",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "projectDrawing",
      views: ["front", "isometric"],
    } as const
    await runtime.handle(operation)
    const booleanRecord = rebuilt(messages, "rebuild-for-drawing").evaluation.records.find(
      ({ featureId }) => featureId === featureIds.boolean,
    )
    if (booleanRecord?.status !== "succeeded") throw new Error("Expected successful Boolean.")
    expect(engine.drawnFeatures).toEqual([
      {
        features: [{ featureId: featureIds.boolean, contentHash: booleanRecord.contentHash }],
        views: ["front", "isometric"],
      },
    ])
    expect(messages.at(-1)).toMatchObject({
      type: "drawingProjected",
      projection: { bodyCount: 1, views: [{ view: "front" }, { view: "isometric" }] },
    })
    await runtime.handle({ ...operation, requestId: "stale-draw", revision: 2 })
    expect(messages.at(-1)).toMatchObject({
      type: "failure",
      diagnostic: { code: "export-state-unavailable", retryable: true },
    })
    await runtime.handle({ ...operation, requestId: "duplicate-view", views: ["top", "top"] })
    expect(messages.at(-1)).toMatchObject({
      type: "failure",
      diagnostic: { code: "invalid-request" },
    })
    expect(engine.drawnFeatures).toHaveLength(1)
  })

  it("reports an engine without exact drawing projection as a failed drawing", async () => {
    const { engine, messages, runtime } = createHarness()
    await runtime.handle(request("rebuild-without-drawing"))
    Object.defineProperty(engine, "projectDrawing", { value: undefined })
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "unsupported-draw",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "projectDrawing",
      views: ["top"],
    })
    expect(messages.at(-1)).toMatchObject({
      type: "failure",
      diagnostic: { code: "export-failed", message: "Exact drawing projection is unavailable." },
    })
  })

  it("reports a projection budget overrun as a non-retryable too-complex drawing", async () => {
    const { engine, messages, runtime } = createHarness()
    await runtime.handle(request("rebuild-for-budget"))
    vi.spyOn(engine, "projectDrawing").mockRejectedValueOnce(
      new DrawingBudgetError("A drawing view has more than 50,000 projected edges."),
    )
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "budget-draw",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "projectDrawing",
      views: ["top"],
    })
    expect(messages.at(-1)).toMatchObject({
      type: "failure",
      diagnostic: {
        code: "drawing-too-complex",
        message: "A drawing view has more than 50,000 projected edges.",
        retryable: false,
      },
    })
  })

  it("rejects stale and empty export revisions without invoking the engine", async () => {
    const { engine, messages, runtime } = createHarness()
    await runtime.handle(request("rebuild-before-stale-export"))
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "stale-export",
      documentId: documentIds.primary,
      revision: 2,
      generation: 1,
      type: "exportDocument",
      format: "stl",
    })
    await runtime.handle({
      ...request("empty-rebuild", { documentId: documentIds.other }),
      document: documentRebuildSnapshotSchema.parse({
        ...document(documentIds.other),
        features: [],
      }),
    })
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "empty-export",
      documentId: documentIds.other,
      revision: 1,
      generation: 1,
      type: "exportDocument",
      format: "step",
    })

    expect(messages.find(({ requestId }) => requestId === "stale-export")).toMatchObject({
      type: "failure",
      diagnostic: { code: "export-state-unavailable", retryable: true },
    })
    expect(messages.find(({ requestId }) => requestId === "empty-export")).toMatchObject({
      type: "failure",
      diagnostic: { code: "no-exportable-bodies", retryable: false },
    })
    expect(engine.exportedFeatures).toEqual([])
  })

  it("drops queued stale generations before geometry evaluation", async () => {
    const { engine, messages, runtime } = createHarness()
    const stale = runtime.handle(request("stale", { generation: 1 }))
    const current = runtime.handle(request("current", { generation: 2 }))
    await Promise.all([stale, current])

    expect(messages.find(({ requestId }) => requestId === "stale")).toMatchObject({
      type: "failure",
      diagnostic: { code: "stale-generation" },
    })
    expect(rebuilt(messages, "current").evaluation.evaluatedFeatureIds).toHaveLength(3)
    expect(engine.evaluatedFeatureIds).toHaveLength(3)
  })

  it("preserves the generation watermark across queued disposal", async () => {
    const { engine, messages, runtime } = createHarness()
    const dispose = runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "dispose-first",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "disposeDocument",
    })
    const current = runtime.handle(request("after-dispose", { generation: 2 }))
    const stale = runtime.handle(request("stale-after-dispose", { generation: 1 }))
    await Promise.all([dispose, current, stale])

    expect(rebuilt(messages, "after-dispose").evaluation.evaluatedFeatureIds).toHaveLength(3)
    expect(messages.find(({ requestId }) => requestId === "stale-after-dispose")).toMatchObject({
      type: "failure",
      diagnostic: { code: "stale-generation" },
    })
    expect(engine.evaluatedFeatureIds).toHaveLength(3)
  })

  it("rejects unsupported protocol versions without invoking the engine", async () => {
    const { engine, messages, runtime } = createHarness()
    await runtime.handle({ ...request("invalid"), protocolVersion: 99 })

    expect(engine.initialized).toBe(false)
    expect(messages).toHaveLength(1)
    expect(messages[0]).toMatchObject({
      type: "failure",
      diagnostic: { code: "unsupported-protocol-version" },
    })

    await expect(
      runtime.handle({ ...request("invalid-document"), documentId: "not-a-document-id" }),
    ).resolves.toBeUndefined()
    expect(messages.at(-1)).toMatchObject({
      type: "failure",
      documentId: "00000000-0000-7000-8000-000000000000",
      diagnostic: { code: "invalid-request" },
    })
  })
})

describe("document body catalogs", () => {
  it.each(["step", "stl", "3mf"] as const)(
    "retains borrowed Loft end supports in body geometry, measurements and %s export",
    async (format) => {
      const fixture = createLoftV3Project(),
        loft = featureRecordSchema.parse({
          schemaVersion: 0,
          id: id(900),
          type: loftFeatureTypeV3.type,
          parameters: loftFeatureParametersV3Schema.parse({
            sections: fixture.sections,
            ruled: false,
            outerCorrespondence: fixture.outerCorrespondence,
            rails: [],
            guides: [],
            start: [
              {
                segmentTrack: 0,
                continuity: "G1",
                support: {
                  schemaVersion: 1,
                  kind: "face",
                  featureId: id(850),
                  outputRole: "result",
                  semanticRole: "primitive.box.side.y-min",
                  signature: {
                    kind: "face",
                    geometryClass: "PLANE",
                    measure: 40,
                    centroid: [0, -2, 5],
                    bounds: { min: [-2, -2, 0], max: [2, -2, 10] },
                    boundaryCount: 4,
                    adjacentGeometryClasses: ["PLANE"],
                    directionMode: "oriented",
                    direction: [0, -1, 0],
                  },
                },
              },
            ],
            end: [],
          }),
          dependencies: [id(850)],
          references: [],
          suppressed: false,
        }),
        snapshot = documentSnapshotSchema.parse({
          ...fixture.snapshot,
          revision: fixture.snapshot.revision + 1,
          features: [...fixture.snapshot.features, loft],
        }),
        { engine, runtime, messages } = createHarness((input) =>
          solveSketchRecord(sketchSolverModule(), input),
        )
      engine.bodyRoles = ["result"]
      await runtime.handle({
        ...request("loft-retained-support", {
          documentId: snapshot.id,
          revision: snapshot.revision,
        }),
        document: documentRebuildSnapshotSchema.parse(snapshot),
      })
      const response = rebuilt(messages, "loft-retained-support"),
        expectedIds = [id(850), id(851), id(900)]
      expect(response.evaluation.records.every((record) => record.status === "succeeded")).toBe(
        true,
      )
      expect(
        matchValue(engine.evaluatedInputs.find((input) => input.featureId === loft.id)),
      ).toMatchObject({
        content: { schemaVersion: 1, feature: { inputRoles: ["result"] } },
        dependencies: [
          { featureId: id(850), contentHash: expect.any(String), outputRole: "result" },
        ],
      })
      expect(
        terminalBodyGeometry({
          features: snapshot.features,
          geometry: response.geometry.map((record) => featureGeometryRecordSchema.parse(record)),
          evaluation: {
            ...response.evaluation,
            records: response.evaluation.records.map((record) =>
              featureEvaluationRecordSchema.parse(record),
            ),
            dirtyFeatureIds: response.evaluation.dirtyFeatureIds.map((value) =>
              featureIdSchema.parse(value),
            ),
            evaluatedFeatureIds: response.evaluation.evaluatedFeatureIds.map((value) =>
              featureIdSchema.parse(value),
            ),
            reusedFeatureIds: response.evaluation.reusedFeatureIds.map((value) =>
              featureIdSchema.parse(value),
            ),
          },
        })?.map(({ featureId }) => featureId),
      ).toEqual<unknown>(expectedIds)
      const measured = createModelBodyMeasurementEvidence(snapshot, { ok: true, response })
      if (!measured.ok) throw new Error(measured.code)
      const outputs = bodyMeasurementOutputs(snapshot.features, measured.evidence)
      if (!outputs) throw new Error("Borrowed support metrics must remain current.")
      expect(
        terminalBodyOutputs(snapshot.features, outputs)?.map(({ featureId }) => featureId),
      ).toEqual<unknown>(expectedIds)
      await runtime.handle({
        protocolVersion: DOCUMENT_PROTOCOL_VERSION,
        requestId: "export-loft-retained-support",
        documentId: snapshot.id,
        revision: snapshot.revision,
        generation: 1,
        type: "exportDocument",
        format,
      })
      const exported = format === "3mf" ? engine.printMeshExportedFeatures : engine.exportedFeatures
      expect(exported.at(-1)).toEqual(
        expectedIds.map((featureId) => ({
          featureId,
          contentHash: expect.any(String),
          outputRole: "result",
        })),
      )
      expect(messages.at(-1)).toMatchObject({ type: "documentExported", bodyCount: 3 })
    },
  )

  it("transfers deduplicated body buffers without detaching retained rebuild state", async () => {
    const { engine, runtime, messages, transfers } = createHarness(null, true)
    engine.bodyRoles = ["result"]
    engine.precisePositions = new Float64Array([132.01, 0, 0])
    await runtime.handle(request("catalog-initial"))
    await runtime.handle(request("catalog-reused"))
    const initial = rebuilt(messages, "catalog-initial")
    const reused = rebuilt(messages, "catalog-reused")
    expect(reused.evaluation.evaluatedFeatureIds).toEqual([])
    expect(reused.evaluation.reusedFeatureIds).toHaveLength(3)
    expect(engine.evaluatedFeatureIds).toHaveLength(3)
    expect(transfers.filter((entry) => entry.length).map((entry) => entry.length)).toEqual([15, 15])
    for (const response of [initial, reused]) {
      for (const { geometry: result } of response.geometry) {
        expect(result.mesh.positions.byteLength).toBe(12)
        expect(result.bodies?.[0]?.mesh.positions.buffer).toBe(result.mesh.positions.buffer)
        expect(result.mesh.precisePositions).toEqual(new Float64Array([132.01, 0, 0]))
        expect(result.bodies?.[0]?.mesh.precisePositions?.buffer).toBe(
          result.mesh.precisePositions?.buffer,
        )
      }
    }
    expect(initial.geometry[0]?.geometry.mesh.positions.buffer).not.toBe(
      reused.geometry[0]?.geometry.mesh.positions.buffer,
    )
    expect(initial.geometry[0]?.geometry.mesh.precisePositions?.buffer).not.toBe(
      reused.geometry[0]?.geometry.mesh.precisePositions?.buffer,
    )
    expect(engine.precisePositions.byteLength).toBe(24)
  })

  it.each(["step", "stl", "3mf"] as const)(
    "exports every named sibling through %s",
    async (format) => {
      const { engine, runtime, messages } = createHarness()
      engine.bodyRoles = ["pattern.instance.0", "pattern.instance.1", "pattern.instance.2"]
      const rebuild = request("catalog-export")
      if (rebuild.type !== "rebuildDocument") throw new Error("Expected rebuild request.")
      await runtime.handle({ ...rebuild, document: { ...rebuild.document, features: [box()] } })
      await runtime.handle({
        protocolVersion: DOCUMENT_PROTOCOL_VERSION,
        requestId: "export-catalog",
        documentId: documentIds.primary,
        revision: 1,
        generation: 1,
        type: "exportDocument",
        format,
      })
      const exported = format === "3mf" ? engine.printMeshExportedFeatures : engine.exportedFeatures
      expect(exported.at(-1)).toEqual(
        engine.bodyRoles.map((outputRole) => ({
          featureId: featureIds.box,
          contentHash: expect.any(String),
          outputRole,
        })),
      )
      expect(messages.at(-1)).toMatchObject({ type: "documentExported", bodyCount: 3 })
      if (format !== "3mf") return
      engine.printMeshOutputRoleOverride = "pattern.instance.0"
      await runtime.handle({
        protocolVersion: DOCUMENT_PROTOCOL_VERSION,
        requestId: "wrong-catalog-role",
        documentId: documentIds.primary,
        revision: 1,
        generation: 1,
        type: "exportDocument",
        format,
      })
      expect(messages.at(-1)).toMatchObject({
        type: "failure",
        diagnostic: { code: "export-failed" },
      })
    },
  )
})

describe("selected terminal export requests", () => {
  it.each(["step", "stl", "3mf"] as const)(
    "exports one exact sibling through %s",
    async (format) => {
      const { engine, runtime, messages } = createHarness()
      engine.bodyRoles = ["body.left", "body.right"]
      const rebuild = request("selected-export-rebuild")
      if (rebuild.type !== "rebuildDocument") throw new Error("Expected rebuild.")
      await runtime.handle({ ...rebuild, document: { ...rebuild.document, features: [box()] } })
      await runtime.handle({
        protocolVersion: DOCUMENT_PROTOCOL_VERSION,
        requestId: "selected-export",
        documentId: documentIds.primary,
        revision: 1,
        generation: 1,
        type: "exportDocument",
        format,
        bodies: [{ featureId: featureIds.box, outputRole: "body.right", name: "Right housing" }],
      })
      const calls = format === "3mf" ? engine.printMeshExportedFeatures : engine.exportedFeatures
      expect(calls.at(-1)).toEqual<unknown>([
        { featureId: featureIds.box, contentHash: expect.any(String), outputRole: "body.right" },
      ])
      expect(messages.at(-1)).toMatchObject({ type: "documentExported", bodyCount: 1 })
    },
  )
  it("rejects a consumed source rather than exporting its still-cached shape", async () => {
    const { engine, runtime, messages } = createHarness()
    await runtime.handle(request("consumed-source-rebuild"))
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "consumed-source-export",
      documentId: documentIds.primary,
      revision: 1,
      generation: 1,
      type: "exportDocument",
      format: "stl",
      bodies: [{ featureId: featureIds.box }],
    })
    expect(messages.at(-1)).toMatchObject({
      type: "failure",
      diagnostic: { code: "export-failed" },
    })
    expect(engine.exportedFeatures).toEqual([])
  })
})
