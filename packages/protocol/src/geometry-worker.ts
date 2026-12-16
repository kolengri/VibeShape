import { isArray, isNaNValue, isNumber, isPlainObject, isString } from "is-what"
import { z } from "zod"
import {
  surfaceTextureMeshLayersSchema,
  surfaceTextureMeshSchema,
  surfaceTextureQualitySchema,
  surfaceTextureStatisticsSchema,
} from "./surface-texture"

export const GEOMETRY_PROTOCOL_VERSION = 18 as const
export const MAX_ANALYTICAL_LOFT_SECTIONS = 24

const finiteNumberSchema = z.number().finite()
const uuidV7Pattern = /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/
const reverseDnsPattern = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*(?:\.[a-z][a-z0-9]*(?:-[a-z0-9]+)*)+$/
const semverPattern =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/
const featureIdSchema = z
  .string()
  .regex(uuidV7Pattern, "Feature IDs must be lowercase UUIDv7 values.")
const sketchIdSchema = z
  .string()
  .regex(uuidV7Pattern, "Sketch IDs must be lowercase UUIDv7 values.")
const sketchEntityIdSchema = z
  .string()
  .regex(uuidV7Pattern, "Sketch entity IDs must be lowercase UUIDv7 values.")
const technicalIdentifierSchema = z
  .string()
  .min(3)
  .max(128)
  .regex(reverseDnsPattern, "Technical identifiers must use a lowercase dotted namespace.")
const moduleVersionSchema = z
  .string()
  .regex(semverPattern, "Module versions must be exact semantic versions.")
export const sha256Schema = z.string().regex(/^[0-9a-f]{64}$/, "Expected a SHA-256 digest.")
const cadLengthSchema = finiteNumberSchema.min(0.001).max(100_000)
const cadCoordinateSchema = finiteNumberSchema.min(-100_000).max(100_000)
const meshToleranceSchema = finiteNumberSchema.min(0.001).max(10)
const nonNegativeIntegerSchema = z.number().int().nonnegative().safe()
const identifierSchema = z.string().trim().min(1).max(128)
export const MAX_TOPOLOGY_DISPLAY_POLYLINE_POINTS = 65_536
/** Aggregate pole budget for fitted non-analytical edge chains in one topology snapshot. */
export const MAX_TOPOLOGY_BEZIER_CHAIN_POLES = 65_536
/** Published chain fits never exceed this parametric deviation from the native edge. */
export const TOPOLOGY_BEZIER_CHAIN_TOLERANCE_MM = 1e-4
export const MAX_TOPOLOGY_BEZIER_CHAIN_SEGMENTS = 64
/** OCCT edge classes without an exact sketch entity; they publish fitted Bezier chains. */
export const NON_ANALYTICAL_EDGE_GEOMETRY_CLASSES = [
  "BEZIER_CURVE",
  "BSPLINE_CURVE",
  "HYPERBOLA",
  "PARABOLA",
  "OFFSET_CURVE",
  "OTHER_CURVE",
] as const
const vector3Schema = z.tuple([cadCoordinateSchema, cadCoordinateSchema, cadCoordinateSchema])
const vector2Schema = z.tuple([cadCoordinateSchema, cadCoordinateSchema])
const positiveVector3Schema = z.tuple([cadLengthSchema, cadLengthSchema, cadLengthSchema])
const placementAngleSchema = finiteNumberSchema.min(-2 * Math.PI).max(2 * Math.PI)
export const mirrorFeatureContentParametersSchema = z
  .object({ plane: z.enum(["XY", "XZ", "YZ"]) })
  .strict()
export type MirrorFeatureContentParameters = z.infer<typeof mirrorFeatureContentParametersSchema>
export const mirrorFeatureContentParametersV2Schema = mirrorFeatureContentParametersSchema
  .extend({ offset: cadCoordinateSchema, preserveSource: z.boolean() })
  .strict()
export type MirrorFeatureContentParametersV2 = z.infer<
  typeof mirrorFeatureContentParametersV2Schema
>
export const splitFeatureContentParametersSchema = z
  .object({ plane: z.enum(["XY", "XZ", "YZ"]), offset: cadCoordinateSchema })
  .strict()
export type SplitFeatureContentParameters = z.infer<typeof splitFeatureContentParametersSchema>
export const SPLIT_OUTPUT_ROLES = ["split.negative", "split.positive"] as const
const patternContentCommon = {
  count: z.number().int().min(2).max(256),
  axis: z.enum(["X", "Y", "Z"]),
}
export const patternFeatureContentParametersSchema = z.discriminatedUnion("kind", [
  z
    .object({
      ...patternContentCommon,
      kind: z.literal("linear"),
      spacing: cadCoordinateSchema.refine((value) => value !== 0),
    })
    .strict()
    .refine(
      ({ count, spacing }) => Math.abs((count - 1) * spacing) <= 100_000,
      "Linear pattern total displacement must remain within 100,000 mm.",
    ),
  z
    .object({
      ...patternContentCommon,
      kind: z.literal("circular"),
      angle: placementAngleSchema.refine((value) => value !== 0),
      center: vector3Schema,
    })
    .strict(),
])
export type PatternFeatureContentParameters = z.infer<typeof patternFeatureContentParametersSchema>
export function patternContentOutputRoles(count: number): readonly string[] {
  const validated = patternContentCommon.count.parse(count)
  return Array.from({ length: validated }, (_, index) => `pattern.instance.${index}`)
}
export const placementFeatureContentParametersSchema = z
  .object({
    translation: vector3Schema,
    rotation: z.tuple([placementAngleSchema, placementAngleSchema, placementAngleSchema]),
  })
  .strict()
export type PlacementFeatureContentParameters = z.infer<
  typeof placementFeatureContentParametersSchema
>
const compoundOutputRoleSchema = z
  .string()
  .regex(/^body\.[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/)
export const compoundFeatureContentParametersSchema = z
  .object({
    outputRoles: z
      .array(compoundOutputRoleSchema)
      .min(2)
      .max(8)
      .refine(
        (roles) => new Set(roles).size === roles.length,
        "Compound output slot identities must be unique.",
      ),
  })
  .strict()
export type CompoundFeatureContentParameters = z.infer<
  typeof compoundFeatureContentParametersSchema
>
export const unionFeatureContentParametersSchema = z.object({}).strict()
const topologyVector3Schema = z.tuple([finiteNumberSchema, finiteNumberSchema, finiteNumberSchema])

function vectorDot(
  left: readonly [number, number, number],
  right: readonly [number, number, number],
) {
  return left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

function vectorCross(
  left: readonly [number, number, number],
  right: readonly [number, number, number],
) {
  return [
    left[1] * right[2] - left[2] * right[1],
    left[2] * right[0] - left[0] * right[2],
    left[0] * right[1] - left[1] * right[0],
  ] as const
}

function normalizedVector(vector: readonly [number, number, number]) {
  return Math.abs(Math.hypot(...vector) - 1) <= 1e-6
}

function vectorsMatch(
  left: readonly [number, number, number],
  right: readonly [number, number, number],
) {
  return Math.hypot(left[0] - right[0], left[1] - right[1], left[2] - right[2]) <= 1e-6
}

export const extrusionFrameSchema = z
  .object({
    origin: vector3Schema,
    xAxis: vector3Schema,
    yAxis: vector3Schema,
    normal: vector3Schema,
  })
  .strict()
  .superRefine((frame, context) => {
    const axes = [frame.xAxis, frame.yAxis, frame.normal]
    if (axes.some((axis) => !normalizedVector(axis))) {
      context.addIssue({ code: "custom", message: "Extrusion frame axes must be normalized." })
      return
    }
    if (
      Math.abs(vectorDot(frame.xAxis, frame.yAxis)) > 1e-6 ||
      Math.abs(vectorDot(frame.xAxis, frame.normal)) > 1e-6 ||
      Math.abs(vectorDot(frame.yAxis, frame.normal)) > 1e-6
    ) {
      context.addIssue({ code: "custom", message: "Extrusion frame axes must be orthogonal." })
      return
    }
    if (vectorDot(vectorCross(frame.xAxis, frame.yAxis), frame.normal) < 1 - 1e-6) {
      context.addIssue({ code: "custom", message: "Extrusion frame must be right-handed." })
    }
  })

const referenceUnitDirectionSchema = topologyVector3Schema.refine(
  (value) => Math.abs(Math.hypot(...value) - 1) <= 1e-8,
  "Reference direction must be normalized.",
)
const referenceContentSupport = {
  supportInputIndex: z.union([z.literal(0), z.literal(1)]).optional(),
}
const referencePlaneContentParametersSchema = z
  .object({
    planeOrigin: vector3Schema,
    planeNormal: referenceUnitDirectionSchema,
    ...referenceContentSupport,
  })
  .strict()
export const mirrorFeatureContentParametersV3Schema = referencePlaneContentParametersSchema
  .extend({ offset: cadCoordinateSchema, preserveSource: z.boolean() })
  .strict()
export type MirrorFeatureContentParametersV3 = z.infer<
  typeof mirrorFeatureContentParametersV3Schema
>
export const splitFeatureContentParametersV2Schema = referencePlaneContentParametersSchema
  .extend({ offset: cadCoordinateSchema })
  .strict()
export type SplitFeatureContentParametersV2 = z.infer<typeof splitFeatureContentParametersV2Schema>
const referencePatternContentCommon = {
  count: patternContentCommon.count,
  axisOrigin: vector3Schema,
  axisDirection: referenceUnitDirectionSchema,
  ...referenceContentSupport,
}
export const patternFeatureContentParametersV2Schema = z.discriminatedUnion("kind", [
  z
    .object({
      ...referencePatternContentCommon,
      kind: z.literal("linear"),
      spacing: cadCoordinateSchema.refine((value) => value !== 0),
    })
    .strict()
    .refine(
      ({ count, spacing }) => Math.abs((count - 1) * spacing) <= 100_000,
      "Linear pattern total displacement must remain within 100,000 mm.",
    ),
  z
    .object({
      ...referencePatternContentCommon,
      kind: z.literal("circular"),
      angle: placementAngleSchema.refine((value) => value !== 0),
    })
    .strict(),
])
export type PatternFeatureContentParametersV2 = z.infer<
  typeof patternFeatureContentParametersV2Schema
>

export const boxFeatureContentParametersSchema = z
  .object({
    width: cadLengthSchema,
    depth: cadLengthSchema,
    height: cadLengthSchema,
    centered: z.boolean(),
    origin: vector3Schema.default([0, 0, 0]),
  })
  .strict()

export const cylinderFeatureContentParametersSchema = z
  .object({
    radius: cadLengthSchema,
    height: cadLengthSchema,
    centered: z.boolean(),
    origin: vector3Schema.default([0, 0, 0]),
  })
  .strict()

function radialPrimitiveWithinWorkspace(
  origin: readonly [number, number, number],
  radius: number,
  minimumZ: number,
  maximumZ: number,
) {
  return [
    Math.abs(origin[0]) + radius,
    Math.abs(origin[1]) + radius,
    Math.abs(minimumZ),
    Math.abs(maximumZ),
  ].every((value) => value <= 100_000)
}

export const sphereFeatureContentParametersSchema = z
  .object({ radius: cadLengthSchema, origin: vector3Schema.default([0, 0, 0]) })
  .strict()
  .refine(
    ({ radius, origin }) =>
      radialPrimitiveWithinWorkspace(origin, radius, origin[2] - radius, origin[2] + radius),
    "Sphere dimensions and placement must remain within the 100000 mm workspace.",
  )

export const coneFeatureContentParametersSchema = z
  .object({
    radius: cadLengthSchema,
    height: cadLengthSchema,
    centered: z.boolean(),
    origin: vector3Schema.default([0, 0, 0]),
  })
  .strict()
  .refine(({ radius, height, centered, origin }) => {
    const minimumZ = origin[2] - (centered ? height / 2 : 0)
    return radialPrimitiveWithinWorkspace(origin, radius, minimumZ, minimumZ + height)
  }, "Cone dimensions and placement must remain within the 100000 mm workspace.")

/** Cone version 2: zero top radius is the pointed apex, otherwise an exact frustum. */
export const coneFeatureContentParametersV2Schema = z
  .object({
    radius: cadLengthSchema,
    topRadius: z.union([z.literal(0), cadLengthSchema]),
    height: cadLengthSchema,
    centered: z.boolean(),
    origin: vector3Schema.default([0, 0, 0]),
  })
  .strict()
  .refine(({ radius, topRadius }) => radius !== topRadius, {
    path: ["topRadius"],
    message: "A truncated cone requires a top radius that differs from its base radius.",
  })
  .refine(({ radius, topRadius, height, centered, origin }) => {
    const minimumZ = origin[2] - (centered ? height / 2 : 0)
    return radialPrimitiveWithinWorkspace(
      origin,
      Math.max(radius, topRadius),
      minimumZ,
      minimumZ + height,
    )
  }, "Cone dimensions and placement must remain within the 100000 mm workspace.")

export const pyramidFeatureContentParametersSchema = z
  .object({
    sides: z.number().int().min(3).max(64),
    radius: cadLengthSchema,
    height: cadLengthSchema,
    centered: z.boolean(),
    origin: vector3Schema.default([0, 0, 0]),
  })
  .strict()
  .refine(({ radius, height, centered, origin }) => {
    const minimumZ = origin[2] - (centered ? height / 2 : 0)
    return radialPrimitiveWithinWorkspace(origin, radius, minimumZ, minimumZ + height)
  }, "Pyramid dimensions and placement must remain within the 100000 mm workspace.")

export const torusFeatureContentParametersSchema = z
  .object({
    majorRadius: cadLengthSchema,
    minorRadius: cadLengthSchema,
    origin: vector3Schema.default([0, 0, 0]),
  })
  .strict()
  .refine(({ majorRadius, minorRadius }) => majorRadius > minorRadius, {
    path: ["minorRadius"],
    message: "A ring torus requires majorRadius greater than minorRadius.",
  })
  .refine(
    ({ majorRadius, minorRadius, origin }) =>
      radialPrimitiveWithinWorkspace(
        origin,
        majorRadius + minorRadius,
        origin[2] - minorRadius,
        origin[2] + minorRadius,
      ),
    "Torus dimensions and placement must remain within the 100000 mm workspace.",
  )

const holeExtentSchema = z.enum(["blind", "through-all"])

function canonicalHoleCenters(centers: readonly (readonly [number, number, number])[]) {
  return centers.every((current, index) => {
    const previous = centers[index - 1]
    if (!previous) return true
    const order = previous[0] - current[0] || previous[1] - current[1] || previous[2] - current[2]
    return order < 0
  })
}

export const holeFeatureContentParametersSchema = z
  .object({
    frame: extrusionFrameSchema,
    centers: z.array(vector3Schema).min(1).max(256).refine(canonicalHoleCenters, {
      message: "Hole centers must be unique and in canonical coordinate order.",
    }),
    diameter: finiteNumberSchema.positive().max(1_000_000),
    direction: z.enum(["forward", "reverse"]),
    extent: holeExtentSchema,
    depth: finiteNumberSchema.positive().max(1_000_000).optional(),
    supportInputIndex: z.number().int().min(0).max(1).optional(),
  })
  .strict()
  .superRefine((parameters, context) => {
    if (parameters.extent === "blind" && parameters.depth === undefined) {
      context.addIssue({ code: "custom", path: ["depth"], message: "Blind holes require depth." })
    }
    if (parameters.extent === "through-all" && parameters.depth !== undefined) {
      context.addIssue({
        code: "custom",
        path: ["depth"],
        message: "Through-all holes must not declare depth.",
      })
    }
  })

export const holeTreatmentContentSchema = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("simple") }).strict(),
  z
    .object({
      kind: z.literal("counterbore"),
      diameter: finiteNumberSchema.positive().max(1_000_000),
      depth: finiteNumberSchema.positive().max(1_000_000),
    })
    .strict(),
  z
    .object({
      kind: z.literal("countersink"),
      diameter: finiteNumberSchema.positive().max(1_000_000),
      angle: finiteNumberSchema.min(Math.PI / 18).max((17 * Math.PI) / 18),
    })
    .strict(),
])
function holeRecessContentIssues(
  parameters: Readonly<{
    diameter: number
    extent: "blind" | "through-all"
    depth?: number | undefined
    treatment: z.infer<typeof holeTreatmentContentSchema>
  }>,
  context: z.RefinementCtx,
) {
  const treatment = parameters.treatment
  if (treatment.kind === "simple") return
  if (treatment.diameter <= parameters.diameter)
    context.addIssue({
      code: "custom",
      path: ["treatment", "diameter"],
      message: "The recess diameter must be larger than the hole diameter.",
    })
  const recessDepth =
    treatment.kind === "counterbore"
      ? treatment.depth
      : (treatment.diameter - parameters.diameter) / (2 * Math.tan(treatment.angle / 2))
  if (parameters.extent === "blind" && recessDepth >= (parameters.depth ?? 0))
    context.addIssue({
      code: "custom",
      path: ["treatment"],
      message: "The recess must leave a positive cylindrical depth.",
    })
}
export const holeFeatureContentParametersV3Schema = holeFeatureContentParametersSchema
  .extend({ treatment: holeTreatmentContentSchema })
  .superRefine(holeRecessContentIssues)

