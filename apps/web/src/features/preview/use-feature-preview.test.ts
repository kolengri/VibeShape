import "../../../../../tests/unit/support/dom"
import { afterEach, describe, expect, it, mock } from "bun:test"
import type { FeatureRecord } from "@vibeshape/domain"
import type { DocumentWorkerResponse } from "@vibeshape/protocol"
import { vi } from "../../../../../tests/unit/support/bun-test"

const createSession = (() => vi.fn())()
mock.module("@vibeshape/document-worker/session", () => ({
  createDocumentWorkerSession: createSession,
}))

const { act, cleanup, renderHook } = await import("@testing-library/react")
const {
  booleanFeatureTypeV2,
  boxFeatureType,
  chamferFeatureType,
  coneFeatureType,
  createAngleQuantity,
  createLengthQuantity,
  createScalarQuantity,
  datumPlaneFeatureType,
  documentIdSchema,
  documentSnapshotSchema,
  featureIdSchema,
  featureRecordSchema,
  filletFeatureType,
  holeFeatureTypeV2,
  pyramidFeatureType,
  sphereFeatureType,
  torusFeatureType,
} = await import("@vibeshape/domain")
const { DOCUMENT_PROTOCOL_VERSION } = await import("@vibeshape/protocol")
const { scaleFeatureType } = await import("@vibeshape/domain/part-design-scale")
const { placementFeatureType } = await import("@vibeshape/domain/part-design-placement")
const { mirrorFeatureTypeV2 } = await import("@vibeshape/domain/part-design-mirror")
const { draftFeatureType } = await import("@vibeshape/domain/part-design-draft")
const { shellFeatureTypeV2 } = await import("@vibeshape/domain/part-design-shell")
const {
  createFeaturePreviewDocument,
  createFeaturePreviewMeshes,
  featurePreviewKind,
  useFeaturePreview,
} = await import("./use-feature-preview")

afterEach(() => {
  cleanup()
  createSession.mockReset()
  vi.useRealTimers()
})

const documentId = documentIdSchema.parse("0195b5ac-b213-7f2c-9c33-67a36a7f2101")
const previewDocumentId = documentIdSchema.parse("0195b5ac-b213-7f2c-9c33-67a36a7f2102")
const baseId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3101")
const independentId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3102")
const candidateId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3103")
const datumId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3104")
const holeId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3105")

function feature(id: typeof baseId, dependencies: readonly (typeof baseId)[] = []) {
  return featureRecordSchema.parse({
    schemaVersion: 0,
    id,
    type: {
      moduleId: "org.vibeshape.core.part-design",
      moduleVersion: "0.1.0",
      typeId: "org.vibeshape.feature.part-design.box",
      schemaVersion: 1,
    },
    parameters: {},
    dependencies,
    references: [],
    suppressed: false,
  })
}

const snapshot = documentSnapshotSchema.parse({
  schemaVersion: 0,
  id: documentId,
  revision: 4,
  name: "Preview test",
  displayUnits: { length: "mm", angle: "deg" },
  variables: [],
  sketches: [],
  features: [feature(baseId), feature(independentId)],
  createdAt: "2026-08-16T00:00:00.000Z",
  updatedAt: "2026-08-16T00:00:00.000Z",
})

const mesh = {
  positions: new Float32Array([0, 0, 0, 1, 0, 0, 0, 1, 0]),
  normals: new Float32Array([0, 0, 1, 0, 0, 1, 0, 0, 1]),
  indices: new Uint32Array([0, 1, 2]),
  triangleFaceIds: new Uint32Array([1]),
}

function hash(label: string) {
  const discriminator = label
    .split("")
    .reduce((total, character) => total + character.charCodeAt(0), 0)
    .toString(16)
  return `${discriminator}${"a".repeat(64)}`.slice(0, 64)
}

function rebuiltResponse(
  geometry: readonly { featureId: string; contentHash: string; geometry: { mesh: typeof mesh } }[],
): Extract<DocumentWorkerResponse, { type: "documentRebuilt" }> {
  return {
    type: "documentRebuilt",
    protocolVersion: DOCUMENT_PROTOCOL_VERSION,
    requestId: previewDocumentId,
    documentId: documentId,
    revision: 4,
    generation: 1,
    evaluation: {
      records: geometry.map(({ featureId, contentHash }) => ({
        featureId: featureId as typeof baseId,
        status: "succeeded" as const,
        contentHash: contentHash as `${string}`,
      })),
      dirtyFeatureIds: [],
      evaluatedFeatureIds: geometry.map(({ featureId }) => featureId as typeof baseId),
      reusedFeatureIds: [],
    },
    geometry: geometry.map((record) => ({
      featureId: record.featureId,
      contentHash: record.contentHash,
      meshPolicy: { chordTolerance: 0.01, angularTolerance: 0.1 },
      geometry: {
        ...record.geometry,
        shape: {
          valid: true,
          volume: 1,
          surfaceArea: 1,
          bounds: { min: [0, 0, 0], max: [1, 1, 1] },
          faceCount: 1,
          edgeCount: 3,
          solidCount: 1,
        },
        topologyCandidates: [],
      },
    })) as never,
    sketches: [],
    modelReferenceEvidence: [],
  }
}

