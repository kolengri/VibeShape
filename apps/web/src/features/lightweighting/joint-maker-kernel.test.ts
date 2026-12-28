import { beforeAll, describe, expect, it } from "bun:test"
import { readFileSync } from "node:fs"
import { createRequire } from "node:module"
import { prepareDesignRecipeReplay } from "@vibeshape/application/design-recipes"
import { featureGeometryRecordSchema } from "@vibeshape/application/feature-rebuild"
import { terminalBodyGeometry } from "@vibeshape/application/model-bodies"
import { DocumentWorkerRuntime } from "@vibeshape/document-worker/runtime"
import { projectDocumentSnapshotV1ToV0 } from "@vibeshape/domain"
import { featureEvaluationRecordSchema } from "@vibeshape/domain/feature-graph"
import { featureIdSchema } from "@vibeshape/domain/identifiers"
import { ReplicadGeometryEngine } from "@vibeshape/geometry-worker/engine"
import { DOCUMENT_PROTOCOL_VERSION, type DocumentWorkerResponse } from "@vibeshape/protocol"
import { structuralOptimizationInputSchema } from "@vibeshape/structural-optimization/contract"
import { vi } from "../../../../../tests/unit/support/bun-test"
import { browserAuthoredUuid } from "../../document/authored-document-session"
import { PRODUCT_MESH_POLICY } from "../../document/document-worker-settings"
import { authoredTreeFixture } from "../../test-support/authored-tree-fixture"
import { templatePreviewDocument } from "../design-recipes/template-preview-scope"
import { initialJoint, type JointMakerInput, jointMakerRecipe } from "./joint-maker"
import { jointStudyFields } from "./joint-maker-study"
import {
  applyLightweightingMaterialPreset,
  type LightweightingSource,
  lightweightingInput,
} from "./lightweighting-model"

const engine = new ReplicadGeometryEngine()
beforeAll(async () => {
  const resolve = createRequire(import.meta.resolve("@vibeshape/geometry-worker/engine")).resolve
  const wasm = readFileSync(resolve("replicad-opencascadejs/src/replicad_single.wasm"))
  vi.stubGlobal("fetch", async () => new Response(Uint8Array.from(wasm)))
  try {
    await engine.initialize()
  } finally {
    vi.unstubAllGlobals()
  }
})

async function connector(input: JointMakerInput): Promise<LightweightingSource> {
  const { authority } = authoredTreeFixture()
  const replay = prepareDesignRecipeReplay(
    jointMakerRecipe(input),
    authority,
    {
      transactionId: browserAuthoredUuid(),
      issuedAt: "2026-12-27T12:00:00Z",
      actor: { type: "user", userId: null },
    },
    browserAuthoredUuid,
  )
  if (!replay.ok) throw new Error(replay.message)
  const projected = projectDocumentSnapshotV1ToV0(replay.model)
  if (!projected.ok) throw new Error(projected.diagnostic.message)
  const document = templatePreviewDocument(projected.snapshot, replay.recipe)
  const documentId = document.id,
    revision = document.revision
  const messages: DocumentWorkerResponse[] = []
  const runtime = new DocumentWorkerRuntime(engine, {
    postMessage: (message) => {
      messages.push(message)
    },
  })
  try {
    await runtime.handle({
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "joint-preview",
      documentId,
      revision,
      generation: 1,
      type: "rebuildDocument",
      document,
      mesh: PRODUCT_MESH_POLICY,
    })
    const rebuilt = messages.find((item) => item.type === "documentRebuilt")
    if (!rebuilt) throw new Error(JSON.stringify(messages))
    expect(rebuilt.evaluation.records.filter((item) => item.status !== "succeeded")).toEqual([])
    const bodies = terminalBodyGeometry({
      features: document.features,
      geometry: rebuilt.geometry.map((record) => featureGeometryRecordSchema.parse(record)),
      evaluation: {
        records: rebuilt.evaluation.records.map((record) =>
          featureEvaluationRecordSchema.parse(record),
        ),
        dirtyFeatureIds: rebuilt.evaluation.dirtyFeatureIds.map((id) => featureIdSchema.parse(id)),
        evaluatedFeatureIds: rebuilt.evaluation.evaluatedFeatureIds.map((id) =>
          featureIdSchema.parse(id),
        ),
        reusedFeatureIds: rebuilt.evaluation.reusedFeatureIds.map((id) =>
          featureIdSchema.parse(id),
        ),
      },
    })
    expect(bodies).toHaveLength(1)
    const body = bodies?.[0]
    if (!body) throw new Error("Missing terminal joint")
    expect(replay.recipe.features.at(-1)?.id).toBe(body.featureId)
    expect(body.shape).toMatchObject({ valid: true, solidCount: 1 })
    return {
      context: { documentId, revision, authorityVersion: 2, historyAfter: null },
      featureId: body.featureId,
      partName: "Joint",
      partId: "joint",
      outputRole: "result",
      contentHash: body.contentHash,
      body,
    }
  } finally {
    engine.disposeDocument(documentId)
    expect(engine.getHealth().ownedShapeCount).toBe(0)
  }
}

