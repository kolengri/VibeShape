import { z } from "zod"
import { partIdSchema } from "./identifiers"

export const MAX_PRINT_PLATES = 32
export const MAX_PRINT_PLATE_PARTS = 64

const dimension = z.number().positive().max(100_000)
const position = z.number().min(-10_000).max(10_000)
const rotation = z.number().min(-180).max(180)

export const printPlateBedSchema = z
  .strictObject({
    width: dimension,
    depth: dimension,
    height: dimension,
    margin: z.number().nonnegative(),
  })
  .refine(({ width, depth, margin }) => margin * 2 < Math.min(width, depth), {
    path: ["margin"],
    message: "Bed margin must leave a printable area.",
  })

export const printPlatePoseSchema = z.strictObject({
  x: position,
  y: position,
  rotationX: rotation,
  rotationY: rotation,
  rotationZ: rotation,
})

const assignmentSchema = printPlatePoseSchema.extend({ partId: partIdSchema })
export const printPlateSchema = z
  .strictObject({
    id: z.uuid(),
    name: z.string().trim().min(1).max(128),
    bed: printPlateBedSchema,
    parts: z.array(assignmentSchema).max(MAX_PRINT_PLATE_PARTS),
  })
  .refine(({ parts }) => new Set(parts.map(({ partId }) => partId)).size === parts.length, {
    path: ["parts"],
    message: "Each part can appear once per print plate.",
  })

export const printPlatesSchema = z
  .array(printPlateSchema)
  .max(MAX_PRINT_PLATES)
  .refine((plates) => new Set(plates.map(({ id }) => id)).size === plates.length, {
    message: "Print plate IDs must be unique.",
  })

export const replacePrintPlatesChangeSchema = z.strictObject({
  kind: z.literal("print-plates.replace"),
  plates: printPlatesSchema,
})

export type PrintPlateBed = z.infer<typeof printPlateBedSchema>
export type PrintPlatePose = z.infer<typeof printPlatePoseSchema>
export type PrintPlate = z.infer<typeof printPlateSchema>
export type ReplacePrintPlatesChange = z.infer<typeof replacePrintPlatesChangeSchema>

/** Rotate in X/Y/Z order, center the XY bounds at the saved coordinates, and drop to Z=0. */
export function positionPrintPlateMesh(
  positions: ArrayLike<number>,
  pose: PrintPlatePose,
  output?: number[],
) {
  const rx = (pose.rotationX * Math.PI) / 180
  const ry = (pose.rotationY * Math.PI) / 180
  const rz = (pose.rotationZ * Math.PI) / 180
  const [cosX, sinX, cosY, sinY, cosZ, sinZ] = [
    Math.cos(rx),
    Math.sin(rx),
    Math.cos(ry),
    Math.sin(ry),
    Math.cos(rz),
    Math.sin(rz),
  ] as const
  let minX = Infinity
  let minY = Infinity
  let minZ = Infinity
  let maxX = -Infinity
  let maxY = -Infinity
  let maxZ = -Infinity
  for (let index = 0; index < positions.length; index += 3) {
    const x = positions[index] as number
    const y = positions[index + 1] as number
    const z = positions[index + 2] as number
    const y1 = y * cosX - z * sinX
    const z1 = y * sinX + z * cosX
    const x2 = x * cosY + z1 * sinY
    const z2 = -x * sinY + z1 * cosY
    const x3 = x2 * cosZ - y1 * sinZ
    const y3 = x2 * sinZ + y1 * cosZ
    minX = Math.min(minX, x3)
    minY = Math.min(minY, y3)
    minZ = Math.min(minZ, z2)
    maxX = Math.max(maxX, x3)
    maxY = Math.max(maxY, y3)
    maxZ = Math.max(maxZ, z2)
    if (output) {
      output[index] = x3
      output[index + 1] = y3
      output[index + 2] = z2
    }
  }
  const dx = pose.x - (minX + maxX) / 2
  const dy = pose.y - (minY + maxY) / 2
  if (output)
    for (let index = 0; index < output.length; index += 3) {
      output[index] = (output[index] as number) + dx
      output[index + 1] = (output[index + 1] as number) + dy
      output[index + 2] = (output[index + 2] as number) - minZ
    }
  return { minX: minX + dx, maxX: maxX + dx, minY: minY + dy, maxY: maxY + dy, height: maxZ - minZ }
}

export function printPlateBoundsFit(
  bounds: { minX: number; maxX: number; minY: number; maxY: number; height: number },
  bed: PrintPlateBed,
): boolean {
  const tolerance = 1e-6
  const halfWidth = bed.width / 2 - bed.margin + tolerance
  const halfDepth = bed.depth / 2 - bed.margin + tolerance
  return (
    bounds.minX >= -halfWidth &&
    bounds.maxX <= halfWidth &&
    bounds.minY >= -halfDepth &&
    bounds.maxY <= halfDepth &&
    bounds.height <= bed.height + tolerance
  )
}
