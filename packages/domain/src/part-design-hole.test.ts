import { describe, expect, it } from "bun:test"
import { featureRecordSchema } from "./feature-graph"
import { featureIdSchema } from "./identifiers"
import {
  expectedHoleDependencyIds,
  holeFeatureParametersSchema,
  holeFeatureParametersV5Schema,
  holeFeatureType,
  holeFeatureTypeHandler,
  holeFeatureTypeHandlerV2,
  holeFeatureTypeHandlerV5,
  holeFeatureTypeV2,
  readHoleBodyTarget,
  readHoleFeatureParameters,
} from "./part-design-hole"
import { topoRefSchema } from "./topology"
import { createAngleQuantity, createLengthQuantity, createScalarQuantity } from "./units"
import { evaluateVariableDefinitions } from "./variables"

const sketchId = "0195b5ac-b220-7a2c-8c33-67a36a7f3201"
const pointA = "0195b5ac-b220-7a2c-8c33-67a36a7f3211"
const pointB = "0195b5ac-b220-7a2c-8c33-67a36a7f3212"
const featureId = "0195b5ac-b220-7a2c-8c33-67a36a7f3301"
const targetId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3302")
const supportId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3303")

function parameters(overrides: Record<string, unknown> = {}) {
  return {
    sketchId,
    pointIds: [pointB, pointA],
    diameter: createLengthQuantity(8, "mm", "#diameter"),
    direction: "forward" as const,
    extent: "blind" as const,
    depth: createLengthQuantity(12, "mm", "#depth"),
    ...overrides,
  }
}

function feature(overrides: Record<string, unknown> = {}) {
  return featureRecordSchema.parse({
    schemaVersion: 0,
    id: featureId,
    type: holeFeatureType.type,
    parameters: parameters(),
    dependencies: [],
    references: [],
    suppressed: false,
    ...overrides,
  })
}

function supportReference(owner: string) {
  return topoRefSchema.parse({
    schemaVersion: 0,
    featureId: owner,
    kind: "face",
    semanticRole: "support.face",
    signature: {
      kind: "face",
      geometryClass: "PLANE",
      measure: 1,
      centroid: [0, 0, 0],
      bounds: { min: [0, 0, 0], max: [1, 1, 0] },
      boundaryCount: 4,
      adjacentGeometryClasses: [],
    },
  })
}

