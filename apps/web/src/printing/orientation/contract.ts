import { printRotationSchema as rotation } from "@vibeshape/print-analysis/orientation"
import { printPreparationInputSchema } from "@vibeshape/protocol"
import { z } from "zod"

const number = z.number().finite()
const sample = z.strictObject({
  position: z.tuple([number, number, number]),
  stress: z.tuple([number, number, number, number, number, number]),
})
const estimate = z.strictObject({
  rotation,
  dimensionsMm: z.tuple([number.positive(), number.positive(), number.positive()]),
  risk: number.nonnegative().nullable(),
  peakTensionMPa: number.nonnegative().nullable(),
  supportVolumeCm3: number.nonnegative(),
  columnWidthMm: number.nonnegative(),
  columns: z.array(z.strictObject({ x: number, y: number, bottom: number, top: number })).max(2000),
  heat: z.array(z.array(number.nonnegative()).max(250000)).max(1).nullable(),
})
const search = z.strictObject({
  strongest: estimate.nullable(),
  balanced: estimate.nullable(),
  fewestSupports: estimate,
  worstRisk: number.nonnegative().nullable(),
  candidateCount: z.number().int().positive(),
})

export const orientationRequest = z.discriminatedUnion("type", [
  z.strictObject({
    version: z.literal(2),
    type: z.literal("start"),
    meshes: printPreparationInputSchema.shape.meshes,
    samples: z.array(sample).max(100000),
    rotation,
  }),
  z.strictObject({ version: z.literal(2), type: z.literal("manual"), rotation }),
])
export const orientationResponse = z.discriminatedUnion("type", [
  z.strictObject({
    version: z.literal(2),
    type: z.literal("ready"),
    search: search.nullable(),
    estimate,
  }),
  z.strictObject({ version: z.literal(2), type: z.literal("manual"), estimate }),
  z.strictObject({ version: z.literal(2), type: z.literal("failure"), limit: z.boolean() }),
])
export type OrientationMessage = z.infer<typeof orientationRequest>
export type OrientationResult = z.infer<typeof orientationResponse>