describe("Joint Maker", () => {
  it("builds a through-bored solid and binds BESO to the actual grip faces", async () => {
    const source = await connector(initialJoint)
    const { shape, topologyCandidates } = source.body
    expect(shape.bounds.min[0]).toBeCloseTo(-44, 4)
    expect(shape.bounds.max[0]).toBeCloseTo(44, 4)
    const fields = jointStudyFields(source, initialJoint, "Beam", 20)
    if (!fields?.surfaceSelection) throw new Error("Missing study")
    const { supportFaces, loadFaces, preserveFaces } = fields.surfaceSelection
    const surfaceArea = (ids: number[]) =>
      topologyCandidates
        .filter(({ meshFaceId }) => meshFaceId !== undefined && ids.includes(meshFaceId))
        .reduce((sum, f) => sum + f.signature.measure, 0)
    expect(surfaceArea(supportFaces)).toBeCloseTo(Math.PI * 16.5 * 33, 4)
    expect(surfaceArea(loadFaces[0] ?? [])).toBeCloseTo(4 * 16.5 * 33, 4)
    expect(surfaceArea(preserveFaces)).toBeGreaterThan(6000)
    const analysis = structuralOptimizationInputSchema.parse(
      lightweightingInput(source, applyLightweightingMaterialPreset(fields, "pla")),
    )
    expect(analysis.algorithm?.kind).toBe("beso")
    expect(analysis.loadCases[0]?.forceN).toEqual([-0, -0, -20])
    expect(analysis.cellSizeMm).toBe(2.75)
    const wrong = { ...initialJoint, loaded: { ...initialJoint.loaded, clearance: 1 } }
    expect(jointStudyFields(source, wrong, "Beam", 20)).toBeNull()
  })
  it("retains both independent square fits and only the material between them", async () => {
    const joint: JointMakerInput = {
      fixed: {
        ...initialJoint.fixed,
        profile: "square",
        size: 12,
        clearance: 0,
        wall: 4,
        length: 30,
        x: -30,
      },
      loaded: { ...initialJoint.loaded, size: 18, clearance: 1, wall: 5, length: 40, x: 30 },
      width: 14,
      thickness: 12,
    }
    const source = await connector(joint)
    const expected = (20 ** 2 - 12 ** 2) * 30 + (30 ** 2 - 20 ** 2) * 40 + (60 - 10 - 15) * 14 * 12
    expect(source.body.shape.volume).toBeCloseTo(expected, 5)
    const pinned = await connector({
      ...joint,
      fixed: { ...joint.fixed, pin: 3 },
      loaded: { ...joint.loaded, pin: 4 },
    })
    expect(pinned.body.shape.volume).toBeCloseTo(
      expected - Math.PI * (1.5 ** 2 * 8 + 2 ** 2 * 10),
      5,
    )
  })
  it("keeps the studies attached on skewed round grips with transverse pins", async () => {
    const input: JointMakerInput = {
      fixed: { ...initialJoint.fixed, pin: 3, x: -45, y: -4, z: 6, rx: 24, ry: 13, rz: 10 },
      loaded: {
        ...initialJoint.loaded,
        profile: "round",
        pin: 4,
        x: 40,
        y: 9,
        z: 12,
        rx: -65,
        ry: 10,
        rz: 5,
      },
      width: 18,
      thickness: 12,
    }
    const source = await connector(input)
    expect(source.body.shape.volume).toBeGreaterThan(2 * 14_000)
    const study = jointStudyFields(source, input, "Beam", 15)
    expect(study?.surfaceSelection?.supportFaces).toHaveLength(1)
    expect(study?.surfaceSelection?.loadFaces[0]).toHaveLength(1)
  })
  it("rejects collisions, inaccessible pins and malformed dimensions before preview", () => {
    for (const fixed of [
      { wall: 0 },
      { pin: 16 },
      { pin: 3, rz: 90 },
      { size: Number.NaN },
      { rx: 361 },
      { ry: 90 },
      { x: 21 },
      { clearance: -1 },
    ])
      expect(() =>
        jointMakerRecipe({ ...initialJoint, fixed: { ...initialJoint.fixed, ...fixed } }),
      ).toThrow()
  })
})
