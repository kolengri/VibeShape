import { describe, expect, it } from "bun:test"
import { vi } from "../../../tests/unit/support/bun-test"
import {
  createFeatureGraph,
  evaluateFeatureGraph,
  type FeatureEvaluationContext,
  type FeatureEvaluationRecord,
  type FeatureRecord,
  featureDiagnosticSchema,
  featureRecordSchema,
  featureRecordV1Schema,
  serializeFeatureRecord,
} from "./feature-graph"
import { topologySignatureSchema, topoRefSchema } from "./topology"

const featureIds = {
  a: "0195b5ac-b220-7a2c-8c33-67a36a7f3101",
  b: "0195b5ac-b220-7a2c-8c33-67a36a7f3102",
  c: "0195b5ac-b220-7a2c-8c33-67a36a7f3103",
  d: "0195b5ac-b220-7a2c-8c33-67a36a7f3104",
} as const

function feature(
  id: (typeof featureIds)[keyof typeof featureIds],
  dependencies: string[] = [],
  values: Partial<FeatureRecord> = {},
) {
  return featureRecordSchema.parse({
    schemaVersion: 0,
    id,
    type: {
      moduleId: "org.vibeshape.core.part-design",
      moduleVersion: "0.1.0",
      typeId: "org.vibeshape.feature.test",
      schemaVersion: 1,
    },
    parameters: { length: 10 },
    dependencies,
    references: [],
    suppressed: false,
    ...values,
  })
}

function requireGraph(inputs: readonly FeatureRecord[]) {
  const result = createFeatureGraph(inputs)
  if (!result.ok) throw new Error(`${result.diagnostic.code}: ${result.diagnostic.message}`)
  return result.graph
}

function succeeded(featureId: string, digit: string): FeatureEvaluationRecord {
  return {
    featureId: featureId as FeatureEvaluationRecord["featureId"],
    status: "succeeded",
    contentHash: digit.repeat(64),
  }
}

function recordById(records: readonly FeatureEvaluationRecord[], featureId: string) {
  return records.find((record) => record.featureId === featureId)
}

