import type { FeatureId } from "@vibeshape/domain/identifiers"
import { boxFeatureType, cylinderFeatureType } from "@vibeshape/domain/part-design"
import { unionFeatureTypeV2 } from "@vibeshape/domain/part-design-body-combination"
import { placementFeatureType } from "@vibeshape/domain/part-design-placement"
import { booleanFeatureTypeV2 } from "@vibeshape/domain/part-design-subtract"
import { createAngleQuantity, createLengthQuantity as mm } from "@vibeshape/domain/units"
import type { ViewerVector3 } from "@vibeshape/viewer/three-viewport"
import { z } from "zod"
import { nativeRecipe } from "../design-recipes/native-recipe"
import { rotatePlacementPoint } from "../placement/placement-manipulator"

const length = z.number().min(0.001).max(100_000)
const position = z.number().min(-100_000).max(100_000)
const angle = z.number().min(-360).max(360)
const gripSchema = z.strictObject({
  profile: z.enum(["round", "square"]),
  size: length,
  clearance: z.number().min(0).max(100_000),
  wall: length,
  length,
  pin: z.union([z.literal(0), length]),
  x: position,
  y: position,
  z: position,
  rx: angle,
  ry: angle,
  rz: angle,
})
type Grip = z.infer<typeof gripSchema>
const radians = (deg: number) => (deg * Math.PI) / 180

export function gripFrame(grip: Grip) {
  const rotate = (v: ViewerVector3) =>
    rotatePlacementPoint(v, radians(grip.rx), radians(grip.ry), radians(grip.rz))
  const bore = grip.size / 2 + grip.clearance
  const outer = bore + grip.wall
  return {
    center: [grip.x, grip.y, grip.z] as const,
    u: rotate([1, 0, 0]),
    v: rotate([0, 1, 0]),
    axis: rotate([0, 0, 1]),
    bore,
    outer,
    radius: grip.profile === "round" ? outer : outer * Math.SQRT2,
  }
}

const dot = (a: ViewerVector3, b: ViewerVector3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
function projectNormal(a: ViewerVector3, axis: ViewerVector3): ViewerVector3 {
  const s = dot(a, axis)
  return [a[0] - s * axis[0], a[1] - s * axis[1], a[2] - s * axis[2]]
}

// Bound each grip by its circumscribed cylinder. Both beam paths and any pin
// tools must clear the opposite finite grip, including its two shoulders.
function clearPath(from: Grip, to: Grip) {
  const a = gripFrame(from),
    b = gripFrame(to)
  const offset: ViewerVector3 = [to.x - from.x, to.y - from.y, to.z - from.z]
  const clears = (axis: ViewerVector3, radius: number) => {
    const p = projectNormal(offset, axis)
    const d = projectNormal(b.axis, axis)
    const limit = to.length / 2
    const t = dot(d, d) === 0 ? 0 : Math.max(-limit, Math.min(limit, -dot(p, d) / dot(d, d)))
    return Math.hypot(p[0] + t * d[0], p[1] + t * d[1], p[2] + t * d[2]) > radius + b.radius
  }
  return clears(a.axis, a.radius) && (!from.pin || clears(a.v, from.pin / 2))
}

export const jointMakerSchema = z
  .strictObject({
    fixed: gripSchema,
    loaded: gripSchema,
    width: length,
    thickness: length,
  })
  .superRefine(({ fixed, loaded }, context) => {
    for (const grip of [fixed, loaded]) {
      if (grip.pin >= Math.min(grip.size, grip.length))
        context.addIssue({ code: "custom", message: "pin" })
    }
    if (!clearPath(fixed, loaded) || !clearPath(loaded, fixed))
      context.addIssue({ code: "custom", message: "collision" })
  })
export type JointMakerInput = z.infer<typeof jointMakerSchema>

const common = {
  size: 16,
  clearance: 0.25,
  wall: 8.25,
  length: 33,
  pin: 0,
  y: 0,
  z: 0,
  ry: 0,
  rz: 0,
}
export const initialJoint: JointMakerInput = {
  fixed: { ...common, profile: "round", x: -27.5, rx: 0 },
  loaded: { ...common, profile: "square", x: 27.5, rx: -90 },
  width: 22,
  thickness: 22,
}

function body(featureId: FeatureId) {
  return { schemaVersion: 0, featureId, outputRole: "result" }
}

function toolAngles([x, y, z]: ViewerVector3): ViewerVector3 {
  return [0, Math.atan2(Math.hypot(x, y), z), Math.atan2(y, x)]
}

export function jointMakerRecipe(value: JointMakerInput) {
  const { fixed, loaded, width, thickness } = jointMakerSchema.parse(value)
  const { append, finish } = nativeRecipe("Joint Maker")
  function place(
    label: string,
    id: FeatureId,
    [x, y, z]: ViewerVector3,
    [rx, ry, rz]: ViewerVector3,
  ) {
    return append(
      label,
      placementFeatureType.type,
      {
        targetBody: body(id),
        translation: { x: mm(x), y: mm(y), z: mm(z) },
        rotation: {
          x: createAngleQuantity(rx),
          y: createAngleQuantity(ry),
          z: createAngleQuantity(rz),
        },
      },
      [id],
    )
  }
  function stock(label: string, grip: Grip, radius: number, height: number, transverse = false) {
    const frame = gripFrame(grip)
    const section = { centered: true, height: mm(height) }
    const id =
      transverse || grip.profile === "round"
        ? append(label, cylinderFeatureType.type, { ...section, radius: mm(radius) })
        : append(label, boxFeatureType.type, {
            ...section,
            width: mm(2 * radius),
            depth: mm(2 * radius),
          })
    return place(
      `Place ${label}`,
      id,
      frame.center,
      transverse ? toolAngles(frame.v) : [radians(grip.rx), radians(grip.ry), radians(grip.rz)],
    )
  }
  const x = loaded.x - fixed.x,
    y = loaded.y - fixed.y,
    z = loaded.z - fixed.z
  const span = Math.hypot(x, y, z)
  const blank = append("Joint bridge", boxFeatureType.type, {
    centered: true,
    width: mm(span),
    depth: mm(width),
    height: mm(thickness),
  })
  const bridge = place(
    "Place bridge",
    blank,
    [fixed.x + x / 2, fixed.y + y / 2, fixed.z + z / 2],
    [0, -Math.atan2(z, Math.hypot(x, y)), Math.atan2(y, x)],
  )
  const grips = [
    ["Fixed", fixed],
    ["Loaded", loaded],
  ] as const
  const parts = [
    bridge,
    ...grips.map(([name, g]) => stock(`${name} sleeve`, g, gripFrame(g).outer, g.length)),
  ]
  let result = append("Join grips", unionFeatureTypeV2.type, { bodies: parts.map(body) }, parts)

  // Cut after the union so an oblique bridge cannot block a through bore.
  const margin = Math.max(
    Math.hypot(width, thickness) / 2,
    ...grips.map(([, g]) => Math.hypot(gripFrame(g).radius, g.length / 2)),
  )
  const reach = 2 * (span + margin + 1)
  function cut(label: string, tool: FeatureId) {
    result = append(
      label,
      booleanFeatureTypeV2.type,
      {
        operation: "subtract",
        targetBody: body(result),
        toolBody: body(tool),
      },
      [result, tool],
    )
  }
  for (const [name, g] of grips) {
    cut(`${name} fit`, stock(`${name} profile`, g, gripFrame(g).bore, reach))
    if (g.pin) cut(`${name} pin hole`, stock(`${name} pin`, g, g.pin / 2, reach, true))
  }
  return finish()
}