/** Version 4 blind holes carry a drill-point included angle in radians; PI is a flat bottom. */
export const holeFeatureContentParametersV4Schema = holeFeatureContentParametersSchema
  .extend({
    treatment: holeTreatmentContentSchema,
    tipAngle: finiteNumberSchema
      .min(Math.PI / 3 - 1e-12)
      .max(Math.PI + 1e-12)
      .optional(),
  })
  .superRefine((parameters, context) => {
    holeRecessContentIssues(parameters, context)
    if ((parameters.extent === "blind") !== (parameters.tipAngle !== undefined))
      context.addIssue({
        code: "custom",
        path: ["tipAngle"],
        message: "Version-4 blind holes require a drill-point angle; through-all holes have none.",
      })
  })

export const booleanFeatureContentParametersSchema = z
  .object({ operation: z.literal("subtract") })
  .strict()

export const booleanClearanceContentParametersSchema = booleanFeatureContentParametersSchema.extend(
  {
    clearanceMm: cadLengthSchema,
  },
)

export const filletFeatureContentParametersSchema = z.object({ radius: cadLengthSchema }).strict()

export const chamferFeatureContentParametersSchema = z
  .object({ distance: cadLengthSchema })
  .strict()

const extrusionLineSegmentSchema = z
  .object({
    entityId: sketchEntityIdSchema,
    type: z.literal("line"),
    startPointId: sketchEntityIdSchema,
    endPointId: sketchEntityIdSchema,
    start: vector2Schema,
    end: vector2Schema,
  })
  .strict()

const extrusionArcSegmentSchema = z
  .object({
    entityId: sketchEntityIdSchema,
    type: z.literal("arc"),
    startPointId: sketchEntityIdSchema,
    endPointId: sketchEntityIdSchema,
    start: vector2Schema,
    middle: vector2Schema,
    end: vector2Schema,
  })
  .strict()

const extrusionCircleSegmentSchema = z
  .object({
    entityId: sketchEntityIdSchema,
    type: z.literal("circle"),
    center: vector2Schema,
    radius: cadLengthSchema,
  })
  .strict()

const extrusionEllipseSegmentSchema = z
  .object({
    entityId: sketchEntityIdSchema,
    type: z.literal("ellipse"),
    center: vector2Schema,
    primaryAxisPoint: vector2Schema,
    secondaryAxisPoint: vector2Schema,
  })
  .strict()
  .superRefine((segment, context) => {
    const primary = [
      segment.primaryAxisPoint[0] - segment.center[0],
      segment.primaryAxisPoint[1] - segment.center[1],
    ] as const
    const secondary = [
      segment.secondaryAxisPoint[0] - segment.center[0],
      segment.secondaryAxisPoint[1] - segment.center[1],
    ] as const
    const primaryRadius = Math.hypot(...primary)
    const secondaryRadius = Math.hypot(...secondary)
    if (primaryRadius < 0.001 || secondaryRadius < 0.001) {
      context.addIssue({
        code: "custom",
        message: "Extrusion ellipse axes must have positive CAD-scale radii.",
      })
      return
    }
    const normalizedDot =
      (primary[0] * secondary[0] + primary[1] * secondary[1]) / (primaryRadius * secondaryRadius)
    if (Math.abs(normalizedDot) > 1e-6) {
      context.addIssue({
        code: "custom",
        message: "Extrusion ellipse axes must be perpendicular.",
      })
    }
  })

const extrusionEllipticalArcSegmentSchema = z
  .object({
    entityId: sketchEntityIdSchema,
    type: z.literal("elliptical-arc"),
    startPointId: sketchEntityIdSchema,
    endPointId: sketchEntityIdSchema,
    center: vector2Schema,
    primaryAxisPoint: vector2Schema,
    secondaryAxisPoint: vector2Schema,
    start: vector2Schema,
    end: vector2Schema,
  })
  .strict()
  .superRefine((segment, context) => {
    const primary = [
      segment.primaryAxisPoint[0] - segment.center[0],
      segment.primaryAxisPoint[1] - segment.center[1],
    ] as const
    const secondary = [
      segment.secondaryAxisPoint[0] - segment.center[0],
      segment.secondaryAxisPoint[1] - segment.center[1],
    ] as const
    const primaryRadius = Math.hypot(...primary)
    const secondaryRadius = Math.hypot(...secondary)
    if (primaryRadius < 0.001 || secondaryRadius < 0.001) {
      context.addIssue({
        code: "custom",
        message: "Extrusion elliptical-arc axes must have positive CAD-scale radii.",
      })
      return
    }
    const normalizedDot =
      (primary[0] * secondary[0] + primary[1] * secondary[1]) / (primaryRadius * secondaryRadius)
    if (Math.abs(normalizedDot) > 1e-6) {
      context.addIssue({
        code: "custom",
        message: "Extrusion elliptical-arc axes must be perpendicular.",
      })
    }
    for (const [path, point] of [
      ["start", segment.start],
      ["end", segment.end],
    ] as const) {
      const offset = [point[0] - segment.center[0], point[1] - segment.center[1]] as const
      const primaryCoordinate =
        (offset[0] * primary[0] + offset[1] * primary[1]) / primaryRadius ** 2
      const secondaryCoordinate =
        (offset[0] * secondary[0] + offset[1] * secondary[1]) / secondaryRadius ** 2
      if (Math.abs(primaryCoordinate ** 2 + secondaryCoordinate ** 2 - 1) > 1e-6) {
        context.addIssue({
          code: "custom",
          path: [path],
          message: "Extrusion elliptical-arc endpoints must lie on the ellipse.",
        })
      }
    }
    if (Math.hypot(segment.end[0] - segment.start[0], segment.end[1] - segment.start[1]) < 0.001) {
      context.addIssue({
        code: "custom",
        message: "Extrusion elliptical-arc endpoints must be distinct.",
      })
    }
  })

export const extrusionProfileSegmentSchema = z.discriminatedUnion("type", [
  extrusionLineSegmentSchema,
  extrusionArcSegmentSchema,
  extrusionCircleSegmentSchema,
  extrusionEllipseSegmentSchema,
  extrusionEllipticalArcSegmentSchema,
  z
    .object({
      entityId: sketchEntityIdSchema,
      type: z.literal("cubic-bezier"),
      startPointId: sketchEntityIdSchema,
      control1PointId: sketchEntityIdSchema,
      control2PointId: sketchEntityIdSchema,
      endPointId: sketchEntityIdSchema,
      start: vector2Schema,
      control1: vector2Schema,
      control2: vector2Schema,
      end: vector2Schema,
    })
    .strict()
    .superRefine((curve, context) => {
      if (
        new Set([
          curve.startPointId,
          curve.control1PointId,
          curve.control2PointId,
          curve.endPointId,
        ]).size !== 4
      )
        context.addIssue({
          code: "custom",
          message: "Cubic Bezier point identities must be distinct.",
        })
      if (
        [curve.control1, curve.control2, curve.end].every(
          (point) => Math.hypot(point[0] - curve.start[0], point[1] - curve.start[1]) <= 1e-7,
        )
      )
        context.addIssue({
          code: "custom",
          message: "A cubic Bezier profile segment must have nonzero extent.",
        })
    }),
])

export const extrusionProfileLoopSchema = z
  .object({
    sourceEntityIds: z.array(sketchEntityIdSchema).min(1).max(2_000),
    segments: z.array(extrusionProfileSegmentSchema).min(1).max(2_000),
  })
  .strict()
  .superRefine((loop, context) => {
    const sourceIds = loop.sourceEntityIds
    if (
      sourceIds.some((entityId, index) => index > 0 && (sourceIds[index - 1] ?? "") >= entityId)
    ) {
      context.addIssue({
        code: "custom",
        path: ["sourceEntityIds"],
        message: "Extrusion profile source entity IDs must be unique and sorted.",
      })
    }
    const segmentIds = [...new Set(loop.segments.map(({ entityId }) => entityId))].sort()
    if (
      segmentIds.length !== sourceIds.length ||
      segmentIds.some((entityId, index) => entityId !== sourceIds[index])
    ) {
      context.addIssue({
        code: "custom",
        path: ["segments"],
        message: "Extrusion profile segments must match their source entity IDs.",
      })
    }
  })

