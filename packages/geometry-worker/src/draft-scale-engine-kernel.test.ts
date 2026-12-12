import { afterAll, beforeAll, describe, expect, it } from "bun:test"
import { featureEvaluationInputSchema } from "@vibeshape/protocol"
import { getOC } from "replicad"
import { vi } from "../../../tests/unit/support/bun-test"
import { type FeatureEvaluationInput, ReplicadGeometryEngine } from "./engine"

const engine = new ReplicadGeometryEngine(undefined, (references, candidates) => {
  const ids = references.map((reference) =>
    candidates.filter(
      (candidate) => JSON.stringify(candidate.signature) === JSON.stringify(reference.signature),
    ),
  )
  return ids.every((matches) => matches.length === 1)
    ? {
        ok: true,
        candidateIds: ids.flatMap((matches) => matches.map(({ candidateId }) => candidateId)),
      }
    : { ok: false, reason: "missing" }
})
const documentId = "draft-scale-engine"
const boxId = "0195b5ac-b220-7a2c-8c33-67a36a7f3301"
const featureId = "0195b5ac-b220-7a2c-8c33-67a36a7f3302"
const patternId = "0195b5ac-b220-7a2c-8c33-67a36a7f3303"
const boxHash = "a".repeat(64)
const patternHash = "c".repeat(64)
const SIZE = 20
const HEIGHT = 10

beforeAll(async () => {
  const { readFileSync } = await import("node:fs")
  const bytes = readFileSync(
    new URL("../node_modules/replicad-opencascadejs/src/replicad_single.wasm", import.meta.url),
  )
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => new Response(Uint8Array.from(bytes))),
  )
  try {
    await engine.initialize()
  } finally {
    vi.unstubAllGlobals()
  }
})
afterAll(() => engine.disposeDocument(documentId))

function featureInput(
  input: Readonly<{
    id: string
    typeId: string
    parameters: unknown
    dependency?: { featureId: string; contentHash: string; outputRole: string }
    contentHash?: string
  }>,
): FeatureEvaluationInput {
  const environment = engine.getFeatureContentEnvironment()
  if (!environment) throw new Error("Expected exact kernel environment.")
  const dependency = input.dependency
  return featureEvaluationInputSchema.parse({
    documentId,
    featureId: input.id,
    contentHash: input.contentHash ?? "b".repeat(64),
    dependencies: dependency ? [dependency] : [],
    mesh: { chordTolerance: 0.05, angularTolerance: 0.1 },
    content: {
      schemaVersion: dependency ? 1 : 0,
      environment,
      feature: {
        schemaVersion: 0,
        type: {
          moduleId: "org.vibeshape.core.part-design",
          moduleVersion: "0.1.0",
          typeId: `org.vibeshape.feature.part-design.${input.typeId}`,
          schemaVersion: 1,
        },
        parameters: input.parameters,
        inputs: dependency ? [dependency.contentHash] : [],
        ...(dependency ? { inputRoles: [dependency.outputRole] } : {}),
        references: [],
      },
    },
  })
}

async function evaluate(input: FeatureEvaluationInput) {
  const result = await engine.evaluateFeature(input, vi.fn())
  if (!result.ok) throw new Error(result.diagnostic.message)
  return result.result
}

async function box() {
  return evaluate(
    featureInput({
      id: boxId,
      typeId: "box",
      contentHash: boxHash,
      parameters: { width: SIZE, depth: SIZE, height: HEIGHT, centered: false, origin: [0, 0, 0] },
    }),
  )
}

type Evaluated = Awaited<ReturnType<typeof box>>
function faces(source: Evaluated, matches: (direction: readonly number[]) => boolean) {
  const candidates = source.bodies?.[0]?.topologyCandidates ?? []
  return candidates
    .filter(({ kind, signature }) => kind === "face" && matches(signature.direction ?? []))
    .map(({ signature }) => ({ schemaVersion: 1, kind: "face", outputRole: "result", signature }))
}
const isSide = (direction: readonly number[]) => Math.abs(direction[2] ?? 1) < 1e-9
const isTop = (direction: readonly number[]) => (direction[2] ?? 0) > 0.999