function draftCandidate() {
  return featureRecordSchema.parse({
    ...feature(candidateId, [baseId]),
    type: draftFeatureType.type,
    parameters: {
      targetBody: { schemaVersion: 0, featureId: baseId, outputRole: "result" },
      faces: [
        {
          schemaVersion: 1,
          featureId: baseId,
          outputRole: "result",
          kind: "face",
          lineageToken: "face-1",
          signature: {
            kind: "face",
            geometryClass: "PLANE",
            measure: 200,
            centroid: [1, 0, 5],
            bounds: { min: [0, 0, 0], max: [20, 0, 10] },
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
  })
}

describe("provisional transform meshes", () => {
  const targetBody = { schemaVersion: 0, featureId: baseId, outputRole: "split.positive" }
  function transform(type: FeatureRecord["type"], parameters: Record<string, unknown>) {
    return featureRecordSchema.parse({
      ...feature(candidateId, [baseId]),
      type,
      parameters: { targetBody, ...parameters },
    })
  }
  function scale(factor: number) {
    return transform(scaleFeatureType.type, {
      factor: createScalarQuantity(factor),
      center: { kind: "bounding-box-center" },
    })
  }
  function committed() {
    const response = rebuiltResponse([
      { featureId: baseId, contentHash: hash("base"), geometry: { mesh } },
      { featureId: independentId, contentHash: hash("other"), geometry: { mesh } },
    ])
    const record = response.geometry[0]
    if (!record) throw new Error("Missing test source.")
    const body = { shape: record.geometry.shape, mesh, topologyCandidates: [] }
    record.geometry.bodies = [
      { ...body, outputRole: "split.negative" },
      { ...body, outputRole: "split.positive" },
    ]
    record.geometry.shape = { ...body.shape, solidCount: 2 }
    return response
  }
  function preview(candidate: FeatureRecord, response = committed(), source = snapshot) {
    const rebuild = vi.fn().mockRejectedValue(new Error("kernel rejected the draft"))
    createSession.mockReturnValue({ rebuild, terminate: vi.fn() })
    const hook = renderHook(
      ({ value }: { value: FeatureRecord | null }) =>
        useFeaturePreview(source, value, response.geometry, true, response),
      { initialProps: { value: candidate as FeatureRecord | null } },
    )
    return { ...hook, rebuild }
  }
  afterEach(() => vi.useRealTimers())
  it("shows only the scaled role immediately and requires a fresh exact acknowledgement", async () => {
    vi.useFakeTimers()
    const { result, rebuild, rerender } = preview(scale(2))
    expect(createSession).toHaveBeenLastCalledWith(
      expect.any(String),
      expect.objectContaining({ prewarmKernel: true }),
    )
    expect(result.current.status).toBe("loading")
    expect(result.current.retained).toBe(true)
    expect(result.current.meshes.map((m) => [m.featureId, m.outputRole])).toEqual([
      [baseId, "split.negative"],
      [candidateId, "result"],
      [independentId, undefined],
    ])
    expect(result.current.candidateMesh?.positions).toEqual(
      new Float32Array([-0.5, -0.5, -0.5, 1.5, -0.5, -0.5, -0.5, 1.5, -0.5]),
    )
    expect(mesh.positions[0]).toBe(0)
    const unaffected = result.current.meshes[0]
    rerender({ value: scale(3) })
    expect(result.current.meshes[0]).toBe(unaffected)
    expect(result.current.candidateMesh?.positions[0]).toBe(-1)
    expect(rebuild).not.toHaveBeenCalled()
    await act(() => vi.advanceTimersByTimeAsync(180))
    expect(rebuild).toHaveBeenCalledTimes(1)
    expect(result.current.status).toBe("error")
    expect(result.current.meshes).toEqual([])
    rerender({ value: scale(4) })
    rerender({ value: null })
    await act(() => vi.advanceTimersByTimeAsync(180))
    expect(rebuild).toHaveBeenCalledTimes(1)
    expect(result.current.status).toBe("idle")
  })
  it("coalesces tiny single-body changes before requesting the latest exact scale", async () => {
    vi.useFakeTimers()
    const response = committed()
    const single = { ...snapshot, features: snapshot.features.slice(0, 1) }
    response.evaluation.records = response.evaluation.records.slice(0, 1)
    response.evaluation.evaluatedFeatureIds = [baseId]
    response.geometry = response.geometry.slice(0, 1)
    const geometry = response.geometry[0]?.geometry
    const body = geometry?.bodies?.[1]
    if (!geometry || !body) throw new Error("Expected source body")
    geometry.bodies = [body]
    geometry.shape = body.shape
    const { rebuild, rerender, result } = preview(scale(1.2), response, single)
    expect(result.current.meshes).toHaveLength(1)
    await act(() => vi.advanceTimersByTimeAsync(40))
    rerender({ value: scale(1.5) })
    await act(() => vi.advanceTimersByTimeAsync(59))
    expect(rebuild).not.toHaveBeenCalled()
    await act(() => vi.advanceTimersByTimeAsync(1))
    expect(rebuild).toHaveBeenCalledTimes(1)
    expect(rebuild.mock.calls[0]?.[0].document.features.at(-1)?.parameters.factor).toEqual(
      createScalarQuantity(1.5),
    )
    expect(result.current.status).toBe("error")
  })

  it("rotates normals independently of world translation", () => {
    const draft = transform(placementFeatureType.type, {
      translation: {
        x: createLengthQuantity(2),
        y: createLengthQuantity(3),
        z: createLengthQuantity(4),
      },
      rotation: {
        x: createAngleQuantity(Math.PI / 2, "rad"),
        y: createAngleQuantity(0, "rad"),
        z: createAngleQuantity(0, "rad"),
      },
    })
    const { result } = preview(draft)
    expect(result.current.candidateMesh?.positions).toEqual(
      new Float32Array([2, 3, 4, 3, 3, 4, 2, 3, 5]),
    )
    expect(result.current.candidateMesh?.normals[1]).toBeCloseTo(-1)
    expect(mesh.normals[1]).toBe(0)
  })
  it("mirrors an offset copy with reversed winding and leaves the original selectable body intact", () => {
    const { result } = preview(
      transform(mirrorFeatureTypeV2.type, {
        plane: "XY",
        offset: createLengthQuantity(4),
        preserveSource: true,
      }),
    )
    expect(result.current.meshes).toHaveLength(4)
    expect(result.current.candidateMesh?.positions[2]).toBe(8)
    expect(result.current.candidateMesh?.normals[2]).toBe(-1)
    expect(result.current.candidateMesh?.indices).toEqual(new Uint32Array([1, 0, 2]))
    expect(mesh.indices).toEqual(new Uint32Array([0, 1, 2]))
  })
  it("never substitutes a sibling, aggregate or stale revision for a missing target", () => {
    const response = committed()
    const missing = transform(scaleFeatureType.type, {
      targetBody: { ...targetBody, outputRole: "result" },
      factor: createScalarQuantity(2),
      center: { kind: "origin" },
    })
    expect(preview(missing, response).result.current.meshes).toEqual([])
    expect(preview(scale(2), { ...response, revision: 3 }).result.current.meshes).toEqual([])
  })
})

describe("feature preview worker lifetime", () => {
  it.each([
    ["Fillet", filletFeatureType.type, "radius", {}],
    ["Chamfer", chamferFeatureType.type, "distance", {}],
    [
      "Shell",
      shellFeatureTypeV2.type,
      "thickness",
      {
        targetBody: { schemaVersion: 0, featureId: baseId, outputRole: "result" },
        direction: "inward",
        sourceContentHash: hash("base"),
        openings: [],
      },
    ],
  ] as const)(
    "starts %s immediately and coalesces updates without accepting a stale reply",
    async (_label, type, field, parameters) => {
      vi.useFakeTimers()
      const response = rebuiltResponse([
        { featureId: candidateId, contentHash: hash("candidate"), geometry: { mesh } },
      ])
      const initial = Promise.withResolvers<DocumentWorkerResponse>()
      const latest = Promise.withResolvers<DocumentWorkerResponse>()
      const rebuild = vi
        .fn()
        .mockReturnValueOnce(initial.promise)
        .mockReturnValueOnce(latest.promise)
      const terminate = vi.fn()
      createSession.mockReturnValue({ rebuild, terminate })
      const geometry = [] as const
      const { result, rerender, unmount } = renderHook(
        ({ value }) => {
          const candidate = featureRecordSchema.parse({
            ...feature(candidateId, [baseId]),
            type,
            parameters: { ...parameters, [field]: createLengthQuantity(value) },
          })
          return useFeaturePreview(snapshot, candidate, geometry)
        },
        { initialProps: { value: 1 } },
      )

      expect(result.current.status).toBe("loading")
      expect(rebuild).toHaveBeenCalledTimes(1)
      expect(createSession).toHaveBeenCalledWith(
        expect.any(String),
        expect.objectContaining({ prewarmKernel: true }),
      )
      rerender({ value: 2 })
      rerender({ value: 3 })
      await act(() => vi.advanceTimersByTimeAsync(179))
      expect(rebuild).toHaveBeenCalledTimes(1)
      await act(async () => initial.resolve(response))
      expect(result.current.status).toBe("loading")
      await act(() => vi.advanceTimersByTimeAsync(1))
      expect(rebuild).toHaveBeenCalledTimes(2)
      expect(rebuild.mock.calls[1]?.[0].document.features.at(-1)?.parameters[field]).toEqual(
        createLengthQuantity(3),
      )
      await act(async () => latest.resolve(response))
      expect(result.current.status).toBe("ready")

      rerender({ value: 4 })
      expect(result.current.status).toBe("loading")
      unmount()
      await act(() => vi.advanceTimersByTimeAsync(180))
      expect(createSession).toHaveBeenCalledTimes(1)
      expect(rebuild).toHaveBeenCalledTimes(2)
      expect(terminate).toHaveBeenCalledTimes(1)
    },
  )

  it("retains the last exact Placement pose while rebuilding and clears it when the draft is invalidated", async () => {
    const response = rebuiltResponse([
      { featureId: baseId, contentHash: hash("base"), geometry: { mesh } },
      { featureId: independentId, contentHash: hash("independent"), geometry: { mesh } },
      { featureId: candidateId, contentHash: hash("moved"), geometry: { mesh } },
    ])
    let complete: ((value: DocumentWorkerResponse) => void) | undefined
    const session = {
      rebuild: vi
        .fn()
        .mockResolvedValueOnce(response)
        .mockImplementation(
          () =>
            new Promise<DocumentWorkerResponse>((resolve) => {
              complete = resolve
            }),
        ),
      terminate: vi.fn(),
    }
    createSession.mockReturnValue(session)
    const geometry: readonly { featureId: string; contentHash: string }[] = []
    const candidate = feature(candidateId)
    const { result, rerender } = renderHook(
      ({ value }: { value: FeatureRecord | null }) =>
        useFeaturePreview(snapshot, value, geometry, true, null, true),
      { initialProps: { value: candidate as FeatureRecord | null } },
    )
    await act(async () => {})
    expect(result.current.status).toBe("ready")
    const lastPose = result.current.meshes
    expect(lastPose).toHaveLength(3)
    rerender({ value: { ...candidate, parameters: { translationX: 20 } } })
    expect(result.current.status).toBe("loading")
    expect(result.current.meshes).toBe(lastPose)
    expect(result.current.retained).toBe(true)
    rerender({ value: null })
    expect(result.current.status).toBe("idle")
    expect(result.current.meshes).toHaveLength(0)
    await act(async () => complete?.(response))
    expect(result.current.status).toBe("idle")
  })
  it("does not start kernel workers while untouched History forms debounce between items", () => {
    const response = rebuiltResponse([
      { featureId: baseId, contentHash: hash("base"), geometry: { mesh } },
      { featureId: independentId, contentHash: hash("independent"), geometry: { mesh } },
    ])
    const { rerender } = renderHook(
      ({ candidate }: { candidate: FeatureRecord | null }) =>
        useFeaturePreview(snapshot, candidate, response.geometry, true, response),
      { initialProps: { candidate: null as FeatureRecord | null } },
    )
    for (let index = 0; index < 20; index += 1) {
      rerender({ candidate: snapshot.features[index % 2]! })
      rerender({ candidate: null })
    }
    expect(createSession).not.toHaveBeenCalled()
  })
  it("does not retain geometry from another feature or committed revision", async () => {
    const response = rebuiltResponse([
      { featureId: baseId, contentHash: hash("base"), geometry: { mesh } },
      { featureId: independentId, contentHash: hash("independent"), geometry: { mesh } },
      { featureId: candidateId, contentHash: hash("moved"), geometry: { mesh } },
    ])
    createSession.mockReturnValue({
      rebuild: vi
        .fn()
        .mockResolvedValueOnce(response)
        .mockImplementation(() => new Promise(() => {})),
      terminate: vi.fn(),
    })
    const geometry: readonly { featureId: string; contentHash: string }[] = []
    const candidate = feature(candidateId)
    const { result, rerender } = renderHook(
      ({ source, value }) => useFeaturePreview(source, value, geometry, true, null, true),
      { initialProps: { source: snapshot, value: candidate } },
    )
    await act(async () => {})
    expect(result.current.meshes).toHaveLength(3)
    rerender({ source: snapshot, value: feature(datumId) })
    expect(result.current.status).toBe("loading")
    expect(result.current.meshes).toHaveLength(0)
    expect(result.current.retained).toBeUndefined()
    rerender({ source: { ...snapshot, revision: snapshot.revision + 1 }, value: candidate })
    expect(result.current.meshes).toHaveLength(0)
    expect(result.current.retained).toBeUndefined()
  })
  it("uses correlated committed geometry for untouched History edits and rebuilds actual changes", () => {
    const response = rebuiltResponse([
      { featureId: baseId, contentHash: hash("base"), geometry: { mesh } },
      { featureId: independentId, contentHash: hash("independent"), geometry: { mesh } },
    ])
    const session = {
      rebuild: vi.fn(() => new Promise<DocumentWorkerResponse>(() => {})),
      terminate: vi.fn(),
    }
    createSession.mockReturnValue(session)
    const original = snapshot.features[0]!
    const { result, rerender } = renderHook(
      ({ candidate }) => useFeaturePreview(snapshot, candidate, response.geometry, true, response),
      { initialProps: { candidate: original } },
    )
    expect(result.current.status).toBe("ready")
    expect(result.current.meshes).toHaveLength(2)
    expect(result.current.candidateMesh?.positions).toBe(mesh.positions)
    expect(createSession).not.toHaveBeenCalled()
    rerender({ candidate: { ...original } })
    expect(createSession).not.toHaveBeenCalled()
    rerender({ candidate: { ...original, parameters: { width: 20 } } })
    expect(session.rebuild).toHaveBeenCalledTimes(1)
    expect(result.current.status).toBe("loading")
  })
  it("does not reuse stale committed evidence for an untouched edit", () => {
    const response = {
      ...rebuiltResponse([{ featureId: baseId, contentHash: hash("base"), geometry: { mesh } }]),
      revision: snapshot.revision - 1,
    }
    const session = {
      rebuild: vi.fn(() => new Promise<DocumentWorkerResponse>(() => {})),
      terminate: vi.fn(),
    }
    createSession.mockReturnValue(session)
    const { result } = renderHook(() =>
      useFeaturePreview(snapshot, snapshot.features[0]!, response.geometry, true, response),
    )
    expect(result.current.status).toBe("loading")
    expect(session.rebuild).toHaveBeenCalledTimes(1)
  })

  it("keeps the worker through debounce invalidation and terminates it when the tool closes", async () => {
    const rejectFirst = vi.fn<(error: Error) => void>()
    const firstWork = new Promise<never>((_, reject) => rejectFirst.mockImplementation(reject))
    const firstSession = { rebuild: vi.fn(() => firstWork), terminate: vi.fn() }
    const rejectSecond = vi.fn<(error: Error) => void>()
    const secondWork = new Promise<never>((_, reject) => rejectSecond.mockImplementation(reject))
    const secondSession = { rebuild: vi.fn(() => secondWork), terminate: vi.fn() }
    createSession.mockReturnValueOnce(firstSession).mockReturnValueOnce(secondSession)
    const candidate = feature(candidateId)
    const committedGeometry: readonly { featureId: string; contentHash: string }[] = []
    const initialProps: { active: boolean; candidate: FeatureRecord | null } = {
      active: false,
      candidate: null,
    }
    const { result, rerender, unmount } = renderHook(
      ({ active, candidate }: { active: boolean; candidate: FeatureRecord | null }) =>
        useFeaturePreview(snapshot, candidate, committedGeometry, active),
      { initialProps },
    )

    expect(createSession).not.toHaveBeenCalled()
    rerender({ active: true, candidate })
    expect(firstSession.rebuild).toHaveBeenCalledTimes(1)
    rerender({ active: true, candidate: null })
    expect(firstSession.terminate).not.toHaveBeenCalled()
    expect(result.current.status).toBe("idle")
    rerender({ active: true, candidate })
    expect(createSession).toHaveBeenCalledTimes(1)
    expect(firstSession.rebuild).toHaveBeenCalledTimes(1)
    rerender({ active: false, candidate: null })
    expect(firstSession.terminate).toHaveBeenCalledTimes(1)
    rerender({ active: true, candidate })
    expect(secondSession.rebuild).toHaveBeenCalledTimes(1)
    await act(async () => rejectFirst(new Error("The previous worker was terminated.")))
    expect(result.current.status).toBe("loading")
    expect(firstSession.rebuild).toHaveBeenCalledTimes(1)

    unmount()
    expect(secondSession.terminate).toHaveBeenCalledTimes(1)
    await act(async () => rejectSecond(new Error("The preview was unmounted.")))
  })

  it("preserves validated candidate diagnostic evidence without leaking unrelated failures", async () => {
    const candidate = feature(candidateId)
    const diagnostic = {
      code: "org.vibeshape.feature.sketch-profile-missing",
      values: { reason: "no-matching-region", message: "Original exact kernel context" },
    }
    const session = {
      rebuild: vi.fn(async ({ document }: { document: typeof snapshot }) => ({
        ...rebuiltResponse([]),
        documentId: document.id,
        revision: document.revision,
        evaluation: {
          records: document.features.map(({ id }) => ({
            featureId: id,
            status: "failed" as const,
            diagnostics: [
              id === candidateId ? diagnostic : { code: "org.vibeshape.test.other", values: {} },
            ],
          })),
          dirtyFeatureIds: [],
          evaluatedFeatureIds: [],
          reusedFeatureIds: [],
        },
      })),
      terminate: vi.fn(),
    }
    createSession.mockReturnValue(session)
    const committedGeometry: readonly { featureId: string; contentHash: string }[] = []
    const { result } = renderHook(() => useFeaturePreview(snapshot, candidate, committedGeometry))
    await act(async () => {})
    expect(result.current.status).toBe("error")
    expect(result.current.diagnostics).toEqual([
      {
        entity: { kind: "feature", id: candidateId },
        ...diagnostic,
        action: "inspect-feature",
      },
    ])
  })

  it("does not attach evidence from an invalid worker response", async () => {
    createSession.mockReturnValue({
      rebuild: vi.fn(async () => rebuiltResponse([])),
      terminate: vi.fn(),
    })
    const committedGeometry: readonly { featureId: string; contentHash: string }[] = []
    const candidate = feature(candidateId)
    const { result } = renderHook(() => useFeaturePreview(snapshot, candidate, committedGeometry))
    await act(async () => {})
    expect(result.current.status).toBe("error")
    expect(result.current.diagnostics).toBeUndefined()
  })

  it("forwards the exact Draft face diagnostic", async () => {
    const message = "Draft cannot tilt selected face 1 or a face tangent to it."
    const candidate = draftCandidate()
    createSession.mockReturnValue({
      rebuild: vi.fn(async ({ document }: { document: typeof snapshot }) => ({
        ...rebuiltResponse([]),
        documentId: document.id,
        revision: document.revision,
        evaluation: {
          records: document.features.map(({ id }) => ({
            featureId: id,
            status: "failed" as const,
            diagnostics: [
              {
                code: "org.vibeshape.feature.geometry-failed",
                values: { reason: "invalid-feature-geometry", message },
              },
            ],
          })),
          dirtyFeatureIds: [],
          evaluatedFeatureIds: [],
          reusedFeatureIds: [],
        },
      })),
      terminate: vi.fn(),
    })
    const committedGeometry = [] as const
    const { result } = renderHook(() => useFeaturePreview(snapshot, candidate, committedGeometry))
    await act(async () => {})
    expect(result.current.status).toBe("error")
    expect(result.current.diagnostic).toBe(message)
  })

  it.each(["no worker message", "a rejected rebuild"] as const)(
    "keeps the localized Draft advice when the preview fails with %s",
    async (failure) => {
      const candidate = draftCandidate()
      createSession.mockReturnValue({
        rebuild: vi.fn(async ({ document }: { document: typeof snapshot }) => {
          if (failure === "a rejected rebuild") throw new Error("Document worker terminated.")
          return {
            ...rebuiltResponse([]),
            documentId: document.id,
            revision: document.revision,
            evaluation: {
              records: document.features.map(({ id }) => ({
                featureId: id,
                status: "failed" as const,
                diagnostics: [
                  {
                    code: "org.vibeshape.feature.geometry-failed",
                    values: { reason: "invalid-feature-geometry" },
                  },
                ],
              })),
              dirtyFeatureIds: [],
              evaluatedFeatureIds: [],
              reusedFeatureIds: [],
            },
          }
        }),
        terminate: vi.fn(),
      })
      const committedGeometry = [] as const
      const { result } = renderHook(() => useFeaturePreview(snapshot, candidate, committedGeometry))
      await act(async () => {})
      expect(result.current.status).toBe("error")
      expect(result.current.diagnostic).toBeUndefined()
    },
  )

  it("forwards the exact fillet diagnostic without changing the requested radius", async () => {
    const message =
      "Fillet failed at radius 40 mm. Radius 5 mm built a valid single solid; this is not a maximum."
    const candidate = featureRecordSchema.parse({
      ...feature(candidateId, [baseId]),
      type: filletFeatureType.type,
      parameters: { radius: createLengthQuantity(40) },
    })
    createSession.mockReturnValue({
      rebuild: vi.fn(async ({ document }: { document: typeof snapshot }) => ({
        ...rebuiltResponse([]),
        documentId: document.id,
        revision: document.revision,
        evaluation: {
          records: document.features.map(({ id }) => ({
            featureId: id,
            status: "failed" as const,
            diagnostics: [
              {
                code: "org.vibeshape.feature.geometry-failed",
                values: { reason: "invalid-feature-geometry", message },
              },
            ],
          })),
          dirtyFeatureIds: [],
          evaluatedFeatureIds: [],
          reusedFeatureIds: [],
        },
      })),
      terminate: vi.fn(),
    })
    const committedGeometry = [] as const
    const { result } = renderHook(() => useFeaturePreview(snapshot, candidate, committedGeometry))
    await act(async () => {})
    expect(result.current.status).toBe("error")
    expect(result.current.diagnostic).toBe(message)
    expect(candidate.parameters.radius).toEqual(createLengthQuantity(40))
  })

  describe.each([
    ["Loft v3", "loft", 3],
    ["Fillet V3", "fillet", 3],
    ["Draft", "draft", 1],
    ["Scale", "scale", 1],
    ["Thicken", "thicken", 1],
    ["Press Pull v2", "press-pull", 2],
  ] as const)("%s preview diagnostics", (_label, name, schemaVersion) => {
    const candidate = featureRecordSchema.parse({
      ...feature(candidateId, [baseId]),
      type: {
        moduleId: "org.vibeshape.core.part-design",
        moduleVersion: "0.1.0",
        typeId: `org.vibeshape.feature.part-design.${name}`,
        schemaVersion,
      },
    })

    async function previewFailure(values: Readonly<Record<string, string>>) {
      createSession.mockReturnValue({
        rebuild: vi.fn(async ({ document }: { document: typeof snapshot }) => ({
          ...rebuiltResponse([]),
          documentId: document.id,
          revision: document.revision,
          evaluation: {
            records: document.features.map(({ id }) => ({
              featureId: id,
              status: "failed" as const,
              diagnostics: [{ code: "org.vibeshape.feature.geometry-failed", values }],
            })),
            dirtyFeatureIds: [],
            evaluatedFeatureIds: [],
            reusedFeatureIds: [],
          },
        })),
        terminate: vi.fn(),
      })
      const committedGeometry = [] as const
      const { result } = renderHook(() => useFeaturePreview(snapshot, candidate, committedGeometry))
      await act(async () => {})
      expect(result.current.status).toBe("error")
      return result.current.diagnostic
    }

    it("keeps the localized advice when the worker forwards no typed message", async () => {
      expect(await previewFailure({ reason: "invalid-feature-geometry" })).toBeUndefined()
    })

    it("shows a forwarded typed kernel message", async () => {
      const message = "Selected face 1 cannot be moved; adjust the distance."
      expect(await previewFailure({ reason: "invalid-feature-geometry", message })).toBe(message)
    })
  })

  it("keeps only the latest pending rebuild while the kernel evaluates a previous candidate", async () => {
    let complete!: (response: DocumentWorkerResponse) => void
    const response = rebuiltResponse([
      { featureId: candidateId, contentHash: hash("candidate"), geometry: { mesh } },
    ])
    const session = {
      rebuild: vi
        .fn()
        .mockImplementationOnce(
          () =>
            new Promise<DocumentWorkerResponse>((resolve) => {
              complete = resolve
            }),
        )
        .mockResolvedValue(response),
      terminate: vi.fn(),
    }
    createSession.mockReturnValue(session)
    const geometry: readonly { featureId: string; contentHash: string }[] = []
    const candidate = feature(candidateId)
    const { result, rerender } = renderHook(
      ({ width }) =>
        useFeaturePreview(snapshot, { ...candidate, parameters: { width } }, geometry, true),
      { initialProps: { width: 10 } },
    )
    rerender({ width: 20 })
    rerender({ width: 30 })
    rerender({ width: 40 })
    expect(session.rebuild).toHaveBeenCalledTimes(1)
    await act(async () => complete(response))
    expect(session.rebuild).toHaveBeenCalledTimes(2)
    expect(session.rebuild.mock.calls[1]?.[0].document.features.at(-1).parameters).toEqual({
      width: 40,
    })
    expect(result.current.status).toBe("ready")
  })
})

describe("feature preview composition", () => {
  it("classifies exact-body Subtract as a feature preview", () => {
    const candidate = featureRecordSchema.parse({
      ...feature(candidateId, [baseId]),
      type: booleanFeatureTypeV2.type,
      parameters: {
        operation: "subtract",
        targetBody: { featureId: baseId, outputRole: "pattern.instance.0" },
        toolBody: { featureId: baseId, outputRole: "pattern.instance.1" },
      },
    })

    expect(featurePreviewKind(candidate)).toBe("subtract")
  })

  it("classifies structurally parsed primitive feature types as primitive previews", () => {
    const candidate = featureRecordSchema.parse({
      schemaVersion: 0,
      id: candidateId,
      type: { ...boxFeatureType.type },
      parameters: {
        width: createLengthQuantity(20),
        depth: createLengthQuantity(20),
        height: createLengthQuantity(20),
        centered: false,
        origin: {
          x: createLengthQuantity(0),
          y: createLengthQuantity(0),
          z: createLengthQuantity(0),
        },
      },
      dependencies: [],
      references: [],
      suppressed: false,
    })

    expect(featurePreviewKind(candidate)).toBe("primitive")
  })

  it.each([
    sphereFeatureType.type,
    coneFeatureType.type,
    pyramidFeatureType.type,
    torusFeatureType.type,
  ])("classifies $typeId as a primitive preview", (type) => {
    expect(featurePreviewKind(featureRecordSchema.parse({ ...feature(candidateId), type }))).toBe(
      "primitive",
    )
  })

  it("creates a disposable document without mutating the committed snapshot", () => {
    const candidate = feature(candidateId, [baseId])
    const preview = createFeaturePreviewDocument(snapshot, candidate, previewDocumentId)

    expect(preview.id).toBe(previewDocumentId)
    expect(preview.features.map(({ id }) => id)).toEqual([baseId, independentId, candidateId])
    expect(snapshot.id).toBe(documentId)
    expect(snapshot.features.map(({ id }) => id)).toEqual([baseId, independentId])
  })

  it("replaces an edited feature identity instead of appending a duplicate", () => {
    const edited = feature(baseId)
    const preview = createFeaturePreviewDocument(snapshot, edited, previewDocumentId)

    expect(preview.features).toHaveLength(2)
    expect(preview.features[0]?.id).toBe(baseId)
  })

  it("marks only changed terminal geometry as preview", () => {
    const document = createFeaturePreviewDocument(
      snapshot,
      feature(candidateId, [baseId]),
      previewDocumentId,
    )
    const meshes = createFeaturePreviewMeshes(
      document,
      rebuiltResponse([
        { featureId: baseId, contentHash: hash("base"), geometry: { mesh } },
        { featureId: independentId, contentHash: hash("independent"), geometry: { mesh } },
        { featureId: candidateId, contentHash: hash("candidate"), geometry: { mesh } },
      ]),
      [
        { featureId: baseId, contentHash: hash("base") },
        { featureId: independentId, contentHash: hash("independent") },
      ],
    )

    expect(meshes.map(({ appearance, featureId }) => ({ appearance, featureId }))).toEqual([
      { featureId: independentId, appearance: "model" },
      { featureId: candidateId, appearance: "preview" },
    ])
  })

  it("retains changed datum geometry as a selectable translucent reference preview", () => {
    const datum = featureRecordSchema.parse({
      schemaVersion: 0,
      id: datumId,
      type: datumPlaneFeatureType.type,
      parameters: {
        mode: "offset",
        support: { kind: "origin-plane", plane: "xy" },
        offset: createLengthQuantity(12),
      },
      dependencies: [],
      references: [],
      suppressed: false,
    })
    const document = createFeaturePreviewDocument(snapshot, datum, previewDocumentId)
    const meshes = createFeaturePreviewMeshes(
      document,
      rebuiltResponse([
        { featureId: baseId, contentHash: hash("base"), geometry: { mesh } },
        { featureId: independentId, contentHash: hash("independent"), geometry: { mesh } },
        { featureId: datumId, contentHash: hash("datum"), geometry: { mesh } },
      ]),
      [
        { featureId: baseId, contentHash: hash("base") },
        { featureId: independentId, contentHash: hash("independent") },
      ],
    )

    expect(meshes.map(({ appearance, featureId }) => ({ appearance, featureId }))).toEqual([
      { featureId: baseId, appearance: "model" },
      { featureId: independentId, appearance: "model" },
      { featureId: datumId, appearance: "datum" },
    ])
  })

  it("preserves every terminal body role when projecting preview meshes", () => {
    const baseDocument = createFeaturePreviewDocument(snapshot, feature(baseId), previewDocumentId)
    const response = rebuiltResponse([
      { featureId: baseId, contentHash: hash("base"), geometry: { mesh } },
      { featureId: independentId, contentHash: hash("independent"), geometry: { mesh } },
    ])
    const roleResponse = {
      ...response,
      geometry: response.geometry.map((record) =>
        record.featureId === baseId
          ? {
              ...record,
              geometry: {
                ...record.geometry,
                shape: { ...record.geometry.shape, solidCount: 2 },
                bodies: [
                  {
                    outputRole: "pattern.instance.0",
                    shape: { ...record.geometry.shape, solidCount: 1 },
                    mesh,
                    topologyCandidates: [],
                  },
                  {
                    outputRole: "pattern.instance.1",
                    shape: { ...record.geometry.shape, solidCount: 1 },
                    mesh,
                    topologyCandidates: [],
                  },
                ],
              },
            }
          : record,
      ),
    } as Extract<DocumentWorkerResponse, { type: "documentRebuilt" }>

    const meshes = createFeaturePreviewMeshes(baseDocument, roleResponse, [
      { featureId: baseId, contentHash: hash("base") },
      { featureId: independentId, contentHash: hash("independent") },
    ])

    expect(
      meshes.map((mesh) => ({
        featureId: mesh.featureId,
        outputRole: "outputRole" in mesh ? mesh.outputRole : undefined,
        appearance: mesh.appearance,
      })),
    ).toEqual([
      { featureId: baseId, outputRole: "pattern.instance.0", appearance: "model" },
      { featureId: baseId, outputRole: "pattern.instance.1", appearance: "model" },
      { featureId: independentId, outputRole: undefined, appearance: "model" },
    ])
  })

  it("keeps unconsumed source bodies when Hole v2 targets one role", () => {
    const hole = featureRecordSchema.parse({
      schemaVersion: 0,
      id: holeId,
      type: holeFeatureTypeV2.type,
      parameters: {
        sketchId: "0195b5ac-b220-7a2c-8c33-67a36a7f3201",
        pointIds: ["0195b5ac-b220-7a2c-8c33-67a36a7f3211"],
        diameter: createLengthQuantity(8),
        direction: "forward",
        extent: "blind",
        depth: createLengthQuantity(12),
        targetBody: { schemaVersion: 0, featureId: baseId, outputRole: "pattern.instance.1" },
      },
      dependencies: [baseId],
      references: [],
      suppressed: false,
    })
    const document = createFeaturePreviewDocument(
      documentSnapshotSchema.parse({ ...snapshot, features: [feature(baseId)] }),
      hole,
      previewDocumentId,
    )
    const response = rebuiltResponse([
      { featureId: baseId, contentHash: hash("base"), geometry: { mesh } },
      { featureId: holeId, contentHash: hash("hole"), geometry: { mesh } },
    ])
    const roleResponse = {
      ...response,
      geometry: response.geometry.map((record) =>
        record.featureId === baseId
          ? {
              ...record,
              geometry: {
                ...record.geometry,
                shape: { ...record.geometry.shape, solidCount: 3 },
                bodies: [0, 1, 2].map((index) => ({
                  outputRole: `pattern.instance.${index}`,
                  shape: { ...record.geometry.shape, solidCount: 1 },
                  mesh,
                  topologyCandidates: [],
                })),
              },
            }
          : record,
      ),
    } as Extract<DocumentWorkerResponse, { type: "documentRebuilt" }>

    const meshes = createFeaturePreviewMeshes(document, roleResponse, [
      { featureId: baseId, contentHash: hash("base") },
    ])

    expect(
      meshes.map(({ featureId, outputRole, appearance }) => ({
        featureId,
        outputRole,
        appearance,
      })),
    ).toEqual([
      { featureId: baseId, outputRole: "pattern.instance.0", appearance: "model" },
      { featureId: baseId, outputRole: "pattern.instance.2", appearance: "model" },
      { featureId: holeId, outputRole: undefined, appearance: "preview" },
    ])

    const failedConsumerResponse = {
      ...roleResponse,
      evaluation: {
        ...roleResponse.evaluation,
        records: [
          roleResponse.evaluation.records.find(({ featureId }) => featureId === baseId),
          {
            featureId: holeId,
            status: "failed" as const,
            diagnostics: [{ code: "org.vibeshape.test", values: {} }],
          },
        ],
      },
      geometry: roleResponse.geometry.filter(({ featureId }) => featureId === baseId),
    } as Extract<DocumentWorkerResponse, { type: "documentRebuilt" }>
    const failedMeshes = createFeaturePreviewMeshes(document, failedConsumerResponse, [
      { featureId: baseId, contentHash: hash("base") },
    ])
    expect(failedMeshes.map(({ featureId, outputRole }) => ({ featureId, outputRole }))).toEqual([
      { featureId: baseId, outputRole: "pattern.instance.0" },
      { featureId: baseId, outputRole: "pattern.instance.1" },
      { featureId: baseId, outputRole: "pattern.instance.2" },
    ])
  })
})

describe("scoped preview integration", () => {
  it("rebuilds only the candidate branch and preserves unchanged committed meshes", async () => {
    const committed = rebuiltResponse([
      { featureId: baseId, contentHash: hash("base"), geometry: { mesh } },
      { featureId: independentId, contentHash: hash("independent"), geometry: { mesh } },
    ])
    const session = {
      rebuild: vi.fn(async ({ document }: { document: typeof snapshot }) =>
        rebuiltResponse(
          document.features.map(({ id }) => ({
            featureId: id,
            contentHash: hash(id === baseId ? "base" : "candidate"),
            geometry: { mesh },
          })),
        ),
      ),
      terminate: vi.fn(),
    }
    createSession.mockReturnValue(session)
    const candidate = feature(candidateId, [baseId])
    const { result } = renderHook(() =>
      useFeaturePreview(snapshot, candidate, committed.geometry, true, committed),
    )
    await act(async () => {})
    expect(session.rebuild.mock.calls[0]?.[0].document.features.map(({ id }) => id)).toEqual([
      baseId,
      candidateId,
    ])
    expect(result.current.status).toBe("ready")
    expect(
      result.current.meshes.map(({ featureId, appearance }) => ({ featureId, appearance })),
    ).toEqual([
      { featureId: independentId, appearance: "model" },
      { featureId: candidateId, appearance: "preview" },
    ])
    expect(result.current.meshes[0]?.positions).toBe(committed.geometry[1]?.geometry.mesh.positions)
  })

  it("does not restore saved geometry for a descendant that fails during an upstream edit", async () => {
    const source = { ...snapshot, features: [...snapshot.features, feature(candidateId, [baseId])] }
    const committed = rebuiltResponse([
      { featureId: baseId, contentHash: hash("base"), geometry: { mesh } },
      { featureId: independentId, contentHash: hash("independent"), geometry: { mesh } },
      { featureId: candidateId, contentHash: hash("old-child"), geometry: { mesh } },
    ])
    const response = rebuiltResponse([
      { featureId: baseId, contentHash: hash("changed"), geometry: { mesh } },
    ])
    response.evaluation.records.push({
      featureId: candidateId,
      status: "failed",
      diagnostics: [{ code: "org.vibeshape.test.child-failed", values: {} }],
    })
    const session = {
      rebuild: vi.fn(async (_input: { document: typeof snapshot }) => response),
      terminate: vi.fn(),
    }
    createSession.mockReturnValue(session)
    const candidate = { ...feature(baseId), parameters: { width: 30 } }
    const { result } = renderHook(() =>
      useFeaturePreview(source, candidate, committed.geometry, true, committed),
    )
    await act(async () => {})
    expect(session.rebuild.mock.calls[0]?.[0].document.features.map(({ id }) => id)).toEqual([
      baseId,
      candidateId,
    ])
    expect(result.current.meshes.map(({ featureId }) => featureId)).toEqual([baseId, independentId])
  })

  it("rebuilds the whole model when committed geometry belongs to an older revision", async () => {
    const committed = {
      ...rebuiltResponse([
        { featureId: independentId, contentHash: hash("old"), geometry: { mesh } },
      ]),
      revision: snapshot.revision - 1,
    }
    const session = {
      rebuild: vi.fn(
        (_input: { document: typeof snapshot }) => new Promise<DocumentWorkerResponse>(() => {}),
      ),
      terminate: vi.fn(),
    }
    createSession.mockReturnValue(session)
    renderHook(() =>
      useFeaturePreview(
        snapshot,
        feature(candidateId, [baseId]),
        committed.geometry,
        true,
        committed,
      ),
    )
    expect(session.rebuild.mock.calls[0]?.[0].document.features.map(({ id }) => id)).toEqual([
      baseId,
      independentId,
      candidateId,
    ])
  })
})
