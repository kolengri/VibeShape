import {
  structuralMaterialSchema,
  structuralOptimizationSettingsSchema,
  structuralSurfaceRegionSchema,
} from "@vibeshape/domain/lightweighting"
import { z } from "zod"
import { structuralMeshSchema, structuralSolverFailureSchema } from "./contract"

const facets = structuralSurfaceRegionSchema.shape.triangleIndices
export const directionalStressInputSchema = z
  .object({
    mesh: structuralMeshSchema,
    fixedFacets: facets,
    loadedFacets: facets,
    forceN: structuralOptimizationSettingsSchema.shape.loadCases.element.shape.forceN,
    material: structuralMaterialSchema
      .pick({ youngModulusMpa: true, poissonRatio: true })
      .optional(),
  })
  .strict()
  .refine(({ mesh, fixedFacets, loadedFacets }) => {
    const count = mesh.indices.length / 3
    const fixed = new Set(fixedFacets)
    return (
      fixedFacets.every((index) => index < count) &&
      loadedFacets.every((index) => index < count && !fixed.has(index))
    )
  }, "Fixed and loaded triangles must be distinct and reference the captured mesh.")

export const directionalStressRequestSchema = directionalStressInputSchema.safeExtend({
  schemaVersion: z.literal(1),
  kind: z.literal("directional-stress"),
  material: structuralMaterialSchema,
})

const finite = z.number().finite()
const sample = z
  .object({
    position: z.tuple([finite, finite, finite]),
    stress: z.tuple([finite, finite, finite, finite, finite, finite]),
  })
  .strict()
const samples = z
  .array(sample)
  .min(1)
  .max(17 ** 3)
  .refine(
    (values) =>
      values.some(({ stress }) => stress.some((value) => value !== 0)) &&
      new Set(values.map(({ position }) => position.join(","))).size === values.length,
    "Directional stress requires distinct cell centers and a nonzero stress field.",
  )
export const directionalStressResponseSchema = z.discriminatedUnion("ok", [
  z.object({ ok: z.literal(true), result: samples }).strict(),
  structuralSolverFailureSchema,
])

export type DirectionalStressRequest = z.infer<typeof directionalStressRequestSchema>
export type DirectionalStressInput = z.infer<typeof directionalStressInputSchema>
/** Model-space position in mm, then signed xx, yy, zz, xy, yz, zx stresses in MPa. */
export type DirectionalStressSample = z.infer<typeof sample>