function profileSegmentCount({
  holes,
  outer,
}: Readonly<{
  holes: readonly { segments: readonly unknown[] }[]
  outer: { segments: readonly unknown[] }
}>) {
  return outer.segments.length + holes.reduce((total, hole) => total + hole.segments.length, 0)
}

export const extrusionFeatureContentParametersSchema = z
  .object({
    sketchId: sketchIdSchema,
    supportFeatureId: featureIdSchema.optional(),
    plane: z.enum(["xy", "xz", "yz"]).optional(),
    frame: extrusionFrameSchema.optional(),
    outer: extrusionProfileLoopSchema,
    holes: z.array(extrusionProfileLoopSchema).max(2_000),
    distance: cadLengthSchema,
    symmetric: z.boolean(),
    operation: z.enum(["new", "add", "remove", "intersect"]),
  })
  .strict()
  .refine(({ frame, plane }) => Number(frame !== undefined) + Number(plane !== undefined) === 1, {
    message: "Extrusion content must declare exactly one sketch placement.",
  })
  .refine(
    (profile) => profileSegmentCount(profile) <= 2_000,
    "Extrusion profiles are limited to 2,000 total segments.",
  )

const multiProfileSchema = z
  .object({
    outer: extrusionProfileLoopSchema,
    holes: z.array(extrusionProfileLoopSchema).max(2_000),
  })
  .strict()
  .refine(
    (profile) => profileSegmentCount(profile) <= 2_000,
    "A profile is limited to 2,000 total segments.",
  )

const multiProfileListSchema = z
  .array(multiProfileSchema)
  .min(1)
  .max(64)
  .refine(
    (profiles) =>
      profiles.reduce((total, profile) => total + profileSegmentCount(profile), 0) <= 2_000,
    "Multi-profile content is limited to 2,000 aggregate segments.",
  )

export const extrusionMultiProfileFeatureContentParametersSchema = z
  .object({
    sketchId: sketchIdSchema,
    supportFeatureId: featureIdSchema.optional(),
    frame: extrusionFrameSchema,
    profiles: multiProfileListSchema,
    distance: cadLengthSchema,
    symmetric: z.boolean(),
    operation: z.literal("new"),
  })
  .strict()

/** Multi-profile modifying extrusion content; schema-version 4 only. */
export const extrusionMultiProfileModifyingFeatureContentParametersSchema = z
  .object({
    sketchId: sketchIdSchema,
    supportFeatureId: featureIdSchema.optional(),
    frame: extrusionFrameSchema,
    profiles: multiProfileListSchema,
    distance: cadLengthSchema,
    symmetric: z.boolean(),
    operation: z.enum(["add", "remove", "intersect"]),
  })
  .strict()

/** Reference-normal bounds; symmetric distance retains its legacy total-span meaning. */
export function extrusionExtentBounds(
  parameters: Readonly<{
    distance: number
    symmetric: boolean
    reversed?: boolean
    secondDistance?: number | null
    startOffset?: number
  }>,
) {
  if (parameters.symmetric) {
    return {
      start: -parameters.distance / 2 + (parameters.startOffset ?? 0),
      end: parameters.distance / 2 + (parameters.startOffset ?? 0),
    }
  }
  const second = parameters.secondDistance ?? 0
  const offset = parameters.startOffset ?? 0
  return parameters.reversed
    ? { start: -parameters.distance + offset, end: second + offset }
    : { start: (second === 0 ? 0 : -second) + offset, end: parameters.distance + offset }
}

/** Independent one- or two-sided extrusion content; schema-version 5 only. */
export const extrusionFeatureContentParametersV5Schema = z
  .object({
    sketchId: sketchIdSchema,
    supportFeatureId: featureIdSchema.optional(),
    frame: extrusionFrameSchema,
    profiles: multiProfileListSchema,
    distance: cadLengthSchema,
    symmetric: z.boolean(),
    reversed: z.boolean(),
    secondDistance: cadLengthSchema.nullable(),
    operation: z.enum(["new", "add", "remove", "intersect"]),
  })
  .strict()
  .refine(({ symmetric, secondDistance }) => !symmetric || secondDistance === null, {
    path: ["secondDistance"],
    message: "Symmetric extrusion cannot enable a second depth.",
  })
  .refine(({ distance, secondDistance }) => distance + (secondDistance ?? 0) <= 100_000, {
    path: ["distance"],
    message: "The total extrusion span must be at most 100,000 mm.",
  })

const extrusionEndBodyContentFields = {
  inputIndex: z.number().int().min(0).max(2),
  sourceContentHash: z.string().regex(/^[0-9a-f]{64}$/),
  outputRole: z.string().min(1).max(128),
}
export const extrusionEndConditionContentSchema = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("distance") }).strict(),
  z.object({ kind: z.literal("through-all"), ...extrusionEndBodyContentFields }).strict(),
  z.object({ kind: z.literal("up-to-body"), ...extrusionEndBodyContentFields }).strict(),
  z
    .object({
      kind: z.literal("up-to-face"),
      ...extrusionEndBodyContentFields,
      face: z.lazy(() => shellOpeningContentSchema),
      planeOrigin: vector3Schema,
      planeNormal: vector3Schema.refine(
        (v) => Math.abs(Math.hypot(...v) - 1) <= 1e-8,
        "The end plane normal must be normalized.",
      ),
    })
    .strict(),
])
export const extrusionFeatureContentParametersV6Schema = extrusionFeatureContentParametersV5Schema
  .safeExtend({
    startOffset: z.number().finite().min(-100_000).max(100_000),
    draftAngle: z
      .number()
      .finite()
      .min(-Math.PI / 4)
      .max(Math.PI / 4),
    endCondition: extrusionEndConditionContentSchema,
  })
  .refine(
    ({ endCondition, symmetric, secondDistance }) =>
      endCondition.kind === "distance" || (!symmetric && secondDistance === null),
    "Dynamic end conditions require one directional extent.",
  )
export type ExtrusionFeatureContentParametersV6 = z.infer<
  typeof extrusionFeatureContentParametersV6Schema
>
export const extrusionEndConditionContentV7Schema = z.discriminatedUnion("kind", [
  extrusionEndConditionContentSchema.options[3].refine(
    ({ face }) => face.signature.geometryClass === "PLANE",
    "A planar face extent requires a planar topology signature.",
  ),
  z
    .object({
      kind: z.literal("up-to-curved-face"),
      ...extrusionEndBodyContentFields,
      face: z
        .lazy(() => shellOpeningContentSchema)
        .refine(
          ({ signature }) => signature.geometryClass !== "PLANE",
          "A curved face extent requires a nonplanar topology signature.",
        ),
    })
    .strict(),
])
export const extrusionFeatureContentParametersV7Schema = extrusionFeatureContentParametersV5Schema
  .safeExtend({
    startOffset: extrusionFeatureContentParametersV6Schema.shape.startOffset,
    draftAngle: extrusionFeatureContentParametersV6Schema.shape.draftAngle,
    endCondition: extrusionEndConditionContentV7Schema,
  })
  .refine(
    ({ symmetric, secondDistance }) => !symmetric && secondDistance === null,
    "Face extents require one directional extent.",
  )
export type ExtrusionFeatureContentParametersV7 = z.infer<
  typeof extrusionFeatureContentParametersV7Schema
>

const extrusionEndBodyContentV8Fields = {
  ...extrusionEndBodyContentFields,
  inputIndex: z.number().int().min(0).max(65),
}
export const extrusionEndConditionContentV8Schema = z.union([
  extrusionEndConditionContentSchema.options[0],
  extrusionEndConditionContentSchema.options[1].safeExtend(extrusionEndBodyContentV8Fields),
  extrusionEndConditionContentSchema.options[2].safeExtend(extrusionEndBodyContentV8Fields),
  extrusionEndConditionContentV7Schema.options[0].safeExtend(extrusionEndBodyContentV8Fields),
  extrusionEndConditionContentV7Schema.options[1].safeExtend(extrusionEndBodyContentV8Fields),
])
export const extrusionFeatureContentParametersV8Schema = extrusionFeatureContentParametersV5Schema
  .safeExtend({
    startOffset: extrusionFeatureContentParametersV6Schema.shape.startOffset,
    draftAngle: extrusionFeatureContentParametersV6Schema.shape.draftAngle,
    supportFeatureId: z.never().optional(),
    profiles: z
      .array(
        multiProfileSchema.safeExtend({
          frame: extrusionFrameSchema,
          distance: cadLengthSchema,
          endCondition: extrusionEndConditionContentV8Schema,
        }),
      )
      .min(1)
      .max(64)
      .refine(
        (profiles) =>
          profiles.reduce((total, profile) => total + profileSegmentCount(profile), 0) <= 2_000,
        "Multi-profile content is limited to 2,000 aggregate segments.",
      ),
    sketchIds: z
      .array(sketchIdSchema)
      .min(1)
      .max(64)
      .refine((ids) => new Set(ids).size === ids.length, "Extrusion sketch IDs must be unique."),
    supportFeatureIds: z
      .array(featureIdSchema)
      .max(64)
      .refine((ids) => new Set(ids).size === ids.length, "Extrusion support IDs must be unique."),
    endCondition: extrusionEndConditionContentV8Schema,
  })
  .refine(
    ({ endCondition, symmetric, secondDistance }) =>
      endCondition.kind === "distance" || (!symmetric && secondDistance === null),
    "Dynamic end conditions require one directional extent.",
  )
  .refine(
    ({ sketchId, sketchIds }) => sketchIds[0] === sketchId,
    "The canonical frame must belong to the first selected sketch.",
  )
  .refine(
    ({ profiles, endCondition }) =>
      profiles.every((profile) => {
        const end = profile.endCondition
        if (end.kind !== endCondition.kind) return false
        if (end.kind === "distance" || endCondition.kind === "distance") return true
        return (
          end.inputIndex === endCondition.inputIndex &&
          end.sourceContentHash === endCondition.sourceContentHash &&
          end.outputRole === endCondition.outputRole
        )
      }),
    "Every profile must retain the shared end-support binding.",
  )
export type ExtrusionFeatureContentParametersV8 = z.infer<
  typeof extrusionFeatureContentParametersV8Schema
>

const revolveMultiProfileFeatureContentBaseSchema = z
  .object({
    sketchId: sketchIdSchema,
    supportFeatureId: featureIdSchema.optional(),
    frame: extrusionFrameSchema,
    profiles: multiProfileListSchema,
    axis: z.union([
      z.object({ kind: z.literal("origin-axis"), axis: z.enum(["x", "y"]) }).strict(),
      z
        .object({
          kind: z.literal("sketch-line"),
          sketchId: sketchIdSchema,
          entityId: sketchEntityIdSchema,
        })
        .strict(),
      z
        .object({
          kind: z.literal("model-edge"),
          reference: z
            .object({
              schemaVersion: z.literal(0),
              featureId: featureIdSchema,
              kind: z.literal("edge"),
              semanticRole: z.string().min(1).max(256).optional(),
              lineageToken: z.string().min(1).max(256).optional(),
              signature: z.lazy(() =>
                topologySignatureSchema.safeExtend({ kind: z.literal("edge") }),
              ),
              intent: z.lazy(() => topologyIntentSchema).optional(),
            })
            .strict()
            .refine((reference) => reference.signature.kind === "edge", {
              message: "Revolve axis reference signature must describe an edge.",
              path: ["signature", "kind"],
            }),
        })
        .strict(),
    ]),
    axisOrigin: vector3Schema,
    axisDirection: topologyVector3Schema,
    angleRadians: finiteNumberSchema.min(Number.EPSILON).max(Math.PI * 2),
  })
  .strict()

export const revolveMultiProfileFeatureContentParametersSchema =
  revolveMultiProfileFeatureContentBaseSchema
    .extend({ operation: z.literal("new") })
    .refine(({ axisDirection }) => isNormalized(axisDirection), {
      message: "Revolve axis direction must be normalized.",
      path: ["axisDirection"],
    })

/** Multi-profile modifying revolve content for versions 6 and 7. */
export const revolveMultiProfileModifyingFeatureContentParametersSchema =
  revolveMultiProfileFeatureContentBaseSchema
    .extend({ operation: z.enum(["add", "remove", "intersect"]) })
    .refine(({ axisDirection }) => isNormalized(axisDirection), {
      message: "Revolve axis direction must be normalized.",
      path: ["axisDirection"],
    })