function draftInput(source: Evaluated, selection: unknown[], pullDirection = [0, 0, 1]) {
  const base = source.shape.bounds.min[2]
  return featureInput({
    id: featureId,
    typeId: "draft",
    dependency: { featureId: boxId, contentHash: boxHash, outputRole: "result" },
    parameters: {
      faces: selection,
      planeOrigin: [0, 0, base],
      planeNormal: [0, 0, -1],
      pullDirection,
      angle: (5 * Math.PI) / 180,
      supportInputIndex: 0,
    },
  })
}

function frustumVolume(top: number) {
  const bottom = SIZE * SIZE
  return (HEIGHT / 3) * (bottom + top * top + Math.sqrt(bottom * top * top))
}

describe("Draft engine evaluation", () => {
  it("drafts resolved body faces and reports the exact frustum", async () => {
    try {
      const source = await box()
      const result = await evaluate(draftInput(source, faces(source, isSide)))
      const top = SIZE - 2 * HEIGHT * Math.tan((5 * Math.PI) / 180)
      expect(result.shape.volume).toBeCloseTo(frustumVolume(top), 4)
      expect(result.shape.solidCount).toBe(1)
      expect(result.bodies?.map(({ outputRole }) => outputRole)).toEqual(["result"])
    } finally {
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })

  it("fails an undraftable face with an actionable diagnostic and keeps ownership balanced", async () => {
    try {
      const source = await box()
      const owned = engine.getHealth().ownedShapeCount
      const result = await engine.evaluateFeature(
        draftInput(source, [...faces(source, isSide), ...faces(source, isTop)]),
        vi.fn(),
      )
      expect(result).toMatchObject({
        ok: false,
        diagnostic: { code: "invalid-feature-geometry", userActionable: true },
      })
      if (result.ok) throw new Error("Expected Draft to fail.")
      expect(result.diagnostic.message).toContain("Draft cannot tilt selected face 5")
      expect(engine.getHealth().ownedShapeCount).toBe(owned)
    } finally {
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })

  it("rejects faces that the body no longer contains", async () => {
    try {
      const source = await box()
      const [face] = faces(source, isSide)
      const moved = {
        ...face,
        signature: { ...face?.signature, centroid: [999, 999, 999] },
      }
      const result = await engine.evaluateFeature(draftInput(source, [moved]), vi.fn())
      expect(result).toMatchObject({ ok: false })
      if (result.ok) throw new Error("Expected Draft to fail.")
      expect(result.diagnostic.message).toContain("Draft face 1 is missing")
      expect(result.diagnostic.userActionable).toBe(true)
    } finally {
      engine.disposeDocument(documentId)
    }
  })
})

function checkMeshFaces(result: Evaluated) {
  const ids = result.topologyCandidates
    .filter((c) => c.kind === "face")
    .map((c) => c.meshFaceId ?? -1)
  expect(new Set(result.mesh.triangleFaceIds)).toEqual(new Set(ids))
  expect(result.mesh.indices.length).toBe(result.mesh.triangleFaceIds.length * 3)
  expect(result.mesh.indices.every((i) => i < result.mesh.positions.length / 3)).toBe(true)
}

function meshCoordinate(values: Float32Array, axis: number) {
  return values.filter((_, i) => i % 3 === axis)
}

describe("copy transform display meshes", () => {
  const dependency = { featureId: boxId, contentHash: boxHash, outputRole: "result" }
  it("reuses private coordinates after transfer and keeps mirrored winding and picking", async () => {
    const source = await box()
    const reads = vi.spyOn(getOC().BRep_Tool, "Triangulation")
    try {
      const original = structuredClone(source.mesh, {
        transfer: [
          source.mesh.positions.buffer,
          source.mesh.normals.buffer,
          source.mesh.indices.buffer,
          source.mesh.triangleFaceIds.buffer,
        ],
      })
      const placed = await evaluate(
        featureInput({
          id: featureId,
          typeId: "placement",
          dependency,
          parameters: { translation: [12, 10, 5], rotation: [0, 0, Math.PI / 2] },
        }),
      )
      checkMeshFaces(placed)
      expect(meshCoordinate(placed.mesh.positions, 0)).toEqual(
        meshCoordinate(original.positions, 1).map((y) => 12 - y),
      )
      expect(meshCoordinate(placed.mesh.positions, 1)).toEqual(
        meshCoordinate(original.positions, 0).map((x) => 10 + x),
      )
      const originalY = meshCoordinate(original.normals, 1)
      expect(
        Math.max(
          ...meshCoordinate(placed.mesh.normals, 0).map((value, i) =>
            Math.abs(value + (originalY[i] ?? 0)),
          ),
        ),
      ).toBeLessThan(1e-6)
      const mirrored = await evaluate(
        featureInput({
          id: featureId,
          typeId: "mirror",
          contentHash: "e".repeat(64),
          dependency,
          parameters: { plane: "YZ" },
        }),
      )
      checkMeshFaces(mirrored)
      expect(meshCoordinate(mirrored.mesh.positions, 0)).toEqual(
        meshCoordinate(original.positions, 0).map((x) => -x),
      )
      for (let i = 0; i < original.indices.length; i += 3) {
        expect(mirrored.mesh.indices[i]).toBe(original.indices[i + 1])
        expect(mirrored.mesh.indices[i + 1]).toBe(original.indices[i])
      }
      expect(reads).not.toHaveBeenCalled()
    } finally {
      reads.mockRestore()
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })

  it("falls back to fresh tessellation when native copy history is missing", async () => {
    await box()
    const history = vi
      .spyOn(getOC().BRepBuilderAPI_Transform_2.prototype, "ModifiedShape")
      .mockImplementationOnce(() => {
        throw new Error("Missing history")
      })
    const reads = vi.spyOn(getOC().BRep_Tool, "Triangulation")
    try {
      const result = await evaluate(
        featureInput({
          id: featureId,
          typeId: "scale",
          dependency,
          parameters: { factor: 0.5, center: { kind: "origin" } },
        }),
      )
      checkMeshFaces(result)
      expect(reads).toHaveBeenCalledTimes(6)
      expect(result.shape.volume).toBeCloseTo((SIZE * SIZE * HEIGHT) / 8, 5)
    } finally {
      history.mockRestore()
      reads.mockRestore()
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })

  it("uses a prepared curved source for the first enlargement and recovers from refinement failure", async () => {
    const source = featureInput({
      id: boxId,
      typeId: "cylinder",
      contentHash: boxHash,
      parameters: { radius: 100, height: 10, centered: false, origin: [0, 0, 0] },
    })
    for (const failure of ["none", "throw", "missing-face"]) {
      const reads = vi.spyOn(getOC().BRep_Tool, "Triangulation")
      try {
        if (failure === "missing-face")
          reads.mockImplementationOnce(() => new (getOC().Handle_Poly_Triangulation_1)())
        if (failure === "throw")
          reads.mockImplementationOnce(() => {
            throw new Error("Cannot refine")
          })
        const original = await engine.evaluateFeature(source, vi.fn(), undefined, true)
        if (!original.ok) throw new Error(original.diagnostic.message)
        checkMeshFaces(original.result)
        reads.mockClear()
        const result = await evaluate(
          featureInput({
            id: featureId,
            typeId: "scale",
            dependency,
            parameters: { factor: 2, center: { kind: "origin" } },
          }),
        )
        checkMeshFaces(result)
        expect(result.shape.volume).toBeCloseTo(original.result.shape.volume * 8, 4)
        expect(reads.mock.calls.length).toBe(failure === "none" ? 0 : 3)
      } finally {
        reads.mockRestore()
        engine.disposeDocument(documentId)
        expect(engine.getHealth().ownedShapeCount).toBe(0)
      }
    }
  })

  it("refines growing curved bodies, reuses only within tolerance and respects different centers", async () => {
    const source = await evaluate(
      featureInput({
        id: boxId,
        typeId: "cylinder",
        contentHash: boxHash,
        parameters: { radius: 100, height: 10, centered: false, origin: [0, 0, 0] },
      }),
    )
    const reads = vi.spyOn(getOC().BRep_Tool, "Triangulation")
    const scale = async (factor: number, key: string, angularTolerance = 0.1) => {
      const input = featureInput({
        id: featureId,
        typeId: "scale",
        contentHash: key.repeat(64),
        dependency,
        parameters: { factor, center: { kind: "point", point: [factor, 0, 0] } },
      })
      const result = await evaluate({ ...input, mesh: { ...input.mesh, angularTolerance } })
      checkMeshFaces(result)
      const x = meshCoordinate(result.mesh.positions, 0)
      expect(Math.max(...x)).toBeCloseTo(100 * factor + factor * (1 - factor), 4)
      expect(result.shape.volume).toBeCloseTo(source.shape.volume * factor ** 3, 4)
      return result
    }
    try {
      await scale(0.5, "1")
      expect(reads).not.toHaveBeenCalled()
      await scale(1.25, "2")
      expect(reads).toHaveBeenCalled()
      reads.mockClear()
      await scale(1.5, "3")
      expect(reads).not.toHaveBeenCalled()
      await scale(2.5, "4")
      expect(reads).toHaveBeenCalled()
      reads.mockClear()
      await scale(2.5, "5", 0.05)
      expect(reads).toHaveBeenCalled()
    } finally {
      reads.mockRestore()
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })
})

describe("Scale engine evaluation", () => {
  it("reuses checks across copy transforms and refreshes the source after other features", async () => {
    const dependency = { featureId: boxId, contentHash: boxHash, outputRole: "result" }
    const scale = (factor: number) =>
      evaluate(
        featureInput({
          id: featureId,
          typeId: "scale",
          contentHash: String(factor).repeat(64),
          dependency,
          parameters: { factor, center: { kind: "origin" } },
        }),
      )
    const volumes = vi.spyOn(getOC().BRepGProp, "VolumeProperties_1")
    try {
      const source = await box()
      volumes.mockClear()
      for (const factor of [2, 3]) {
        const result = await scale(factor)
        expect(result.shape.volume).toBeCloseTo(source.shape.volume * factor ** 3, 6)
      }
      expect(volumes).toHaveBeenCalledTimes(2)

      await evaluate(
        featureInput({
          id: patternId,
          typeId: "pattern",
          contentHash: patternHash,
          dependency,
          parameters: { kind: "linear", count: 2, axis: "X", spacing: 30 },
        }),
      )
      volumes.mockClear()
      await scale(4)
      expect(volumes).toHaveBeenCalledTimes(2)
    } finally {
      volumes.mockRestore()
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })

  it("scales one named Pattern output about its bounding-box center", async () => {
    try {
      const source = await box()
      await evaluate(
        featureInput({
          id: patternId,
          typeId: "pattern",
          contentHash: patternHash,
          dependency: { featureId: boxId, contentHash: boxHash, outputRole: "result" },
          parameters: { kind: "linear", count: 2, axis: "X", spacing: 30 },
        }),
      )
      const result = await evaluate(
        featureInput({
          id: featureId,
          typeId: "scale",
          dependency: {
            featureId: patternId,
            contentHash: patternHash,
            outputRole: "pattern.instance.1",
          },
          parameters: { factor: 2, center: { kind: "bounding-box-center" } },
        }),
      )
      expect(result.shape.volume).toBeCloseTo(8 * source.shape.volume, 6)
      const center = (bounds: Evaluated["shape"]["bounds"], axis: 0 | 1 | 2) =>
        (bounds.min[axis] + bounds.max[axis]) / 2
      // The second instance is the source shifted 30 mm along X; its own center stays fixed.
      expect(center(result.shape.bounds, 0)).toBeCloseTo(center(source.shape.bounds, 0) + 30, 6)
      for (const axis of [1, 2] as const)
        expect(center(result.shape.bounds, axis)).toBeCloseTo(center(source.shape.bounds, axis), 6)
      expect(result.shape.bounds.max[2] - result.shape.bounds.min[2]).toBeCloseTo(2 * HEIGHT, 6)
    } finally {
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })

  it("rejects an out-of-range factor at the worker boundary", async () => {
    try {
      await box()
      const result = await engine.evaluateFeature(
        featureInput({
          id: featureId,
          typeId: "scale",
          dependency: { featureId: boxId, contentHash: boxHash, outputRole: "result" },
          parameters: { factor: 5000, center: { kind: "origin" } },
        }),
        vi.fn(),
      )
      expect(result).toMatchObject({
        ok: false,
        diagnostic: { code: "invalid-feature-parameters" },
      })
    } finally {
      engine.disposeDocument(documentId)
    }
  })
})
