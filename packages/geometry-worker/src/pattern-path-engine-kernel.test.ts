import { afterAll, beforeAll, describe, expect, it } from "bun:test"
import { featureEvaluationInputSchema } from "@vibeshape/protocol"
import { getOC } from "replicad"
import { vi } from "../../../tests/unit/support/bun-test"
import { type FeatureEvaluationInput, ReplicadGeometryEngine } from "./engine"
import { PatternMeshBudget, PatternMeshLimitError } from "./occt-mesh"

const engine = new ReplicadGeometryEngine()
const documentId = "path-pattern-engine"
const boxId = "0195b5ac-b220-7a2c-8c33-67a36a7f3401"
const patternId = "0195b5ac-b220-7a2c-8c33-67a36a7f3402"
const scaleId = "0195b5ac-b220-7a2c-8c33-67a36a7f3403"
const boxHash = "a".repeat(64)
const patternHash = "c".repeat(64)
const entity = (value: number) => `018f0000-0000-7000-8000-${String(value).padStart(12, "0")}`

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

type Dependency = { featureId: string; contentHash: string; outputRole: string }
function featureInput(
  input: Readonly<{
    id: string
    typeId: string
    schemaVersion: number
    parameters: unknown
    dependency?: Dependency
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
          schemaVersion: input.schemaVersion,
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

const boxInput = ({ origin = [50, 0, 0] }: { origin?: number[] } = {}) =>
  featureInput({
    id: boxId,
    typeId: "box",
    schemaVersion: 1,
    contentHash: boxHash,
    parameters: { width: 4, depth: 4, height: 4, centered: true, origin },
  })

function pathPattern(spacing: unknown) {
  return featureInput({
    id: patternId,
    typeId: "pattern",
    schemaVersion: 3,
    contentHash: patternHash,
    dependency: { featureId: boxId, contentHash: boxHash, outputRole: "result" },
    parameters: {
      kind: "path",
      count: 3,
      path: {
        sketchId: entity(900),
        frame: { origin: [0, 0, 0], xAxis: [1, 0, 0], yAxis: [0, 1, 0], normal: [0, 0, 1] },
        sourceEntityIds: [entity(1)],
        startPointId: entity(2),
        geometry: {
          kind: "circle",
          circle: { entityId: entity(1), type: "circle", center: [0, 0], radius: 50 },
          startAngle: 0,
        },
      },
      spacing,
      startOffset: 0,
      orientation: "follow",
      reverse: false,
    },
  })
}

const datumId = "0195b5ac-b220-7a2c-8c33-67a36a7f3404"
const datumHash = "d".repeat(64)
// The datum is the XZ plane lifted 8 mm in Z; local +Y runs along world +Z.
const datumFrame = { origin: [0, 0, 8], xAxis: [1, 0, 0], yAxis: [0, 0, 1], normal: [0, -1, 0] }

function datumInput(): FeatureEvaluationInput {
  const environment = engine.getFeatureContentEnvironment()
  if (!environment) throw new Error("Expected exact kernel environment.")
  return featureEvaluationInputSchema.parse({
    documentId,
    featureId: datumId,
    contentHash: datumHash,
    dependencies: [],
    mesh: { chordTolerance: 0.05, angularTolerance: 0.1 },
    content: {
      schemaVersion: 0,
      environment,
      feature: {
        schemaVersion: 0,
        type: {
          moduleId: "org.vibeshape.core.reference-geometry",
          moduleVersion: "0.1.0",
          typeId: "org.vibeshape.feature.reference-geometry.datum-plane",
          schemaVersion: 2,
        },
        parameters: { size: 64, frame: datumFrame },
        inputs: [],
        references: [],
      },
    },
  })
}

/** The path sketch lies on the datum, so the datum producer follows the target as input two. */
function supportedPathPattern(): FeatureEvaluationInput {
  const base = pathPattern({ mode: "equal" })
  if (base.content.schemaVersion !== 1) throw new Error("Expected a body-bound input.")
  const parameters = base.content.feature.parameters as Record<string, unknown> & {
    path: Record<string, unknown>
  }
  return featureEvaluationInputSchema.parse({
    ...base,
    dependencies: [...base.dependencies, { featureId: datumId, contentHash: datumHash }],
    content: {
      ...base.content,
      feature: {
        ...base.content.feature,
        parameters: {
          ...parameters,
          count: 4,
          orientation: "translate",
          path: { ...parameters.path, supportFeatureId: datumId, frame: datumFrame },
        },
        inputs: [boxHash, datumHash],
        inputRoles: ["result", null],
      },
    },
  })
}

describe("Pattern display mesh budget", () => {
  function sphere(radius: number) {
    return featureInput({
      id: boxId,
      typeId: "sphere",
      schemaVersion: 1,
      contentHash: boxHash,
      parameters: { radius, origin: [0, 0, 0] },
    })
  }
  function pattern(count: number, contentHash = patternHash) {
    return featureInput({
      id: patternId,
      typeId: "pattern",
      schemaVersion: 1,
      contentHash,
      dependency: { featureId: boxId, contentHash: boxHash, outputRole: "result" },
      parameters: { kind: "linear", count, axis: "X", spacing: 250 },
    })
  }

  it("refines cached copies from one fresh seed without retaining the coarse display mesh", async () => {
    try {
      await evaluate(sphere(20))
      const input = pattern(4)
      const preview = await evaluate({
        ...input,
        mesh: { chordTolerance: 0.5, angularTolerance: 0.5 },
      })
      const calls = vi.spyOn(getOC().BRep_Tool, "Triangulation")
      try {
        const refined = await evaluate(input)
        expect(refined.cache.brepHit).toBe(true)
        expect(refined.mesh.indices.length).toBeGreaterThan(preview.mesh.indices.length)
        expect(refined.shape.volume).toBeCloseTo(preview.shape.volume, 5)
        expect(refined.bodies).toHaveLength(4)
        for (const [index, body] of (refined.bodies ?? []).entries()) {
          expect(body.mesh.indices.length * 4).toBe(refined.mesh.indices.length)
          expect(new Set(body.mesh.triangleFaceIds)).toEqual(
            new Set(
              body.topologyCandidates
                .filter((c) => c.kind === "face")
                .map((c) => c.meshFaceId ?? -1),
            ),
          )
          expect(Math.max(...body.mesh.positions.filter((_, i) => i % 3 === 0))).toBeCloseTo(
            index * 250 + 20,
            1,
          )
        }
        expect(calls).toHaveBeenCalledTimes(1)
      } finally {
        calls.mockRestore()
      }
    } finally {
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })

  it("counts face IDs, normals, aggregate and transfer copies up to exactly 256 MiB", () => {
    const budget = new PatternMeshBudget()
    // Positions and normals occupy 48 MiB. Indices and face IDs occupy the remaining 16 MiB.
    budget.reserve(2 ** 21, 0)
    budget.reserve(0, 2 ** 20)
    expect(() => budget.reserve(0, 1)).toThrow(PatternMeshLimitError)
  })

  it("rejects oversized projected copies without replacing an earlier exact pattern", async () => {
    try {
      await evaluate(sphere(100))
      const small = pattern(2)
      const original = await evaluate(small)
      const owned = engine.getHealth().ownedShapeCount
      const failed = await engine.evaluateFeature(pattern(256, "f".repeat(64)), vi.fn())
      expect(failed).toMatchObject({
        ok: false,
        diagnostic: {
          code: "invalid-feature-geometry",
          userActionable: true,
          message: expect.stringContaining("Reduce the instance count"),
        },
      })
      expect(engine.getHealth().ownedShapeCount).toBe(owned)
      // Borrowing a body for export invalidates projection history. Native fallback still charges the budget.
      await engine.exportDocument({
        documentId,
        features: [
          { featureId: patternId, contentHash: patternHash, outputRole: "pattern.instance.1" },
        ],
        format: "stl",
      })
      const reserve = vi.spyOn(PatternMeshBudget.prototype, "reserve")
      try {
        reserve.mockImplementationOnce(() => {
          throw new PatternMeshLimitError()
        })
        expect(await engine.evaluateFeature(small, vi.fn())).toMatchObject({
          ok: false,
          diagnostic: {
            userActionable: true,
            message: expect.stringContaining("Reduce the instance count"),
          },
        })
        expect(engine.getHealth().ownedShapeCount).toBe(owned)
      } finally {
        reserve.mockRestore()
      }
      const reads = vi.spyOn(getOC().BRep_Tool, "Triangulation")
      try {
        const reused = await evaluate(small)
        expect(reused.cache.brepHit).toBe(true)
        expect(reused.shape.volume).toBeCloseTo(original.shape.volume, 5)
        expect(reused.bodies?.map((body) => body.outputRole)).toEqual([
          "pattern.instance.0",
          "pattern.instance.1",
        ])
        expect(reads).toHaveBeenCalledTimes(2)
      } finally {
        reads.mockRestore()
      }
    } finally {
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })
})

describe("path Pattern engine evaluation", () => {
  it("meshes one seed and joins the exact per-copy faces in authored order", async () => {
    await evaluate(boxInput())
    const reads = vi.spyOn(getOC().BRep_Tool, "Triangulation")
    // Advance the clock only while reading triangles, before the aggregate join.
    const clock = vi.spyOn(performance, "now").mockImplementation(() => reads.mock.calls.length)
    try {
      const result = await evaluate(pathPattern({ mode: "equal" }))
      expect(reads).toHaveBeenCalledTimes(6)
      expect(result.timings.tessellationMs).toBe(6)
      const bodies = result.bodies ?? []
      expect(result.mesh.positions).toEqual(
        Float32Array.from(bodies.flatMap((b) => Array.from(b.mesh.positions))),
      )
      expect(result.mesh.triangleFaceIds).toEqual(
        Uint32Array.from(bodies.flatMap((b) => Array.from(b.mesh.triangleFaceIds))),
      )
      expect(new Set(result.mesh.triangleFaceIds)).toEqual(
        new Set(
          result.topologyCandidates.filter((c) => c.kind === "face").map((c) => c.meshFaceId ?? -1),
        ),
      )
      let offset = 0
      for (const body of bodies) {
        const x = body.mesh.positions.filter((_, i) => i % 3 === 0)
        expect(Math.max(...x)).toBeCloseTo(body.shape.bounds.max[0], 4)
        expect(Math.min(...x)).toBeCloseTo(body.shape.bounds.min[0], 4)
        expect(body.mesh.indices.buffer).not.toBe(result.mesh.indices.buffer)
        expect(new Set(body.mesh.triangleFaceIds)).toEqual(
          new Set(
            body.topologyCandidates.filter((c) => c.kind === "face").map((c) => c.meshFaceId ?? -1),
          ),
        )
        offset += body.mesh.positions.length / 3
      }
      expect(Math.max(...result.mesh.indices)).toBe(offset - 1)
      reads.mockClear()
      const cached = await evaluate(pathPattern({ mode: "equal" }))
      expect(cached.cache.brepHit).toBe(true)
      expect(reads).toHaveBeenCalledTimes(6)
      expect(cached.mesh).toEqual(result.mesh)
    } finally {
      clock.mockRestore()
      reads.mockRestore()
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })
  it("names every instance as an independent pattern output usable downstream", async () => {
    try {
      await evaluate(boxInput())
      const result = await evaluate(pathPattern({ mode: "equal" }))
      expect(result.bodies?.map(({ outputRole }) => outputRole)).toEqual([
        "pattern.instance.0",
        "pattern.instance.1",
        "pattern.instance.2",
      ])
      expect(result.shape.solidCount).toBe(3)
      expect(result.shape.volume).toBeCloseTo(3 * 64, 6)
      // The third instance follows the circle to 240 degrees.
      const third = result.bodies?.[2]?.shape.bounds
      const center = [0, 1].map((axis) => ((third?.min[axis] ?? 0) + (third?.max[axis] ?? 0)) / 2)
      expect(center[0]).toBeCloseTo(50 * Math.cos((4 * Math.PI) / 3), 6)
      expect(center[1]).toBeCloseTo(50 * Math.sin((4 * Math.PI) / 3), 6)
      const scaled = await evaluate(
        featureInput({
          id: scaleId,
          typeId: "scale",
          schemaVersion: 1,
          dependency: {
            featureId: patternId,
            contentHash: patternHash,
            outputRole: "pattern.instance.2",
          },
          parameters: { factor: 2, center: { kind: "bounding-box-center" } },
        }),
      )
      expect(scaled.shape.volume).toBeCloseTo(8 * 64, 6)
    } finally {
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })

  it("reports an overrun as a geometry failure without leaking owned shapes", async () => {
    try {
      await evaluate(boxInput())
      const owned = engine.getHealth().ownedShapeCount
      const result = await engine.evaluateFeature(
        pathPattern({ mode: "fixed", distance: 50 * Math.PI }),
        vi.fn(),
      )
      expect(result).toMatchObject({ ok: false })
      if (result.ok) throw new Error("Expected the path pattern to fail.")
      expect(result.diagnostic.message).toContain("wraps a closed path")
      expect(engine.getHealth().ownedShapeCount).toBe(owned)
    } finally {
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })

  it("evaluates a path sketched on a Datum Plane listed as the second dependency", async () => {
    try {
      await evaluate(datumInput())
      await evaluate(boxInput({ origin: [50, 0, 8] }))
      const result = await evaluate(supportedPathPattern())
      expect(result.bodies?.map(({ outputRole }) => outputRole)).toEqual([
        "pattern.instance.0",
        "pattern.instance.1",
        "pattern.instance.2",
        "pattern.instance.3",
      ])
      // A quarter turn along the datum circle moves the seed from +X to +Z in world space.
      const second = result.bodies?.[1]?.shape.bounds
      const center = [0, 1, 2].map(
        (axis) => ((second?.min[axis] ?? 0) + (second?.max[axis] ?? 0)) / 2,
      )
      expect(center[0]).toBeCloseTo(0, 6)
      expect(center[1]).toBeCloseTo(0, 6)
      expect(center[2]).toBeCloseTo(58, 6)
    } finally {
      engine.disposeDocument(documentId)
      expect(engine.getHealth().ownedShapeCount).toBe(0)
    }
  })

  it("rejects malformed path content at the worker boundary", async () => {
    try {
      await evaluate(boxInput())
      const result = await engine.evaluateFeature(pathPattern({ mode: "fixed" }), vi.fn())
      expect(result).toMatchObject({
        ok: false,
        diagnostic: { code: "invalid-feature-parameters" },
      })
    } finally {
      engine.disposeDocument(documentId)
    }
  })
})