describe("feature graph", () => {
  it("keeps v0 strict and validates bounded nullable v1 semantic inputs", () => {
    const legacy = feature(featureIds.a)
    const input = { kind: "feature" as const, id: featureIds.b }

    expect(featureRecordSchema.safeParse({ ...legacy, semanticInputs: [] }).success).toBe(false)
    expect(
      featureRecordV1Schema.safeParse({ ...legacy, schemaVersion: 1, semanticInputs: null })
        .success,
    ).toBe(true)
    expect(
      featureRecordV1Schema.safeParse({
        ...legacy,
        schemaVersion: 1,
        semanticInputs: [input, input],
      }).success,
    ).toBe(false)
    expect(
      featureRecordV1Schema.safeParse({
        ...legacy,
        schemaVersion: 1,
        semanticInputs: Array.from({ length: 1_025 }, (_, index) => ({
          kind: "feature",
          id: `0195b5ac-b220-7a2c-8c33-${index.toString().padStart(12, "0")}`,
        })),
      }).success,
    ).toBe(false)
  })

  it.each(["x", "я", "界", "🧩", "\n", "\ud800"])(
    "enforces exact serialized UTF-8 limits for features and diagnostics containing %j",
    (character) => {
      const record = feature(featureIds.a)
      function valueAtLimit(limit: number) {
        const overhead = Buffer.byteLength(JSON.stringify({ text: "" }))
        const width = Buffer.byteLength(JSON.stringify(character)) - 2
        const available = limit - overhead
        return character.repeat(Math.floor(available / width)) + "x".repeat(available % width)
      }
      const parameter = valueAtLimit(1024 * 1024)
      const diagnostic = valueAtLimit(64 * 1024)
      for (const suffix of ["", "x"]) {
        expect(
          featureRecordSchema.safeParse({ ...record, parameters: { text: parameter + suffix } })
            .success,
        ).toBe(suffix === "")
        expect(
          featureDiagnosticSchema.safeParse({
            code: "org.test.issue",
            values: { text: diagnostic + suffix },
          }).success,
        ).toBe(suffix === "")
      }
    },
  )

  it("builds a stable topological order without replacing presentation order", () => {
    const graph = requireGraph([
      feature(featureIds.c, [featureIds.b]),
      feature(featureIds.d),
      feature(featureIds.a),
      feature(featureIds.b, [featureIds.a]),
    ])

    expect(graph.features.map(({ id }) => id)).toEqual<unknown>([
      featureIds.c,
      featureIds.d,
      featureIds.a,
      featureIds.b,
    ])
    expect(graph.evaluationOrder.map(({ id }) => id)).toEqual<unknown>([
      featureIds.d,
      featureIds.a,
      featureIds.b,
      featureIds.c,
    ])
    expect(graph.dependenciesOf(featureIds.c).map(({ id }) => id)).toEqual<unknown>([featureIds.b])
    expect(graph.dependentsOf(featureIds.a).map(({ id }) => id)).toEqual<unknown>([featureIds.b])
  })

  it("rejects duplicate IDs, missing dependencies, and cycles", () => {
    expect(createFeatureGraph([feature(featureIds.a), feature(featureIds.a)])).toMatchObject({
      ok: false,
      diagnostic: { code: "duplicate-feature" },
    })
    expect(createFeatureGraph([feature(featureIds.b, [featureIds.a])])).toMatchObject({
      ok: false,
      diagnostic: { code: "missing-feature-dependency" },
    })
    expect(
      createFeatureGraph([
        feature(featureIds.a, [featureIds.b]),
        feature(featureIds.b, [featureIds.a]),
      ]),
    ).toMatchObject({ ok: false, diagnostic: { code: "feature-dependency-cycle" } })
  })

  it("requires topology references to name declared dependencies", () => {
    const reference = topoRefSchema.parse({
      schemaVersion: 0,
      featureId: featureIds.a,
      kind: "face",
      signature: topologySignatureSchema.parse({
        kind: "face",
        geometryClass: "plane",
        measure: 100,
        centroid: [0, 0, 0],
        bounds: { min: [-5, -5, 0], max: [5, 5, 0] },
        direction: [0, 0, 1],
        directionMode: "oriented",
        boundaryCount: 4,
        adjacentGeometryClasses: ["line", "line", "line", "line"],
      }),
    })
    const invalidReferenceOwner = {
      ...feature(featureIds.b, [featureIds.a], { references: [reference] }),
      dependencies: [],
    }
    expect(createFeatureGraph([feature(featureIds.a), invalidReferenceOwner])).toMatchObject({
      ok: false,
      diagnostic: { code: "invalid-feature" },
    })
    expect(
      createFeatureGraph([
        feature(featureIds.a),
        feature(featureIds.b, [featureIds.a], { references: [reference] }),
      ]),
    ).toMatchObject({ ok: true })
  })

  it("serializes equivalent feature records independently of object key order", () => {
    const record = feature(featureIds.a, [], {
      parameters: { width: 20, centered: false },
    })
    const reordered = { ...record, parameters: { centered: false, width: 20 } }

    expect(serializeFeatureRecord(record)).toBe(serializeFeatureRecord(reordered))
  })
})