describe("sketch-point hole contract", () => {
  const patternDirection = {
    count: createScalarQuantity(3, "#copies"),
    pitch: createLengthQuantity(20, "mm", "#pitch"),
    angle: createAngleQuantity(0, "deg"),
  }
  const patternedHole = parameters({
    pointIds: [pointA],
    diameter: createLengthQuantity(8),
    depth: createLengthQuantity(12),
    targetBody: { schemaVersion: 0, featureId: targetId, outputRole: "result" },
    treatment: { kind: "simple" },
    tipAngle: createAngleQuantity(180, "deg"),
    pattern: { first: patternDirection },
  })

  it("resolves pattern expressions and revalidates the resulting layout", () => {
    const resolve = (copies: number, pitch: number) =>
      holeFeatureTypeHandlerV5.resolveParameters?.(
        patternedHole,
        new Map([
          ["copies", { dimension: "scalar", value: copies }],
          ["pitch", { dimension: "length", value: pitch }],
        ]),
      )
    expect(resolve(4, 25)).toMatchObject({
      ok: true,
      parameters: {
        pattern: {
          first: {
            count: { value: 4, source: { expression: "#copies" } },
            pitch: { value: 25, source: { expression: "#pitch" } },
          },
        },
      },
    })
    expect(resolve(2.5, 25)).toMatchObject({
      ok: false,
      diagnostic: { issues: [{ path: "pattern.first.count" }] },
    })
    expect(resolve(4, 0)).toMatchObject({
      ok: false,
      diagnostic: { issues: [{ path: "pattern.first.pitch" }] },
    })
  })

  it("requires one seed, distinct directions, and a bounded total number of holes", () => {
    expect(holeFeatureParametersV5Schema.safeParse(patternedHole).success).toBe(true)
    expect(
      holeFeatureParametersV5Schema.safeParse({ ...patternedHole, pointIds: [pointA, pointB] })
        .success,
    ).toBe(false)
    expect(
      holeFeatureParametersV5Schema.safeParse({
        ...patternedHole,
        pattern: { first: patternDirection, second: patternDirection },
      }).success,
    ).toBe(false)
    expect(
      holeFeatureParametersV5Schema.safeParse({
        ...patternedHole,
        pattern: {
          first: patternDirection,
          second: {
            ...patternDirection,
            angle: createAngleQuantity(90, "deg"),
            count: createScalarQuantity(35),
          },
        },
      }).success,
    ).toBe(false)
  })

  it("canonicalizes point IDs and accepts blind and through-all extents", () => {
    const parsed = holeFeatureParametersSchema.parse(parameters())
    expect(parsed.pointIds).toEqual<unknown>([pointA, pointB])
    expect(
      holeFeatureParametersSchema.parse({
        ...(({ depth: _, ...rest }) => rest)(parameters()),
        extent: "through-all",
      }).extent,
    ).toEqual("through-all")
  })

  it("rejects duplicate points, invalid bounds, and a depth on through-all", () => {
    expect(
      holeFeatureParametersSchema.safeParse({ ...parameters(), pointIds: [pointA, pointA] })
        .success,
    ).toBe(false)
    expect(
      holeFeatureParametersSchema.safeParse({
        ...parameters(),
        diameter: createLengthQuantity(1_000_001),
      }).success,
    ).toBe(false)
    expect(
      holeFeatureParametersSchema.safeParse({
        ...parameters(),
        extent: "through-all",
        depth: createLengthQuantity(4),
      }).success,
    ).toBe(false)
    expect(holeFeatureParametersSchema.safeParse({ ...parameters(), pointIds: [] }).success).toBe(
      false,
    )
    expect(
      holeFeatureParametersSchema.safeParse({
        ...parameters(),
        pointIds: Array.from(
          { length: 257 },
          (_, index) =>
            `0195b5ac-b220-7a2c-8c33-67a36a${(4000 + index).toString(16).padStart(6, "0")}`,
        ),
      }).success,
    ).toBe(false)
    expect(
      holeFeatureParametersSchema.safeParse({
        ...parameters(),
        diameter: createLengthQuantity(0),
      }).success,
    ).toBe(false)
    expect(
      holeFeatureParametersSchema.safeParse({
        ...parameters(),
        depth: createLengthQuantity(-1),
      }).success,
    ).toBe(false)
    expect(
      holeFeatureParametersSchema.safeParse({ ...parameters(), direction: "sideways" }).success,
    ).toBe(false)
  })

  it("requires an exact feature type when reading parameters", () => {
    expect(readHoleFeatureParameters(feature())).not.toBeNull()
    expect(
      readHoleFeatureParameters(
        feature({
          type: holeFeatureTypeV2.type,
          parameters: {
            ...parameters(),
            targetBody: { schemaVersion: 0, featureId: targetId, outputRole: "result" },
          },
        }),
      ),
    ).not.toBeNull()
    expect(
      readHoleFeatureParameters(
        feature({ type: { ...holeFeatureType.type, moduleVersion: "0.2.0" } }),
      ),
    ).toBeNull()
    expect(
      readHoleFeatureParameters(
        feature({ type: { ...holeFeatureType.type, moduleId: "org.vibeshape.other" } }),
      ),
    ).toBeNull()
  })

  it("resolves length expressions and rejects unknown variables and dimensions", () => {
    const variables = evaluateVariableDefinitions([
      {
        schemaVersion: 0,
        id: "0195b5ac-b220-7a2c-8c33-67a36a7f3401",
        name: "diameter",
        expression: "8 mm",
      },
      {
        schemaVersion: 0,
        id: "0195b5ac-b220-7a2c-8c33-67a36a7f3402",
        name: "depth",
        expression: "12 mm",
      },
    ])
    expect(variables.ok).toBe(true)
    if (!variables.ok) return
    const resolved = holeFeatureTypeHandler.resolveParameters?.(
      parameters(),
      variables.valuesByName,
    )
    expect(resolved).toMatchObject({ ok: true })
    expect(holeFeatureTypeHandler.contentParameters(parameters())).toMatchObject({
      diameter: 8,
      depth: 12,
      extent: "blind",
      pointIds: [pointA, pointB],
    })
    expect(
      holeFeatureTypeHandler.resolveParameters?.(
        parameters({ diameter: createLengthQuantity(8, "mm", "#missing") }),
        variables.valuesByName,
      ),
    ).toMatchObject({ ok: false })
    expect(
      holeFeatureTypeHandler.resolveParameters?.(
        parameters({ diameter: createLengthQuantity(8, "mm", "-1 mm") }),
        variables.valuesByName,
      ),
    ).toMatchObject({ ok: false })
    expect(
      holeFeatureTypeHandler.resolveParameters?.(
        parameters({ diameter: createLengthQuantity(8, "mm", "1000001 mm") }),
        variables.valuesByName,
      ),
    ).toMatchObject({ ok: false })
    const authored = parameters()
    const failed = holeFeatureTypeHandler.resolveParameters?.(
      authored,
      new Map([["depth", { dimension: "angle" as const, value: 1 }]]),
    )
    expect(failed).toMatchObject({ ok: false })
    expect(authored).toEqual(parameters())
    expect(
      holeFeatureTypeHandler.resolveParameters?.(
        parameters({ diameter: createLengthQuantity(8, "mm", "90 deg") }),
        variables.valuesByName,
      ),
    ).toMatchObject({ ok: false })
  })

  it("orders target and distinct support dependencies", () => {
    expect(expectedHoleDependencyIds(targetId, supportId)).toEqual([targetId, supportId])
    expect(expectedHoleDependencyIds(targetId, targetId)).toEqual([targetId])
    expect(holeFeatureTypeHandler.validateFeature?.(feature({ dependencies: [] }))).toMatchObject([
      { path: "dependencies" },
    ])
    expect(holeFeatureTypeHandler.validateFeature?.(feature({ dependencies: [targetId] }))).toEqual(
      [],
    )
    expect(
      holeFeatureTypeHandler.validateFeature?.(feature({ dependencies: [supportId, targetId] })),
    ).toMatchObject([{ path: "dependencies" }])
  })

  it("validates version 2 body targets and keeps target roles out of content parameters", () => {
    const targetBody = {
      schemaVersion: 0 as const,
      featureId: targetId,
      outputRole: "pattern.instance.1",
    }
    const v2 = feature({
      type: holeFeatureTypeV2.type,
      parameters: { ...parameters(), targetBody },
      dependencies: [targetId],
    })
    expect(readHoleBodyTarget(v2)).toEqual(targetBody)
    const throughAllParameters = (({ depth: _, ...rest }) => rest)({
      ...parameters({ extent: "through-all" }),
      targetBody,
    })
    const throughAll = feature({
      type: holeFeatureTypeV2.type,
      parameters: throughAllParameters,
      dependencies: [targetId],
    })
    expect(readHoleBodyTarget(throughAll)).toEqual(targetBody)
    expect(holeFeatureTypeHandlerV2.validateFeature?.(throughAll)).toEqual([])
    expect(holeFeatureTypeHandlerV2.validateFeature?.(v2)).toEqual([])
    expect(holeFeatureTypeHandlerV2.contentParameters(v2.parameters)).not.toHaveProperty(
      "targetBody",
    )
    expect(
      holeFeatureTypeHandlerV2.validateFeature?.(
        feature({
          type: holeFeatureTypeV2.type,
          parameters: { ...parameters(), targetBody: { ...targetBody, featureId: supportId } },
          dependencies: [targetId],
        }),
      ),
    ).toMatchObject([{ path: "parameters.targetBody.featureId" }])
    expect(
      holeFeatureTypeHandlerV2.validateFeature?.({
        ...v2,
        references: [supportReference(targetId)],
      }),
    ).toMatchObject([{ path: "parameters.targetBody.outputRole" }])
  })

  it("rejects malformed body roles and resolves version 2 expressions", () => {
    expect(
      holeFeatureTypeV2.type &&
        holeFeatureTypeHandlerV2.parametersSchema.safeParse({
          ...parameters(),
          targetBody: { schemaVersion: 0, featureId: targetId, outputRole: "Bad Role" },
        }).success,
    ).toBe(false)
    const variables = evaluateVariableDefinitions([
      {
        schemaVersion: 0,
        id: "0195b5ac-b220-7a2c-8c33-67a36a7f3401",
        name: "diameter",
        expression: "8 mm",
      },
      {
        schemaVersion: 0,
        id: "0195b5ac-b220-7a2c-8c33-67a36a7f3402",
        name: "depth",
        expression: "12 mm",
      },
    ])
    if (!variables.ok) return
    expect(
      holeFeatureTypeHandlerV2.resolveParameters?.(
        {
          ...parameters({ diameter: createLengthQuantity(8, "mm", "#diameter") }),
          targetBody: { schemaVersion: 0, featureId: targetId, outputRole: "result" },
        },
        variables.valuesByName,
      ),
    ).toMatchObject({ ok: true })
  })
})