type RevolveAxisValidationInput = Readonly<{
  axis:
    | Readonly<{ kind: "origin-axis"; axis: "x" | "y" }>
    | Readonly<{ kind: "sketch-line"; sketchId: string }>
    | Readonly<{ kind: "model-edge" }>
  axisDirection: readonly [number, number, number]
  axisOrigin: readonly [number, number, number]
  frame: z.infer<typeof extrusionFrameSchema>
  sketchId: string
}>

function axisIsInFrame(input: RevolveAxisValidationInput) {
  const relative = [
    input.axisOrigin[0] - input.frame.origin[0],
    input.axisOrigin[1] - input.frame.origin[1],
    input.axisOrigin[2] - input.frame.origin[2],
  ] as const
  return (
    Math.abs(vectorDot(relative, input.frame.normal)) <= 1e-6 &&
    Math.abs(vectorDot(input.axisDirection, input.frame.normal)) <= 1e-6
  )
}

function validateOriginRevolveAxis(input: RevolveAxisValidationInput, context: z.RefinementCtx) {
  if (!vectorsMatch(input.axisOrigin, input.frame.origin)) {
    context.addIssue({
      code: "custom",
      message: "Revolve axis origin must match the sketch frame origin.",
      path: ["axisOrigin"],
    })
  }
  if (input.axis.kind !== "origin-axis") return
  const expectedDirection = input.axis.axis === "x" ? input.frame.xAxis : input.frame.yAxis
  if (!vectorsMatch(input.axisDirection, expectedDirection)) {
    context.addIssue({
      code: "custom",
      message: "Revolve axis direction must match its sketch-local axis intent.",
      path: ["axisDirection"],
    })
  }
}

function validateSketchLineRevolveAxis(
  input: RevolveAxisValidationInput,
  context: z.RefinementCtx,
) {
  if (input.axis.kind !== "sketch-line") return
  if (input.axis.sketchId !== input.sketchId) {
    context.addIssue({
      code: "custom",
      message: "Revolve sketch-line axis must belong to the prepared profile sketch.",
      path: ["axis", "sketchId"],
    })
  }
  if (!axisIsInFrame(input)) {
    context.addIssue({
      code: "custom",
      message: "Revolve sketch-line axes must lie in the prepared profile plane.",
      path: ["axis"],
    })
  }
}

function validateRevolveAxisContent(input: RevolveAxisValidationInput, context: z.RefinementCtx) {
  if (input.axis.kind === "origin-axis") return validateOriginRevolveAxis(input, context)
  if (input.axis.kind === "sketch-line") return validateSketchLineRevolveAxis(input, context)
  if (!axisIsInFrame(input)) {
    context.addIssue({
      code: "custom",
      message: "Revolve model-edge axes must lie in the prepared profile plane.",
      path: ["axis"],
    })
  }
}

export const revolveFeatureContentParametersSchema = z
  .object({
    sketchId: sketchIdSchema,
    supportFeatureId: featureIdSchema.optional(),
    frame: extrusionFrameSchema,
    outer: extrusionProfileLoopSchema,
    holes: z.array(extrusionProfileLoopSchema).max(2_000),
    axis: z.union([
      z.object({ kind: z.literal("origin-axis"), axis: z.enum(["x", "y"]) }).strict(),
      z
        .object({
          kind: z.literal("sketch-line"),
          sketchId: sketchIdSchema,
          entityId: sketchEntityIdSchema,
        })
        .strict(),
      z
        .object({
          kind: z.literal("model-edge"),
          reference: z.lazy(() =>
            z
              .object({
                schemaVersion: z.literal(0),
                featureId: featureIdSchema,
                kind: z.literal("edge"),
                semanticRole: z.string().min(1).max(256).optional(),
                lineageToken: z.string().min(1).max(256).optional(),
                signature: topologySignatureSchema.safeExtend({ kind: z.literal("edge") }),
                intent: topologyIntentSchema.optional(),
              })
              .strict(),
          ),
        })
        .strict(),
    ]),
    axisOrigin: vector3Schema,
    axisDirection: topologyVector3Schema,
    angleRadians: finiteNumberSchema.min(Number.EPSILON).max(Math.PI * 2),
    operation: z.enum(["new", "add", "remove", "intersect"]),
  })
  .strict()
  .refine(({ axisDirection }) => isNormalized(axisDirection), {
    message: "Revolve axis direction must be normalized.",
    path: ["axisDirection"],
  })
  .superRefine(validateRevolveAxisContent)
  .refine(
    (profile) => profileSegmentCount(profile) <= 2_000,
    "Revolve profiles are limited to 2,000 total segments.",
  )

export const datumPlaneFeatureContentParametersSchema = z
  .object({
    frame: extrusionFrameSchema,
    supportFeatureId: featureIdSchema.optional(),
    size: cadLengthSchema,
  })
  .strict()

/** A resolved Datum Point; `size` is the display marker diameter, never body geometry. */
export const datumPointFeatureContentParametersSchema = z
  .object({
    position: z.tuple([cadCoordinateSchema, cadCoordinateSchema, cadCoordinateSchema]),
    supportFeatureId: featureIdSchema.optional(),
    size: cadLengthSchema,
  })
  .strict()

const normalizedBuildVersionSchema = z
  .string()
  .min(1)
  .max(128)
  .refine((value) => value.trim() === value, "Build versions must be normalized.")
const sourceRevisionSchema = z
  .string()
  .regex(
    /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/,
    "Source revisions must be exact lowercase hexadecimal identifiers.",
  )
  .nullable()

export const featureContentEnvironmentSchema = z
  .object({
    schemaVersion: z.literal(0),
    hostApiVersion: moduleVersionSchema,
    geometry: z
      .object({
        adapterId: technicalIdentifierSchema,
        adapterVersion: normalizedBuildVersionSchema,
        kernelId: technicalIdentifierSchema,
        kernelVersion: normalizedBuildVersionSchema,
        kernelSourceRevision: sourceRevisionSchema,
      })
      .strict(),
    modelingTolerancePolicyVersion: z.number().int().positive().safe(),
    provider: z.discriminatedUnion("kind", [
      z.object({ kind: z.literal("built-in") }).strict(),
      z
        .object({
          kind: z.literal("extension"),
          extensionId: technicalIdentifierSchema,
          extensionVersion: moduleVersionSchema,
          apiVersion: moduleVersionSchema,
          integrity: sha256Schema,
        })
        .strict(),
    ]),
  })
  .strict()

const featureTypeSchema = z
  .object({
    moduleId: technicalIdentifierSchema,
    moduleVersion: moduleVersionSchema,
    typeId: technicalIdentifierSchema,
    schemaVersion: z.number().int().positive().safe(),
  })
  .strict()

const featureContentParametersSchema = z
  .record(z.string().min(1).max(128), z.json())
  .refine(
    (parameters) => Object.keys(parameters).length <= 32,
    "Feature content parameters are limited to 32 keys.",
  )
  .refine(
    (parameters) => JSON.stringify(parameters).length <= 1024 * 1024,
    "Feature content parameters exceed the encoded-size limit.",
  )

const bodyOutputRoleSchema = z
  .string()
  .min(1)
  .max(128)
  .regex(
    /^[a-z][a-z0-9]*(?:[.-][a-z0-9]+)*$/,
    "Body output roles must use lowercase dotted or hyphenated identifiers.",
  )

function canonicalJson(value: unknown): string {
  if (isArray(value)) return `[${value.map(canonicalJson).join(",")}]`
  if (!isPlainObject(value)) {
    if (
      (value !== null && typeof value === "object") ||
      isNaNValue(value) ||
      (isNumber(value) && !Number.isFinite(value))
    ) {
      throw new TypeError("Canonical JSON accepts only JSON values.")
    }
    const serialized = JSON.stringify(value)
    if (serialized === undefined) throw new TypeError("Canonical JSON accepts only JSON values.")
    return serialized
  }
  return `{${Object.keys(value)
    .sort()
    .map((key) => `${JSON.stringify(key)}:${canonicalJson(value[key])}`)
    .join(",")}}`
}

export function serializeFeatureContentEnvironment(input: unknown) {
  return canonicalJson(featureContentEnvironmentSchema.parse(input))
}

export const featureMeshPolicySchema = z
  .object({
    chordTolerance: meshToleranceSchema,
    angularTolerance: finiteNumberSchema.min(0.001).max(Math.PI),
  })
  .strict()

