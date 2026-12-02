import { z } from "zod"
import { structuralMaterialSchema } from "./lightweighting"
import materialCatalog from "./lightweighting-materials.json"

export const structuralMaterialPresetIdSchema = z.enum([
  "pla",
  "petg",
  "abs",
  "asa",
  "pc-blend",
  "nylon",
  "aluminum-6061-t6",
  "steel-304",
])
export const structuralMaterialPresetSchema = z
  .object({
    id: structuralMaterialPresetIdSchema,
    referenceName: z.string().min(1).max(120),
    category: z.enum(["printed-plastic", "metal"]),
    basis: z.enum(["printed-horizontal", "printed-xy", "extruded-t6", "cold-rolled-sheet"]),
    material: structuralMaterialSchema,
    poissonRatioBasis: z.literal("assumed"),
    yieldStrengthBasis: z.enum(["sample-mean", "minimum-rp02"]),
    sourceRevision: z.string().min(1).max(120),
    sourceUrls: z.array(z.url()).min(1).max(3),
  })
  .strict()
export type StructuralMaterialPresetId = z.infer<typeof structuralMaterialPresetIdSchema>
export type StructuralMaterialPreset = z.infer<typeof structuralMaterialPresetSchema>
export const structuralMaterialCatalogSchema = z
  .object({
    schemaVersion: z.literal(1),
    presets: z.array(structuralMaterialPresetSchema).length(8),
    limitations: z.array(z.string().min(1).max(500)).min(1).max(8),
  })
  .strict()

// Published sample means (metals: stated minimum yield); Poisson ratios are explicit assumptions.
export const structuralMaterialCatalog = structuralMaterialCatalogSchema.parse(materialCatalog)