describe("counterbore and countersink authored intent", () => {
  it("keeps old schemas strict and validates recess geometry", async () => {
    const { holeFeatureParametersV3Schema, holeFeatureTypeV3 } = await import("./part-design-hole")
    const { createAngleQuantity } = await import("./units")
    const base = {
      ...parameters(),
      targetBody: { schemaVersion: 0, featureId: targetId, outputRole: "result" },
    }
    const counterbore = {
      kind: "counterbore",
      diameter: createLengthQuantity(14),
      depth: createLengthQuantity(3),
    }
    const countersink = {
      kind: "countersink",
      diameter: createLengthQuantity(14),
      angle: createAngleQuantity(90, "deg"),
    }
    for (const treatment of [counterbore, countersink]) {
      const value = holeFeatureParametersV3Schema.parse({ ...base, treatment })
      const record = feature({
        type: holeFeatureTypeV3.type,
        parameters: value,
        dependencies: [targetId],
      })
      expect(readHoleFeatureParameters(record)).toEqual(value)
      expect(readHoleBodyTarget(record)).toEqual<unknown>(base.targetBody)
      expect(holeFeatureParametersSchema.safeParse(value).success).toBe(false)
    }
    expect(
      holeFeatureParametersV3Schema.safeParse({
        ...base,
        treatment: { ...counterbore, diameter: base.diameter },
      }).success,
    ).toBe(false)
    expect(
      holeFeatureParametersV3Schema.safeParse({
        ...base,
        treatment: { ...counterbore, depth: base.depth },
      }).success,
    ).toBe(false)
    expect(
      holeFeatureParametersV3Schema.safeParse({
        ...base,
        treatment: { ...countersink, angle: createAngleQuantity(0, "deg") },
      }).success,
    ).toBe(false)
    expect(
      holeFeatureParametersV3Schema.safeParse({
        ...base,
        depth: createLengthQuantity(2),
        treatment: countersink,
      }).success,
    ).toBe(false)
  })

  it("resolves recess expressions and fails closed when they consume the blind depth", async () => {
    const { holeFeatureTypeHandlerV3 } = await import("./part-design-hole")
    const value = {
      ...parameters(),
      targetBody: { schemaVersion: 0, featureId: targetId, outputRole: "result" },
      treatment: {
        kind: "counterbore",
        diameter: createLengthQuantity(14, "mm", "#recess"),
        depth: createLengthQuantity(3, "mm", "#recessDepth"),
      },
    }
    const vars = new Map([
      ["diameter", { dimension: "length" as const, value: 8 }],
      ["depth", { dimension: "length" as const, value: 12 }],
      ["recess", { dimension: "length" as const, value: 16 }],
      ["recessDepth", { dimension: "length" as const, value: 4 }],
    ])
    const resolved = holeFeatureTypeHandlerV3.resolveParameters?.(value, vars)
    expect(resolved).toMatchObject({
      ok: true,
      parameters: { treatment: { diameter: { value: 16 }, depth: { value: 4 } } },
    })
    vars.set("recessDepth", { dimension: "length", value: 12 })
    expect(holeFeatureTypeHandlerV3.resolveParameters?.(value, vars)).toMatchObject({
      ok: false,
      diagnostic: { code: "invalid-hole-recess" },
    })
  })
})