export const geometryExportFormatSchema = z.enum(["3mf", "step", "stl", "glb", "obj"])
/** Display-only part appearance for glTF/OBJ materials; it makes no physical claim. */
export const exportAppearanceSchema = z
  .object({
    color: z.string().regex(/^#[0-9a-fA-F]{6}$/),
    metalness: z.number().finite().min(0).max(1),
    roughness: z.number().finite().min(0).max(1),
    opacity: z.number().finite().min(0).max(1),
  })
  .strict()
export type ExportAppearance = z.infer<typeof exportAppearanceSchema>

function isNormalized(vector: readonly number[]) {
  return Math.abs(Math.hypot(...vector) - 1) <= 1e-6
}

export const topologyKindSchema = z.enum(["vertex", "edge", "face"])
export const topologySignatureSchema = z
  .object({
    kind: topologyKindSchema,
    geometryClass: z.string().min(1).max(64),
    measure: finiteNumberSchema.nonnegative(),
    centroid: topologyVector3Schema,
    bounds: z.object({ min: topologyVector3Schema, max: topologyVector3Schema }).strict(),
    direction: topologyVector3Schema.optional(),
    directionMode: z.enum(["oriented", "axis"]).optional(),
    boundaryCount: nonNegativeIntegerSchema,
    adjacentGeometryClasses: z.array(z.string().min(1).max(64)).max(256),
  })
  .strict()
  .superRefine((signature, context) => {
    const hasDirection = signature.direction !== undefined
    if (hasDirection !== (signature.directionMode !== undefined)) {
      context.addIssue({
        code: "custom",
        message: "Topology direction and direction mode must be provided together.",
      })
    }
    if (signature.direction && !isNormalized(signature.direction)) {
      context.addIssue({
        code: "custom",
        message: "Topology directions must be normalized.",
        path: ["direction"],
      })
    }
    for (let axis = 0; axis < 3; axis += 1) {
      if ((signature.bounds.min[axis] as number) > (signature.bounds.max[axis] as number)) {
        context.addIssue({
          code: "custom",
          message: "Topology signature bounds must be ordered.",
          path: ["bounds"],
        })
        break
      }
    }
  })

const circularEdgeGeometryShape = {
  center: topologyVector3Schema,
  xAxis: topologyVector3Schema,
  yAxis: topologyVector3Schema,
  normal: topologyVector3Schema,
  radius: finiteNumberSchema.positive(),
} as const

function validateCircularEdgeFrame(
  geometry: {
    xAxis: readonly [number, number, number]
    yAxis: readonly [number, number, number]
    normal: readonly [number, number, number]
  },
  context: z.RefinementCtx,
) {
  const axes = [geometry.xAxis, geometry.yAxis, geometry.normal]
  if (axes.some((axis) => !isNormalized(axis))) {
    context.addIssue({ code: "custom", message: "Circular edge axes must be normalized." })
    return
  }
  if (
    Math.abs(vectorDot(geometry.xAxis, geometry.yAxis)) > 1e-6 ||
    Math.abs(vectorDot(geometry.xAxis, geometry.normal)) > 1e-6 ||
    Math.abs(vectorDot(geometry.yAxis, geometry.normal)) > 1e-6
  ) {
    context.addIssue({ code: "custom", message: "Circular edge axes must be orthogonal." })
    return
  }
  if (vectorDot(vectorCross(geometry.xAxis, geometry.yAxis), geometry.normal) < 1 - 1e-6) {
    context.addIssue({ code: "custom", message: "Circular edge axes must be right-handed." })
  }
}

function circularPointError(
  geometry: { center: readonly number[]; radius: number },
  point: readonly number[],
) {
  const distance = Math.hypot(
    (point[0] ?? 0) - (geometry.center[0] ?? 0),
    (point[1] ?? 0) - (geometry.center[1] ?? 0),
    (point[2] ?? 0) - (geometry.center[2] ?? 0),
  )
  return Math.abs(distance - geometry.radius)
}

function circularPointPlaneError(
  geometry: {
    center: readonly [number, number, number]
    normal: readonly [number, number, number]
  },
  point: readonly [number, number, number],
) {
  return Math.abs(
    vectorDot(
      [point[0] - geometry.center[0], point[1] - geometry.center[1], point[2] - geometry.center[2]],
      geometry.normal,
    ),
  )
}

const circleEdgeReferenceGeometrySchema = z
  .object({ kind: z.literal("circle-edge"), ...circularEdgeGeometryShape })
  .strict()
  .superRefine(validateCircularEdgeFrame)

const arcEdgeReferenceGeometrySchema = z
  .object({
    kind: z.literal("arc-edge"),
    ...circularEdgeGeometryShape,
    start: topologyVector3Schema,
    middle: topologyVector3Schema,
    end: topologyVector3Schema,
  })
  .strict()
  .superRefine((geometry, context) => {
    validateCircularEdgeFrame(geometry, context)
    for (const key of ["start", "middle", "end"] as const) {
      const tolerance = 1e-6 * Math.max(1, geometry.radius)
      if (
        circularPointError(geometry, geometry[key]) > tolerance ||
        circularPointPlaneError(geometry, geometry[key]) > tolerance
      ) {
        context.addIssue({
          code: "custom",
          path: [key],
          message: "Circular arc points must lie on the analytical circle.",
        })
      }
    }
    if (
      Math.hypot(
        geometry.end[0] - geometry.start[0],
        geometry.end[1] - geometry.start[1],
        geometry.end[2] - geometry.start[2],
      ) <= 1e-9
    ) {
      context.addIssue({
        code: "custom",
        path: ["end"],
        message: "Circular arc endpoints must be distinct.",
      })
    }
  })

const ellipticalEdgeGeometryShape = {
  center: topologyVector3Schema,
  xAxis: topologyVector3Schema,
  yAxis: topologyVector3Schema,
  normal: topologyVector3Schema,
  majorRadius: finiteNumberSchema.min(0.001),
  minorRadius: finiteNumberSchema.min(0.001),
}

function validateEllipticalEdgeFrame(
  geometry: z.infer<z.ZodObject<typeof ellipticalEdgeGeometryShape>>,
  context: z.RefinementCtx,
) {
  const axes = [geometry.xAxis, geometry.yAxis, geometry.normal]
  if (axes.some((axis) => !normalizedVector(axis))) {
    context.addIssue({ code: "custom", message: "Elliptical edge axes must be normalized." })
    return
  }
  if (
    Math.abs(vectorDot(geometry.xAxis, geometry.yAxis)) > 1e-6 ||
    Math.abs(vectorDot(geometry.xAxis, geometry.normal)) > 1e-6 ||
    Math.abs(vectorDot(geometry.yAxis, geometry.normal)) > 1e-6
  ) {
    context.addIssue({ code: "custom", message: "Elliptical edge axes must be orthogonal." })
  } else if (vectorDot(vectorCross(geometry.xAxis, geometry.yAxis), geometry.normal) < 1 - 1e-6) {
    context.addIssue({ code: "custom", message: "Elliptical edge axes must be right-handed." })
  }
  if (geometry.majorRadius < geometry.minorRadius) {
    context.addIssue({
      code: "custom",
      path: ["majorRadius"],
      message: "Major radius must be at least minor radius.",
    })
  }
}

function ellipticalPointError(
  geometry: {
    center: readonly [number, number, number]
    xAxis: readonly [number, number, number]
    yAxis: readonly [number, number, number]
    majorRadius: number
    minorRadius: number
  },
  point: readonly [number, number, number],
) {
  const offset = [
    point[0] - geometry.center[0],
    point[1] - geometry.center[1],
    point[2] - geometry.center[2],
  ] as const
  const x = vectorDot(offset, geometry.xAxis) / geometry.majorRadius
  const y = vectorDot(offset, geometry.yAxis) / geometry.minorRadius
  const plane = vectorDot(offset, vectorCross(geometry.xAxis, geometry.yAxis))
  return {
    radial: Math.abs(x * x + y * y - 1),
    plane: Math.abs(plane),
    distance: Math.hypot(...offset),
  }
}

const ellipseEdgeReferenceGeometrySchema = z
  .object({ kind: z.literal("ellipse-edge"), ...ellipticalEdgeGeometryShape })
  .strict()
  .superRefine(validateEllipticalEdgeFrame)

const ellipticalArcEdgeReferenceGeometrySchema = z
  .object({
    kind: z.literal("elliptical-arc-edge"),
    ...ellipticalEdgeGeometryShape,
    start: topologyVector3Schema,
    middle: topologyVector3Schema,
    end: topologyVector3Schema,
  })
  .strict()
  .superRefine((geometry, context) => {
    validateEllipticalEdgeFrame(geometry, context)
    for (const key of ["start", "middle", "end"] as const) {
      const tolerance = 1e-6 * Math.max(1, geometry.majorRadius)
      const error = ellipticalPointError(geometry, geometry[key])
      if (error.radial > 1e-6 || error.plane > tolerance) {
        context.addIssue({
          code: "custom",
          path: [key],
          message: "Elliptical arc points must lie on the analytical ellipse.",
        })
      }
    }
    if (
      Math.hypot(
        geometry.end[0] - geometry.start[0],
        geometry.end[1] - geometry.start[1],
        geometry.end[2] - geometry.start[2],
      ) <= 1e-9
    ) {
      context.addIssue({
        code: "custom",
        path: ["end"],
        message: "Elliptical arc endpoints must be distinct.",
      })
    }
  })

/**
 * A world-space cubic Bezier chain fitted to one non-analytical edge on uniform refinements of its
 * smooth pieces. Consumers decide planarity against their own support frame.
 */
const bezierChainEdgeReferenceGeometrySchema = z
  .object({
    kind: z.literal("bezier-chain-edge"),
    poles: z
      .array(topologyVector3Schema)
      .min(4)
      .max(MAX_TOPOLOGY_BEZIER_CHAIN_SEGMENTS * 3 + 1),
    maxDeviation: finiteNumberSchema.min(0).max(TOPOLOGY_BEZIER_CHAIN_TOLERANCE_MM),
  })
  .strict()
  .refine(({ poles }) => (poles.length - 1) % 3 === 0, {
    message: "A Bezier chain requires 3N + 1 poles for N segments.",
    path: ["poles"],
  })

export const topologyReferenceGeometrySchema = z.discriminatedUnion("kind", [
  z
    .object({
      kind: z.literal("plane-face"),
      origin: topologyVector3Schema,
      normal: topologyVector3Schema,
    })
    .strict()
    .refine((g) => normalizedVector(g.normal), "Plane normals must be normalized."),
  z
    .object({
      kind: z.literal("cylinder-face"),
      origin: topologyVector3Schema,
      axis: topologyVector3Schema,
      radius: finiteNumberSchema.positive(),
    })
    .strict()
    .refine((g) => normalizedVector(g.axis), "Cylinder axes must be normalized."),
  z
    .object({
      kind: z.literal("sphere-face"),
      center: topologyVector3Schema,
      radius: finiteNumberSchema.positive(),
    })
    .strict(),
  z
    .object({
      kind: z.literal("vertex"),
      position: topologyVector3Schema,
    })
    .strict(),
  z
    .object({
      kind: z.literal("line-edge"),
      start: topologyVector3Schema,
      end: topologyVector3Schema,
    })
    .strict()
    .refine(
      ({ end, start }) =>
        Math.hypot(end[0] - start[0], end[1] - start[1], end[2] - start[2]) > 1e-9,
      { message: "Topology line-edge endpoints must be distinct.", path: ["end"] },
    ),
  circleEdgeReferenceGeometrySchema,
  arcEdgeReferenceGeometrySchema,
  ellipseEdgeReferenceGeometrySchema,
  ellipticalArcEdgeReferenceGeometrySchema,
  bezierChainEdgeReferenceGeometrySchema,
])

const topologyCandidateBaseSchema = z
  .object({
    candidateId: identifierSchema,
    kind: topologyKindSchema,
    meshFaceId: nonNegativeIntegerSchema.optional(),
    referenceGeometry: topologyReferenceGeometrySchema.optional(),
    edgePolyline: z.array(topologyVector3Schema).min(2).max(1025).optional(),
    semanticRole: z.string().min(1).max(256).optional(),
    lineageTokens: z.array(z.string().min(1).max(256)).max(256),
    signature: topologySignatureSchema,
  })
  .strict()

const REFERENCE_GEOMETRY_CANDIDATE_KIND = {
  "plane-face": {
    geometryClass: ["PLANE", "BSPLINE_SURFACE", "BEZIER_SURFACE"],
    topologyKind: "face",
  },
  "cylinder-face": { geometryClass: "CYLINDRE", topologyKind: "face" },
  "sphere-face": { geometryClass: "SPHERE", topologyKind: "face" },
  vertex: { geometryClass: "POINT", topologyKind: "vertex" },
  "line-edge": { geometryClass: "LINE", topologyKind: "edge" },
  "circle-edge": { geometryClass: "CIRCLE", topologyKind: "edge" },
  "arc-edge": { geometryClass: "CIRCLE", topologyKind: "edge" },
  "ellipse-edge": { geometryClass: "ELLIPSE", topologyKind: "edge" },
  "elliptical-arc-edge": { geometryClass: "ELLIPSE", topologyKind: "edge" },
  "bezier-chain-edge": {
    geometryClass: NON_ANALYTICAL_EDGE_GEOMETRY_CLASSES,
    topologyKind: "edge",
  },
} as const satisfies Record<
  z.infer<typeof topologyReferenceGeometrySchema>["kind"],
  Readonly<{
    geometryClass: string | readonly string[]
    topologyKind: z.infer<typeof topologyKindSchema>
  }>
>

function referenceGeometryMatchesCandidate(candidate: z.infer<typeof topologyCandidateBaseSchema>) {
  const geometry = candidate.referenceGeometry
  if (!geometry) return true
  const expected = REFERENCE_GEOMETRY_CANDIDATE_KIND[geometry.kind]
  const geometryClasses: readonly string[] = isString(expected.geometryClass)
    ? [expected.geometryClass]
    : expected.geometryClass
  return (
    candidate.kind === expected.topologyKind &&
    geometryClasses.includes(candidate.signature.geometryClass)
  )
}

export const topologyCandidateSchema = topologyCandidateBaseSchema
  .refine((candidate) => candidate.kind === candidate.signature.kind, {
    message: "Topology candidate kind must match its signature kind.",
    path: ["signature", "kind"],
  })
  .refine((candidate) => candidate.meshFaceId === undefined || candidate.kind === "face", {
    message: "Only face topology candidates may declare a tessellation face ID.",
    path: ["meshFaceId"],
  })
  .refine((candidate) => candidate.edgePolyline === undefined || candidate.kind === "edge", {
    message: "Only edge candidates may contain display polylines.",
    path: ["edgePolyline"],
  })
  .refine(referenceGeometryMatchesCandidate, {
    message: "Topology reference geometry must match its candidate kind and geometry class.",
    path: ["referenceGeometry", "kind"],
  })

export const topologyCandidatesSchema = z
  .array(topologyCandidateSchema)
  .max(10_000)
  .superRefine((candidates, context) => {
    const pointCount = candidates.reduce(
      (total, candidate) => total + (candidate.edgePolyline?.length ?? 0),
      0,
    )
    const chainPoleCount = candidates.reduce(
      (total, candidate) =>
        total +
        (candidate.referenceGeometry?.kind === "bezier-chain-edge"
          ? candidate.referenceGeometry.poles.length
          : 0),
      0,
    )
    if (chainPoleCount > MAX_TOPOLOGY_BEZIER_CHAIN_POLES) {
      context.addIssue({
        code: "too_big",
        origin: "array",
        maximum: MAX_TOPOLOGY_BEZIER_CHAIN_POLES,
        type: "array",
        inclusive: true,
        message: "Topology Bezier chains exceed the aggregate pole budget.",
      })
    }
    if (pointCount > MAX_TOPOLOGY_DISPLAY_POLYLINE_POINTS) {
      context.addIssue({
        code: "too_big",
        origin: "array",
        maximum: MAX_TOPOLOGY_DISPLAY_POLYLINE_POINTS,
        type: "array",
        inclusive: true,
        message: "Topology display polylines exceed the aggregate point budget.",
      })
    }
  })

const topologyIntentSchema = z
  .object({
    nearPoint: vector3Schema.optional(),
    expectedDirection: vector3Schema.optional(),
  })
  .strict()
  .refine((intent) => !intent.expectedDirection || isNormalized(intent.expectedDirection), {
    message: "Topology intent directions must be normalized.",
    path: ["expectedDirection"],
  })

const contentReferenceSchema = z
  .object({
    schemaVersion: z.literal(0),
    kind: topologyKindSchema,
    semanticRole: z.string().min(1).max(256).optional(),
    lineageToken: z.string().min(1).max(256).optional(),
    signature: topologySignatureSchema,
    intent: topologyIntentSchema.optional(),
    inputIndex: z.number().int().nonnegative().max(1_023),
  })
  .strict()
  .refine((reference) => reference.kind === reference.signature.kind, {
    message: "Content reference kind must match its signature kind.",
    path: ["signature", "kind"],
  })

export const shellOpeningContentSchema = z
  .object({
    schemaVersion: z.literal(1),
    kind: z.literal("face"),
    outputRole: bodyOutputRoleSchema,
    semanticRole: z.string().min(1).max(256).optional(),
    lineageToken: z.string().min(1).max(256).optional(),
    signature: topologySignatureSchema,
    intent: topologyIntentSchema.optional(),
  })
  .strict()
  .refine((reference) => reference.signature.kind === "face", {
    message: "Shell opening signature must identify a face.",
    path: ["signature", "kind"],
  })

const revolveEndBodyContentFields = {
  inputIndex: z.number().int().min(0).max(3),
  sourceContentHash: sha256Schema,
  outputRole: bodyOutputRoleSchema,
}
/** Prepared angular extent or dynamic endpoint of Revolve v8. */
export const revolveEndConditionContentSchema = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("angle") }).strict(),
  z.object({ kind: z.literal("up-to-body"), ...revolveEndBodyContentFields }).strict(),
  z
    .object({
      kind: z.literal("up-to-face"),
      ...revolveEndBodyContentFields,
      face: shellOpeningContentSchema,
    })
    .strict(),
])
const revolveAngleContentSchema = finiteNumberSchema.min(Number.EPSILON).max(Math.PI * 2)
/** Revolve v8: one-sided, symmetric, or two-sided angles, or an exact body/face endpoint. */
export const revolveFeatureContentParametersV8Schema = revolveMultiProfileFeatureContentBaseSchema
  .extend({
    operation: z.enum(["new", "add", "remove", "intersect"]),
    symmetric: z.boolean(),
    reversed: z.boolean(),
    secondAngleRadians: revolveAngleContentSchema.nullable(),
    endCondition: revolveEndConditionContentSchema,
    /** Named output role of each profile's separate solid, aligned with `profiles`. */
    profileOutputRoles: z.array(bodyOutputRoleSchema).min(1).max(64),
  })
  .refine(({ axisDirection }) => isNormalized(axisDirection), {
    message: "Revolve axis direction must be normalized.",
    path: ["axisDirection"],
  })
  .refine(
    ({ symmetric, reversed, secondAngleRadians }) =>
      !symmetric || (!reversed && secondAngleRadians === null),
    {
      message: "A symmetric revolve has neither a second angle nor a reversed direction.",
      path: ["symmetric"],
    },
  )
  .refine(
    ({ angleRadians, secondAngleRadians }) =>
      angleRadians + (secondAngleRadians ?? 0) <= Math.PI * 2 + 1e-12,
    { message: "The total revolve angle must be at most 360 degrees.", path: ["angleRadians"] },
  )
  .refine(
    ({ endCondition, symmetric, secondAngleRadians }) =>
      endCondition.kind === "angle" || (!symmetric && secondAngleRadians === null),
    {
      message: "Dynamic revolve endpoints require one directional extent.",
      path: ["endCondition"],
    },
  )
  .refine(({ profiles, profileOutputRoles }) => profiles.length === profileOutputRoles.length, {
    message: "Every revolve profile requires one output role.",
    path: ["profileOutputRoles"],
  })
  .superRefine(validateRevolveAxisContent)