describe("feature graph evaluation", () => {
  it("evaluates uncached features in dependency order", async () => {
    const graph = requireGraph([
      feature(featureIds.c, [featureIds.b]),
      feature(featureIds.a),
      feature(featureIds.b, [featureIds.a]),
    ])
    const observed: string[] = []
    const result = await evaluateFeatureGraph(graph, {
      changedFeatureIds: [],
      evaluate(context) {
        observed.push(context.feature.id)
        expect(context.dependencies.every(({ status }) => status === "succeeded")).toBe(true)
        return { status: "succeeded", contentHash: String(observed.length).repeat(64) }
      },
    })

    expect(result.ok).toBe(true)
    if (!result.ok) return
    expect(observed).toEqual([featureIds.a, featureIds.b, featureIds.c])
    expect(result.evaluation.records.map(({ featureId }) => featureId)).toEqual<unknown>([
      featureIds.c,
      featureIds.a,
      featureIds.b,
    ])
    expect(result.evaluation.dirtyFeatureIds).toEqual<unknown>([
      featureIds.a,
      featureIds.b,
      featureIds.c,
    ])
  })

  it("rebuilds changed descendants while reusing independent results", async () => {
    const graph = requireGraph([
      feature(featureIds.a),
      feature(featureIds.b, [featureIds.a]),
      feature(featureIds.c),
    ])
    const evaluate = vi.fn((_context: FeatureEvaluationContext) => ({
      status: "succeeded" as const,
      contentHash: "9".repeat(64),
    }))
    const result = await evaluateFeatureGraph(graph, {
      changedFeatureIds: [featureIds.a],
      previousResults: [
        succeeded(featureIds.a, "1"),
        succeeded(featureIds.b, "2"),
        succeeded(featureIds.c, "3"),
      ],
      evaluate,
    })

    expect(result.ok).toBe(true)
    if (!result.ok) return
    expect(evaluate.mock.calls.map(([context]) => context.feature.id)).toEqual<unknown>([
      featureIds.a,
      featureIds.b,
    ])
    expect(result.evaluation.reusedFeatureIds).toEqual<unknown>([featureIds.c])
    expect(recordById(result.evaluation.records, featureIds.c)).toEqual(
      succeeded(featureIds.c, "3"),
    )
  })

  it("blocks only failed descendants and continues independent branches", async () => {
    const graph = requireGraph([
      feature(featureIds.a),
      feature(featureIds.b, [featureIds.a]),
      feature(featureIds.c),
    ])
    const evaluated: string[] = []
    const result = await evaluateFeatureGraph(graph, {
      changedFeatureIds: [],
      evaluate({ feature: current }) {
        evaluated.push(current.id)
        return current.id === featureIds.a
          ? {
              status: "failed",
              diagnostics: [{ code: "org.vibeshape.feature.boolean-failed", values: {} }],
            }
          : { status: "succeeded", contentHash: "4".repeat(64) }
      },
    })

    expect(result.ok).toBe(true)
    if (!result.ok) return
    expect(evaluated).toEqual([featureIds.a, featureIds.c])
    expect(recordById(result.evaluation.records, featureIds.b)).toEqual<unknown>({
      featureId: featureIds.b,
      status: "blocked",
      blockedBy: [featureIds.a],
    })
    expect(recordById(result.evaluation.records, featureIds.c)?.status).toBe("succeeded")
  })

  it("marks suppressed features and blocks their dependent branch", async () => {
    const graph = requireGraph([
      feature(featureIds.a, [], { suppressed: true }),
      feature(featureIds.b, [featureIds.a]),
      feature(featureIds.c),
    ])
    const evaluate = vi.fn((_context: FeatureEvaluationContext) => ({
      status: "succeeded" as const,
      contentHash: "5".repeat(64),
    }))
    const result = await evaluateFeatureGraph(graph, { changedFeatureIds: [], evaluate })

    expect(result.ok).toBe(true)
    if (!result.ok) return
    expect(recordById(result.evaluation.records, featureIds.a)?.status).toBe("suppressed")
    expect(recordById(result.evaluation.records, featureIds.b)).toEqual<unknown>({
      featureId: featureIds.b,
      status: "blocked",
      blockedBy: [featureIds.a],
    })
    expect(evaluate).toHaveBeenCalledTimes(1)
    expect(evaluate.mock.calls[0]?.[0].feature.id).toBe<unknown>(featureIds.c)
  })

  it("contains rejected and invalid evaluator outcomes as stable failures", async () => {
    const graph = requireGraph([feature(featureIds.a), feature(featureIds.c)])
    const result = await evaluateFeatureGraph(graph, {
      changedFeatureIds: [],
      async evaluate({ feature: current }) {
        if (current.id === featureIds.a) {
          await Promise.resolve()
          throw new Error("native detail must not escape")
        }
        return { status: "succeeded", contentHash: "invalid" }
      },
    })

    expect(result.ok).toBe(true)
    if (!result.ok) return
    expect(result.evaluation.records).toEqual<unknown>([
      {
        featureId: featureIds.a,
        status: "failed",
        diagnostics: [{ code: "org.vibeshape.feature.evaluator-threw", values: {} }],
      },
      {
        featureId: featureIds.c,
        status: "failed",
        diagnostics: [{ code: "org.vibeshape.feature.invalid-evaluator-output", values: {} }],
      },
    ])
  })

  it("fails closed on unknown dirty features and invalid cached results", async () => {
    const graph = requireGraph([feature(featureIds.a)])
    const evaluate = () => ({ status: "succeeded", contentHash: "6".repeat(64) })
    await expect(
      evaluateFeatureGraph(graph, { changedFeatureIds: [featureIds.b], evaluate }),
    ).resolves.toMatchObject({ ok: false, diagnostic: { code: "invalid-dirty-feature" } })
    await expect(
      evaluateFeatureGraph(graph, {
        changedFeatureIds: [],
        previousResults: [succeeded(featureIds.b, "7")],
        evaluate,
      }),
    ).resolves.toMatchObject({
      ok: false,
      diagnostic: { code: "invalid-previous-feature-result" },
    })
    await expect(
      evaluateFeatureGraph(graph, {
        changedFeatureIds: [],
        previousResults: [
          { featureId: featureIds.a, status: "blocked", blockedBy: [featureIds.b] },
        ],
        evaluate,
      }),
    ).resolves.toMatchObject({
      ok: false,
      diagnostic: { code: "invalid-previous-feature-result" },
    })
  })
})