describe("blind drill-point intent", () => {
  const targetBody = { schemaVersion: 0, featureId: targetId, outputRole: "result" }
  async function drill() {
    const module = await import("./part-design-hole")
    const { createAngleQuantity } = await import("./units")
    return { ...module, createAngleQuantity }
  }

  it("keeps saved v1-v3 records on their schemas and requires v4 for a tip angle", async () => {
    const {
      authoredHoleFeatureType,
      createAngleQuantity,
      holeFeatureParametersV3Schema,
      holeFeatureParametersV4Schema,
      holeFeatureTypeV3,
      holeFeatureTypeV4,
    } = await drill()
    const v3 = { ...parameters(), targetBody, treatment: { kind: "simple" } }
    const v4 = { ...v3, tipAngle: createAngleQuantity(118, "deg") }
    expect(holeFeatureParametersV3Schema.safeParse(v4).success).toBe(false)
    expect(holeFeatureParametersV4Schema.safeParse(v4).success).toBe(true)
    const legacy = feature({
      type: holeFeatureTypeV3.type,
      parameters: v3,
      dependencies: [targetId],
    })
    expect(readHoleFeatureParameters(legacy)).toEqual(holeFeatureParametersV3Schema.parse(v3))
    expect(holeFeatureType.type.schemaVersion).toBe(1)
    expect(authoredHoleFeatureType(null, parameters())).toEqual(holeFeatureType.type)
    expect(authoredHoleFeatureType(null, { targetBody })).toEqual(holeFeatureTypeV2.type)
    expect(authoredHoleFeatureType(null, v3)).toEqual(holeFeatureTypeV3.type)
    expect(authoredHoleFeatureType(null, v4)).toEqual(holeFeatureTypeV4.type)
    expect(authoredHoleFeatureType(holeFeatureTypeV4.type, v3)).toEqual(holeFeatureTypeV4.type)
    const scoped = { ...parameters(), targetBody }
    expect(authoredHoleFeatureType(holeFeatureTypeV3.type, scoped)).toEqual(holeFeatureTypeV3.type)
    expect(authoredHoleFeatureType(holeFeatureTypeV3.type, v4)).toEqual(holeFeatureTypeV4.type)
    expect(authoredHoleFeatureType(holeFeatureTypeV4.type, scoped)).toEqual(holeFeatureTypeV4.type)
    expect(authoredHoleFeatureType(holeFeatureTypeV2.type, scoped)).toEqual(holeFeatureTypeV2.type)
    expect(authoredHoleFeatureType(holeFeatureTypeV2.type, parameters())).toEqual(
      holeFeatureType.type,
    )
  })

  it.each([
    [59, false],
    [60, true],
    [118, true],
    [180, true],
    [181, false],
  ])("bounds a %i degree tip angle", async (degrees, valid) => {
    const { createAngleQuantity, holeFeatureParametersV4Schema } = await drill()
    expect(
      holeFeatureParametersV4Schema.safeParse({
        ...parameters(),
        targetBody,
        treatment: { kind: "simple" },
        tipAngle: createAngleQuantity(degrees, "deg"),
      }).success,
    ).toBe(valid)
  })

  it("rejects a drill point on a through-all hole", async () => {
    const { createAngleQuantity, holeFeatureParametersV4Schema } = await drill()
    const { depth: _depth, ...throughAll } = parameters({ extent: "through-all" })
    expect(
      holeFeatureParametersV4Schema.safeParse({
        ...throughAll,
        extent: "through-all",
        targetBody,
        treatment: { kind: "simple" },
        tipAngle: createAngleQuantity(118, "deg"),
      }).success,
    ).toBe(false)
    expect(
      holeFeatureParametersV4Schema.safeParse({
        ...throughAll,
        extent: "through-all",
        targetBody,
        treatment: { kind: "simple" },
      }).success,
    ).toBe(true)
  })

  it("resolves the tip angle expression into hashed radians and fails closed outside bounds", async () => {
    const { createAngleQuantity, holeFeatureParametersV4Schema, holeFeatureTypeHandlerV4 } =
      await drill()
    const value = {
      ...parameters(),
      targetBody,
      treatment: {
        kind: "counterbore",
        diameter: createLengthQuantity(14),
        depth: createLengthQuantity(3),
      },
      tipAngle: createAngleQuantity(118, "deg", "#tip"),
    }
    const variables = (tip: number) =>
      new Map([
        ["diameter", { dimension: "length" as const, value: 8 }],
        ["depth", { dimension: "length" as const, value: 12 }],
        ["tip", { dimension: "angle" as const, value: tip }],
      ])
    const resolved = holeFeatureTypeHandlerV4.resolveParameters?.(value, variables(Math.PI / 2))
    if (!resolved?.ok) throw new Error("Expected the drill point to resolve.")
    const resolvedParameters = holeFeatureParametersV4Schema.parse(resolved.parameters)
    expect(holeFeatureTypeHandlerV4.contentParameters?.(resolvedParameters)).toMatchObject({
      extent: "blind",
      depth: 12,
      treatment: { kind: "counterbore", diameter: 14, depth: 3 },
      tipAngle: Math.PI / 2,
    })
    expect(holeFeatureTypeHandlerV4.resolveParameters?.(value, variables(0.5))).toMatchObject({
      ok: false,
      diagnostic: { issues: [{ path: "tipAngle" }] },
    })
    expect(
      holeFeatureTypeHandlerV4.validateFeature?.(
        feature({
          type: holeFeatureTypeHandlerV4.type,
          parameters: value,
          dependencies: [targetId],
        }),
      ),
    ).toEqual([])
  })
})