export type RevolveFeatureContentParametersV8 = z.infer<
  typeof revolveFeatureContentParametersV8Schema
>
/** Version 2 content: the face may be planar or curved; the worker enforces attachment rules. */
export const pressPullFeatureContentParametersV2Schema = z
  .object({
    distance: finiteNumberSchema.refine(
      (value) => Math.abs(value) >= 0.001 && Math.abs(value) <= 100_000,
    ),
    sourceContentHash: sha256Schema,
    face: shellOpeningContentSchema,
  })
  .strict()
export const pressPullFeatureContentParametersSchema =
  pressPullFeatureContentParametersV2Schema.safeExtend({
    face: shellOpeningContentSchema.refine(
      (face) => face.signature.geometryClass === "PLANE",
      "Press Pull supports planar faces only.",
    ),
  })
export type PressPullFeatureContentParameters = z.infer<
  typeof pressPullFeatureContentParametersSchema
>

export const shellFeatureContentParametersSchema = z
  .object({
    thickness: finiteNumberSchema.positive().max(100_000),
    direction: z.enum(["inward", "outward"]),
    sourceContentHash: sha256Schema,
    openings: z.array(shellOpeningContentSchema).min(1).max(64),
  })
  .strict()
export type ShellFeatureContentParameters = z.infer<typeof shellFeatureContentParametersSchema>
export const shellFeatureContentParametersV2Schema = shellFeatureContentParametersSchema.extend({
  openings: z.array(shellOpeningContentSchema).max(64),
})

// Kept separate from shell's face-only refinement at this untrusted worker boundary; Chamfer V3
// and Fillet V3 share this exact edge reference.
export const chamferEdgeContentRefSchema = z
  .object({
    ...shellOpeningContentSchema.shape,
    kind: z.literal("edge"),
  })
  .strict()
  .refine(
    (reference) => reference.signature.kind === "edge",
    "Edge reference signature must identify an edge.",
  )

export const chamferFeatureContentParametersV3Schema = z
  .object({
    mode: z.enum(["equal-distance", "two-distances", "distance-angle"]),
    distance: cadLengthSchema,
    secondDistance: cadLengthSchema.optional(),
    angle: finiteNumberSchema
      .positive()
      .lt(Math.PI / 2)
      .optional(),
    measurement: z.enum(["offset", "tangent"]),
    flip: z.boolean(),
    tangentPropagation: z.boolean(),
    targets: z
      .array(
        z.discriminatedUnion("kind", [
          z
            .object({
              kind: z.literal("edge"),
              edge: chamferEdgeContentRefSchema,
              sideFace: shellOpeningContentSchema.optional(),
            })
            .strict(),
          z.object({ kind: z.literal("face"), face: shellOpeningContentSchema }).strict(),
        ]),
      )
      .min(1)
      .max(256),
    directionOverrides: z.array(chamferEdgeContentRefSchema).max(256),
  })
  .strict()
  .superRefine((parameters, context) => {
    if ((parameters.mode === "two-distances") !== (parameters.secondDistance !== undefined))
      context.addIssue({
        code: "custom",
        path: ["secondDistance"],
        message: "Only two-distance Chamfer requires a second distance.",
      })
    if ((parameters.mode === "distance-angle") !== (parameters.angle !== undefined))
      context.addIssue({
        code: "custom",
        path: ["angle"],
        message: "Only distance-angle Chamfer requires an angle.",
      })
    if (
      parameters.mode === "equal-distance" &&
      (parameters.flip || parameters.directionOverrides.length)
    )
      context.addIssue({
        code: "custom",
        path: ["flip"],
        message: "Equal-distance Chamfer has no direction to flip.",
      })
    if (parameters.mode !== "equal-distance")
      parameters.targets.forEach((target, index) => {
        if (target.kind === "edge" && !target.sideFace)
          context.addIssue({
            code: "custom",
            path: ["targets", index, "sideFace"],
            message: "Directional Chamfer requires an explicit adjacent face.",
          })
      })
  })
export type ChamferFeatureContentParametersV3 = z.infer<
  typeof chamferFeatureContentParametersV3Schema
>

const filletRadiusContentSchema = finiteNumberSchema.min(0.001).max(100_000)
/**
 * Start is the edge endpoint that sorts first by x, then y, then z, with coordinates within
 * 1e-3 mm treated as equal; `reverse` swaps the ends.
 */
export const filletVariableRadiusContentSchema = z
  .object({
    startRadius: filletRadiusContentSchema,
    endRadius: filletRadiusContentSchema,
    reverse: z.boolean(),
  })
  .strict()
  .refine(
    ({ startRadius, endRadius }) => startRadius !== endRadius,
    "A variable radius needs different start and end radii.",
  )
export const filletFeatureContentParametersV3Schema = z
  .object({
    radius: filletRadiusContentSchema,
    targets: z
      .array(
        z.discriminatedUnion("kind", [
          z
            .object({
              kind: z.literal("edge"),
              edge: chamferEdgeContentRefSchema,
              variableRadius: filletVariableRadiusContentSchema.optional(),
            })
            .strict(),
          z.object({ kind: z.literal("face"), face: shellOpeningContentSchema }).strict(),
        ]),
      )
      .min(1)
      .max(256),
  })
  .strict()
export type FilletFeatureContentParametersV3 = z.infer<
  typeof filletFeatureContentParametersV3Schema
>

const featureContentIdentityV0Schema = z
  .object({
    schemaVersion: z.literal(0),
    feature: z
      .object({
        schemaVersion: z.literal(0),
        type: featureTypeSchema,
        parameters: featureContentParametersSchema,
        inputs: z.array(sha256Schema).max(1_024),
        references: z.array(contentReferenceSchema).max(4_096),
      })
      .strict(),
    environment: featureContentEnvironmentSchema,
  })
  .strict()

const featureContentIdentityV1Schema = z
  .object({
    schemaVersion: z.literal(1),
    feature: z
      .object({
        schemaVersion: z.literal(0),
        type: featureTypeSchema,
        parameters: featureContentParametersSchema,
        inputs: z.array(sha256Schema).max(1_024),
        inputRoles: z.array(bodyOutputRoleSchema.nullable()).max(1_024),
        references: z.array(contentReferenceSchema).max(4_096),
      })
      .strict()
      .superRefine((feature, context) => {
        if (feature.inputRoles.length !== feature.inputs.length) {
          context.addIssue({
            code: "custom",
            path: ["inputRoles"],
            message: "Feature input roles must match the canonical input slots.",
          })
        }
        if (!feature.inputRoles.some((role) => role !== null)) {
          context.addIssue({
            code: "custom",
            path: ["inputRoles"],
            message: "Feature input roles must declare at least one named role.",
          })
        }
      }),
    environment: featureContentEnvironmentSchema,
  })
  .strict()

const bodySlotContentIdentitySchema = z
  .object({
    inputIndex: z.number().int().min(0).max(7),
    contentHash: sha256Schema,
    outputRole: bodyOutputRoleSchema,
  })
  .strict()
const featureContentIdentityV2Schema = featureContentIdentityV0Schema.extend({
  schemaVersion: z.literal(2),
  feature: featureContentIdentityV0Schema.shape.feature
    .extend({
      inputs: z.array(sha256Schema).min(1).max(8),
      inputSlots: z.array(bodySlotContentIdentitySchema).min(2).max(8),
    })
    .superRefine((feature, context) => {
      const selected = new Set<string>()
      const producers = new Set<number>()
      for (const [index, slot] of feature.inputSlots.entries()) {
        if (feature.inputs[slot.inputIndex] !== slot.contentHash)
          context.addIssue({
            code: "custom",
            path: ["inputSlots", index],
            message: "Body slots must match their declared producer hash.",
          })
        const key = `${slot.inputIndex}:${slot.outputRole}`
        if (selected.has(key))
          context.addIssue({
            code: "custom",
            path: ["inputSlots", index],
            message: "Each exact body slot must be unique.",
          })
        selected.add(key)
        producers.add(slot.inputIndex)
      }
      if (producers.size !== feature.inputs.length)
        context.addIssue({
          code: "custom",
          path: ["inputSlots"],
          message: "Every declared producer must contribute an exact body slot.",
        })
    }),
})

export const featureContentIdentitySchema = z.discriminatedUnion("schemaVersion", [
  featureContentIdentityV0Schema,
  featureContentIdentityV1Schema,
  featureContentIdentityV2Schema,
])

export function serializeFeatureContentIdentity(input: unknown) {
  return canonicalJson(featureContentIdentitySchema.parse(input))
}

export const geometryLifecycleOperationSchema = z.enum([
  "box",
  "cylinder",
  "boolean-cut",
  "occt-box",
  "occt-cylinder",
  "occt-native-box",
  "occt-native-cylinder",
])

const requestEnvelopeSchema = z
  .object({
    protocolVersion: z.literal(GEOMETRY_PROTOCOL_VERSION),
    requestId: identifierSchema,
    documentId: identifierSchema,
    revision: nonNegativeIntegerSchema,
    generation: nonNegativeIntegerSchema,
  })
  .strict()

const responseEnvelopeSchema = requestEnvelopeSchema

export const kernelSpikeParametersSchema = z
  .object({
    boxSize: positiveVector3Schema,
    cylinderRadius: cadLengthSchema,
    cylinderHeight: cadLengthSchema,
    cylinderOrigin: vector3Schema,
    filletRadius: cadLengthSchema,
    meshTolerance: meshToleranceSchema,
    angularTolerance: finiteNumberSchema.min(0.001).max(Math.PI),
    lifecycleIterations: z.number().int().min(1).max(1_000),
    lifecycleOperation: geometryLifecycleOperationSchema.default("boolean-cut"),
    purgeAfterLifecycle: z.boolean().default(false),
  })
  .strict()
  .superRefine((parameters, context) => {
    const [boxLength, boxWidth, boxHeight] = parameters.boxSize
    const maximumFillet = Math.min(boxLength, boxWidth, boxHeight) / 2

    if (parameters.filletRadius >= maximumFillet) {
      context.addIssue({
        code: "custom",
        message: "Fillet radius must be smaller than half the smallest box dimension.",
        path: ["filletRadius"],
      })
    }
  })

const topologySpikeParametersBaseSchema = z
  .object({
    boxSize: positiveVector3Schema,
    holeCount: z.number().int().min(0).max(3),
    holeRadius: cadLengthSchema,
    holeSpacing: cadLengthSchema,
    holeCenter: vector2Schema,
    filletRadius: cadLengthSchema.nullable(),
  })
  .strict()

type TopologySpikeParameterValues = z.infer<typeof topologySpikeParametersBaseSchema>

function topologyHolesFitProfile(parameters: TopologySpikeParameterValues) {
  const [length, width] = parameters.boxSize
  const [centerX, centerY] = parameters.holeCenter
  const maximumHoleOffset = parameters.holeCount < 2 ? 0 : parameters.holeSpacing
  return (
    Math.abs(centerX) + maximumHoleOffset + parameters.holeRadius < length / 2 &&
    Math.abs(centerY) + parameters.holeRadius < width / 2
  )
}

function topologyHolesOverlap(parameters: TopologySpikeParameterValues) {
  if (parameters.holeCount === 2) return parameters.holeSpacing <= parameters.holeRadius
  if (parameters.holeCount === 3) return parameters.holeSpacing <= parameters.holeRadius * 2
  return false
}

function topologyFilletFits(parameters: TopologySpikeParameterValues) {
  return (
    parameters.filletRadius === null ||
    parameters.filletRadius < Math.min(...parameters.boxSize) / 2
  )
}

export const topologySpikeParametersSchema = topologySpikeParametersBaseSchema.superRefine(
  (parameters, context) => {
    if (!topologyHolesFitProfile(parameters)) {
      context.addIssue({
        code: "custom",
        message: "Topology spike holes must remain strictly inside the base profile.",
        path: ["holeCenter"],
      })
    }
    if (topologyHolesOverlap(parameters)) {
      context.addIssue({
        code: "custom",
        message: "Topology spike pattern holes must not overlap.",
        path: ["holeSpacing"],
      })
    }
    if (!topologyFilletFits(parameters)) {
      context.addIssue({
        code: "custom",
        message: "Topology spike fillet radius is too large for the base box.",
        path: ["filletRadius"],
      })
    }
  },
)

const initializeEngineRequestSchema = requestEnvelopeSchema.extend({
  type: z.literal("initializeEngine"),
})

const runKernelSpikeRequestSchema = requestEnvelopeSchema.extend({
  type: z.literal("runKernelSpike"),
  parameters: kernelSpikeParametersSchema,
})

const runTopologySpikeRequestSchema = requestEnvelopeSchema.extend({
  type: z.literal("runTopologySpike"),
  parameters: topologySpikeParametersSchema,
})

export const featureEvaluationDependencySchema = z
  .object({
    featureId: featureIdSchema,
    contentHash: sha256Schema,
    outputRole: bodyOutputRoleSchema.optional(),
  })
  .strict()

const featureEvaluationInputFields = {
  documentId: identifierSchema,
  featureId: featureIdSchema,
  content: featureContentIdentitySchema,
  contentHash: sha256Schema,
  dependencies: z.array(featureEvaluationDependencySchema).max(128),
  mesh: featureMeshPolicySchema,
} as const

const featureEvaluationInputBaseSchema = z.object(featureEvaluationInputFields)
type FeatureEvaluationInput = z.infer<typeof featureEvaluationInputBaseSchema>

const registeredFeatureDependencyLimits = new Map<string, number>(
  [1, 2, 3].map((version) => [
    `org.vibeshape.core.part-design@0.1.0:org.vibeshape.feature.part-design.loft#${version}`,
    version === 3 ? 128 : MAX_ANALYTICAL_LOFT_SECTIONS,
  ]),
)

registeredFeatureDependencyLimits.set(
  "org.vibeshape.core.part-design@0.1.0:org.vibeshape.feature.part-design.extrusion#8",
  66,
)

function validateFeatureEvaluationDependencyBudget(
  request: FeatureEvaluationInput,
  context: z.RefinementCtx,
) {
  const type = request.content.feature.type
  const key = `${type.moduleId}@${type.moduleVersion}:${type.typeId}#${type.schemaVersion}`
  const limit = registeredFeatureDependencyLimits.get(key) ?? 8
  if (request.dependencies.length > limit)
    context.addIssue({
      code: "custom",
      path: ["dependencies"],
      message: "Feature producer dependencies exceed the registered version budget.",
    })
}

function validateFeatureEvaluationInput(request: FeatureEvaluationInput, context: z.RefinementCtx) {
  if (request.dependencies.length !== request.content.feature.inputs.length) {
    context.addIssue({
      code: "custom",
      path: ["dependencies"],
      message: "Evaluation dependencies must match the canonical input slots.",
    })
    return
  }
  const featureIds = new Set<string>()
  for (const [index, dependency] of request.dependencies.entries()) {
    if (dependency.contentHash !== request.content.feature.inputs[index]) {
      context.addIssue({
        code: "custom",
        path: ["dependencies", index, "contentHash"],
        message: "Evaluation dependency hashes must preserve canonical input order.",
      })
    }
    if (featureIds.has(dependency.featureId)) {
      context.addIssue({
        code: "custom",
        path: ["dependencies", index, "featureId"],
        message: "Evaluation dependency feature IDs must be unique.",
      })
    }
    if (dependency.featureId === request.featureId) {
      context.addIssue({
        code: "custom",
        path: ["dependencies", index, "featureId"],
        message: "A feature cannot evaluate from its own prior shape.",
      })
    }
    const expectedRole =
      request.content.schemaVersion === 1
        ? (request.content.feature.inputRoles[index] ?? undefined)
        : undefined
    if (dependency.outputRole !== expectedRole) {
      context.addIssue({
        code: "custom",
        path: ["dependencies", index, "outputRole"],
        message: "Evaluation dependency output roles must preserve canonical input roles.",
      })
    }
    featureIds.add(dependency.featureId)
  }
}

export const featureEvaluationInputSchema = featureEvaluationInputBaseSchema
  .superRefine(validateFeatureEvaluationDependencyBudget)
  .superRefine(validateFeatureEvaluationInput)

const evaluateFeatureRequestSchema = requestEnvelopeSchema
  .extend({ type: z.literal("evaluateFeature"), ...featureEvaluationInputFields })
  .superRefine(validateFeatureEvaluationDependencyBudget)
  .superRefine(validateFeatureEvaluationInput)

const healthCheckRequestSchema = requestEnvelopeSchema.extend({
  type: z.literal("healthCheck"),
})

const disposeDocumentRequestSchema = requestEnvelopeSchema.extend({
  type: z.literal("disposeDocument"),
})

const cancelRequestSchema = requestEnvelopeSchema.extend({
  type: z.literal("cancel"),
  targetRequestId: identifierSchema,
})

const textureMeshRequestSchema = requestEnvelopeSchema.extend({
  type: z.literal("textureMesh"),
  mesh: surfaceTextureMeshSchema,
  layers: surfaceTextureMeshLayersSchema,
  quality: surfaceTextureQualitySchema,
})

export const geometryWorkerRequestSchema = z.discriminatedUnion("type", [
  initializeEngineRequestSchema,
  runKernelSpikeRequestSchema,
  runTopologySpikeRequestSchema,
  evaluateFeatureRequestSchema,
  healthCheckRequestSchema,
  disposeDocumentRequestSchema,
  cancelRequestSchema,
  textureMeshRequestSchema,
])

export const geometryProgressStageSchema = z.enum([
  "initializing",
  "creating-primitives",
  "boolean-cut",
  "fillet",
  "validation",
  "tessellation",
  "step-export",
  "step-import",
  "stl-export",
  "lifecycle-check",
  "feature-validation",
  "feature-evaluation",
  "feature-tessellation",
  "surface-texture",
  "complete",
])

const engineMetadataSchema = z
  .object({
    adapter: z.literal("replicad"),
    adapterVersion: z.string().min(1),
    replicadVersion: z.string().min(1),
    opencascadePackageVersion: z.string().min(1),
    opencascadeSourceRevision: z.string().min(1).nullable(),
    wasmBytes: nonNegativeIntegerSchema,
    initializedInMs: finiteNumberSchema.nonnegative(),
    featureContentEnvironment: featureContentEnvironmentSchema,
  })
  .strict()

const boundsSchema = z
  .object({
    min: vector3Schema,
    max: vector3Schema,
  })
  .strict()

const shapeMetricsSchema = z
  .object({
    valid: z.boolean(),
    volume: finiteNumberSchema.nonnegative(),
    surfaceArea: finiteNumberSchema.nonnegative(),
    bounds: boundsSchema,
    faceCount: nonNegativeIntegerSchema,
    edgeCount: nonNegativeIntegerSchema,
    solidCount: nonNegativeIntegerSchema,
  })
  .strict()

const meshPayloadSchema = z
  .object({
    positions: z.instanceof(Float32Array),
    precisePositions: z.instanceof(Float64Array).optional(),
    normals: z.instanceof(Float32Array),
    indices: z.instanceof(Uint32Array),
    triangleFaceIds: z.instanceof(Uint32Array),
  })
  .strict()
  .superRefine((mesh, context) => {
    const precise = mesh.precisePositions
    if (
      precise &&
      (precise.length !== mesh.positions.length ||
        precise.some(
          (value, index) =>
            !Number.isFinite(value) ||
            !Number.isFinite(mesh.positions[index]) ||
            mesh.positions[index] !== Math.fround(value),
        ))
    )
      context.addIssue({
        code: "custom",
        path: ["precisePositions"],
        message: "Precise mesh coordinates must be finite and match every display coordinate.",
      })
  })

const featureEvaluationBodySchema = z
  .object({
    representation: z.enum(["exact-solid", "triangle-mesh"]).optional(),
    outputRole: bodyOutputRoleSchema,
    shape: shapeMetricsSchema,
    mesh: meshPayloadSchema,
    topologyCandidates: topologyCandidatesSchema,
  })
  .strict()
  .superRefine((body, context) => {
    if (body.representation === "triangle-mesh") {
      if (
        body.shape.solidCount !== 0 ||
        body.topologyCandidates.length !== 0 ||
        body.shape.volume !== 0
      )
        context.addIssue({
          code: "custom",
          message: "Triangle meshes cannot claim exact solids, exact topology or exact volume.",
        })
      return
    }
    if (!body.shape.valid || body.shape.volume <= 0 || body.shape.solidCount !== 1) {
      context.addIssue({
        code: "custom",
        path: ["shape"],
        message: "Derived body geometry must be a valid positive-volume single solid.",
      })
    }
  })

const featureEvaluationBodiesSchema = z
  .array(featureEvaluationBodySchema)
  .max(256)
  .superRefine((bodies, context) => {
    const roles = new Set<string>()
    for (const [index, body] of bodies.entries()) {
      if (roles.has(body.outputRole)) {
        context.addIssue({
          code: "custom",
          path: [index, "outputRole"],
          message: "Derived body output roles must be unique.",
        })
      }
      roles.add(body.outputRole)
    }
  })

const operationHistoryStatsSchema = z
  .object({
    sourceCount: nonNegativeIntegerSchema,
    modifiedSourceCount: nonNegativeIntegerSchema,
    modifiedRelationCount: nonNegativeIntegerSchema,
    generatedSourceCount: nonNegativeIntegerSchema,
    generatedRelationCount: nonNegativeIntegerSchema,
    deletedSourceCount: nonNegativeIntegerSchema,
  })
  .strict()

const operationHistorySchema = z
  .object({
    booleanCut: z
      .object({
        vertices: operationHistoryStatsSchema,
        edges: operationHistoryStatsSchema,
        faces: operationHistoryStatsSchema,
        solids: operationHistoryStatsSchema,
      })
      .strict(),
    fillet: z
      .object({
        vertices: operationHistoryStatsSchema,
        edges: operationHistoryStatsSchema,
        faces: operationHistoryStatsSchema,
      })
      .strict(),
  })
  .strict()

const timingSchema = z
  .object({
    createPrimitivesMs: finiteNumberSchema.nonnegative(),
    booleanCutMs: finiteNumberSchema.nonnegative(),
    filletMs: finiteNumberSchema.nonnegative(),
    validationMs: finiteNumberSchema.nonnegative(),
    tessellationMs: finiteNumberSchema.nonnegative(),
    stepExportMs: finiteNumberSchema.nonnegative(),
    stepImportMs: finiteNumberSchema.nonnegative(),
    stlExportMs: finiteNumberSchema.nonnegative(),
    lifecycleCheckMs: finiteNumberSchema.nonnegative(),
    totalMs: finiteNumberSchema.nonnegative(),
  })
  .strict()

const lifecycleSchema = z
  .object({
    operation: geometryLifecycleOperationSchema,
    iterations: z.number().int().min(1).max(1_000),
    ownedShapesBefore: nonNegativeIntegerSchema,
    ownedShapesAfter: nonNegativeIntegerSchema,
    wasmHeapBytesBefore: nonNegativeIntegerSchema,
    wasmHeapBytesAfter: nonNegativeIntegerSchema,
    wasmHeapGrowthBytes: z.number().int().safe(),
    allocatorPurge: z
      .object({
        requested: z.boolean(),
        releasedBlocks: nonNegativeIntegerSchema,
      })
      .strict(),
  })
  .strict()

export const GEOMETRY_MEMORY_STAGES = [
  "initialized",
  "primitives-created",
  "boolean-completed",
  "fillet-completed",
  "validation-completed",
  "tessellation-completed",
  "step-exported",
  "step-imported",
  "stl-exported",
  "lifecycle-completed",
  "shapes-disposed",
] as const

export const geometryMemoryStageSchema = z.enum(GEOMETRY_MEMORY_STAGES)

const allocatorMetricsSchema = z
  .object({
    arenaBytes: nonNegativeIntegerSchema,
    allocatedBytes: nonNegativeIntegerSchema,
    freeBytes: nonNegativeIntegerSchema,
  })
  .strict()

const memoryProfileSchema = z
  .object({
    source: z.enum(["heap-capacity-only", "allocator-instrumented"]),
    snapshots: z
      .array(
        z
          .object({
            stage: geometryMemoryStageSchema,
            heapCapacityBytes: nonNegativeIntegerSchema,
            allocator: allocatorMetricsSchema.nullable(),
          })
          .strict(),
      )
      .length(geometryMemoryStageSchema.options.length),
  })
  .strict()

const exchangeMetricsSchema = z
  .object({
    stepBytes: nonNegativeIntegerSchema,
    stepFile: z.instanceof(Uint8Array),
    stlBytes: nonNegativeIntegerSchema,
    importedShape: shapeMetricsSchema,
    relativeVolumeError: finiteNumberSchema.nonnegative(),
  })
  .strict()
  .superRefine((exchange, context) => {
    if (exchange.stepBytes !== exchange.stepFile.byteLength) {
      context.addIssue({
        code: "custom",
        message: "STEP byte length does not match the transferred file.",
        path: ["stepBytes"],
      })
    }
  })

const initializedResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("initialized"),
  engine: engineMetadataSchema,
})

const progressResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("progress"),
  stage: geometryProgressStageSchema,
  fraction: finiteNumberSchema.min(0).max(1),
})

const kernelSpikeCompletedResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("kernelSpikeCompleted"),
  engine: engineMetadataSchema,
  shape: shapeMetricsSchema,
  history: operationHistorySchema,
  topologyCandidates: topologyCandidatesSchema,
  mesh: meshPayloadSchema,
  exchange: exchangeMetricsSchema,
  lifecycle: lifecycleSchema,
  memory: memoryProfileSchema,
  timings: timingSchema,
})

const topologySpikeCompletedResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("topologySpikeCompleted"),
  engine: engineMetadataSchema,
  shape: shapeMetricsSchema,
  topologyCandidates: topologyCandidatesSchema,
})

const featureEvaluatedResponseBaseSchema = responseEnvelopeSchema.extend({
  representation: z.enum(["exact-solid", "triangle-mesh"]).optional(),
  type: z.literal("featureEvaluated"),
  featureId: featureIdSchema,
  contentHash: sha256Schema,
  engine: engineMetadataSchema,
  shape: shapeMetricsSchema,
  topologyCandidates: topologyCandidatesSchema,
  mesh: meshPayloadSchema,
  bodies: featureEvaluationBodiesSchema.optional(),
  cache: z.object({ brepHit: z.boolean() }).strict(),
  timings: z
    .object({
      evaluationMs: finiteNumberSchema.nonnegative(),
      tessellationMs: finiteNumberSchema.nonnegative(),
      totalMs: finiteNumberSchema.nonnegative(),
    })
    .strict(),
})

type FeatureEvaluatedBodyEnvelope = Pick<
  z.infer<typeof featureEvaluatedResponseBaseSchema>,
  "shape" | "bodies" | "representation"
>

function validateMeshBodyCatalog(response: FeatureEvaluatedBodyEnvelope, context: z.RefinementCtx) {
  const bodies = response.bodies
  if (
    !bodies?.length ||
    response.shape.solidCount !== 0 ||
    bodies.some((body) => body.representation !== "triangle-mesh")
  )
    context.addIssue({
      code: "custom",
      message:
        "A triangle-mesh result requires a complete explicit mesh body catalog and zero exact solids.",
    })
}
function validateExactBodyCatalog(
  response: FeatureEvaluatedBodyEnvelope,
  context: z.RefinementCtx,
) {
  const bodies = response.bodies
  if (!bodies || bodies.length === 0) return
  if (bodies.some((body) => body.representation === "triangle-mesh"))
    context.addIssue({
      code: "custom",
      message: "Exact geometry cannot include a triangle-mesh body catalog.",
    })
  const aggregateSolidCount = bodies.reduce((total, body) => total + body.shape.solidCount, 0)
  if (bodies.length !== response.shape.solidCount) {
    context.addIssue({
      code: "custom",
      path: ["bodies"],
      message: "A non-empty derived body catalog must cover every root solid.",
    })
  }
  if (aggregateSolidCount > response.shape.solidCount) {
    context.addIssue({
      code: "custom",
      path: ["bodies"],
      message: "Derived body solids must not exceed the root shape solid count.",
    })
  }
  const resultBody = bodies.find((body) => body.outputRole === "result")
  if (resultBody && (bodies.length !== 1 || response.shape.solidCount !== 1)) {
    context.addIssue({
      code: "custom",
      path: ["bodies"],
      message: "The result body role requires a single-solid root and sole catalog entry.",
    })
  }
}
function validateFeatureEvaluationBodies(
  response: FeatureEvaluatedBodyEnvelope,
  context: z.RefinementCtx,
) {
  if (response.representation === "triangle-mesh") validateMeshBodyCatalog(response, context)
  else validateExactBodyCatalog(response, context)
}

const featureEvaluatedResponseSchema = featureEvaluatedResponseBaseSchema.superRefine(
  validateFeatureEvaluationBodies,
)

export const featureEvaluationEngineResultSchema = featureEvaluatedResponseBaseSchema
  .pick({
    representation: true,
    engine: true,
    shape: true,
    topologyCandidates: true,
    mesh: true,
    bodies: true,
    cache: true,
    timings: true,
  })
  .superRefine(validateFeatureEvaluationBodies)

const healthResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("health"),
  initialized: z.boolean(),
  activeDocuments: nonNegativeIntegerSchema,
  ownedShapeCount: nonNegativeIntegerSchema,
  wasmHeapBytes: nonNegativeIntegerSchema,
})

const documentDisposedResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("documentDisposed"),
  ownedShapeCount: nonNegativeIntegerSchema,
})

const requestCancelledResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("requestCancelled"),
  targetRequestId: identifierSchema,
  reason: z.enum(["cancelled", "stale-generation"]),
})

const cancellationAcceptedResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("cancellationAccepted"),
  targetRequestId: identifierSchema,
})

export const geometryDiagnosticCodeSchema = z.enum([
  "invalid-request",
  "unsupported-protocol-version",
  "engine-not-initialized",
  "kernel-initialization-failed",
  "geometry-operation-failed",
  "feature-content-environment-mismatch",
  "feature-content-hash-mismatch",
  "unsupported-feature-type",
  "invalid-feature-parameters",
  "invalid-feature-geometry",
  "missing-feature-dependency",
  "surface-texture-invalid-mesh",
  "surface-texture-resource-limit",
  "surface-texture-invalid-target",
  "surface-texture-invalid-displacement",
  "cancelled",
  "stale-generation",
  "internal-error",
])

const failureResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("failure"),
  diagnostic: z
    .object({
      code: geometryDiagnosticCodeSchema,
      message: z.string().min(1),
      stage: geometryProgressStageSchema.nullable(),
      retryable: z.boolean(),
    })
    .strict(),
})

const surfaceTexturePreviewedResponseSchema = responseEnvelopeSchema.extend({
  type: z.literal("surfaceTexturePreviewed"),
  mesh: surfaceTextureMeshSchema,
  statistics: surfaceTextureStatisticsSchema,
})

export const geometryWorkerResponseSchema = z.discriminatedUnion("type", [
  initializedResponseSchema,
  progressResponseSchema,
  kernelSpikeCompletedResponseSchema,
  topologySpikeCompletedResponseSchema,
  featureEvaluatedResponseSchema,
  healthResponseSchema,
  documentDisposedResponseSchema,
  cancellationAcceptedResponseSchema,
  requestCancelledResponseSchema,
  failureResponseSchema,
  surfaceTexturePreviewedResponseSchema,
])

export type KernelSpikeParameters = z.infer<typeof kernelSpikeParametersSchema>
export type TopologySpikeParameters = z.infer<typeof topologySpikeParametersSchema>
export type FeatureMeshPolicy = z.infer<typeof featureMeshPolicySchema>
export type GeometryExportFormat = z.infer<typeof geometryExportFormatSchema>
export type FeatureContentEnvironment = z.infer<typeof featureContentEnvironmentSchema>
export type FeatureContentIdentity = z.infer<typeof featureContentIdentitySchema>
export type HoleFeatureContentParameters = z.infer<typeof holeFeatureContentParametersSchema>
export type ExtrusionMultiProfileContentParameters = z.infer<
  typeof extrusionMultiProfileFeatureContentParametersSchema
>
export type RevolveMultiProfileContentParameters = z.infer<
  typeof revolveMultiProfileFeatureContentParametersSchema
>
export type FeatureEvaluationDependency = z.infer<typeof featureEvaluationDependencySchema>
export type GeometryWorkerRequest = z.infer<typeof geometryWorkerRequestSchema>
export type GeometryWorkerResponse = z.infer<typeof geometryWorkerResponseSchema>
export type GeometryRequestEnvelope = Pick<
  GeometryWorkerRequest,
  "protocolVersion" | "requestId" | "documentId" | "revision" | "generation"
>
export type GeometryTerminalResponse = Exclude<GeometryWorkerResponse, { type: "progress" }>
export type GeometryProgressStage = z.infer<typeof geometryProgressStageSchema>
export type GeometryMemoryStage = z.infer<typeof geometryMemoryStageSchema>
export type GeometryLifecycleOperation = z.infer<typeof geometryLifecycleOperationSchema>
export type GeometryDiagnosticCode = z.infer<typeof geometryDiagnosticCodeSchema>
export type TopologyCandidate = z.infer<typeof topologyCandidateSchema>
export type TopologySignature = z.infer<typeof topologySignatureSchema>
export type GeometryEngineMetadata = Extract<
  GeometryWorkerResponse,
  { type: "initialized" }
>["engine"]
export type KernelSpikeCompletedResponse = Extract<
  GeometryWorkerResponse,
  { type: "kernelSpikeCompleted" }
>
export type KernelSpikeEngineResult = Pick<
  KernelSpikeCompletedResponse,
  | "engine"
  | "shape"
  | "history"
  | "topologyCandidates"
  | "mesh"
  | "exchange"
  | "lifecycle"
  | "memory"
  | "timings"
>
export type TopologySpikeEngineResult = Pick<
  Extract<GeometryWorkerResponse, { type: "topologySpikeCompleted" }>,
  "engine" | "shape" | "topologyCandidates"
>
export type FeatureEvaluatedResponse = Extract<GeometryWorkerResponse, { type: "featureEvaluated" }>
export type FeatureEvaluationEngineResult = z.infer<typeof featureEvaluationEngineResultSchema>
