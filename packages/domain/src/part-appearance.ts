import { z } from "zod"
import { partIdSchema } from "./identifiers"
import presets from "./part-appearance-presets.json"

export const appearancePresetIdSchema = z.enum([
  "aluminum-satin",
  "steel-brushed",
  "stainless-steel",
  "brass",
  "copper",
  "chrome",
  "anodized-black",
  "abs-white",
  "abs-black",
  "abs-grey",
  "polycarbonate-clear",
  "nylon-natural",
])
export type AppearancePresetId = z.infer<typeof appearancePresetIdSchema>

export type AppearanceMaterial = Readonly<{
  /** Display color in sRGB; these presets make no physical material claims. */
  color: string
  roughness: number
  metalness: number
  opacity: number
}>

/** Stable IDs and display data only; hosts own localized labels. */
export const appearancePresets: Readonly<Record<AppearancePresetId, AppearanceMaterial>> = presets

export const appearanceColorSchema = z
  .string()
  .regex(/^#[0-9a-fA-F]{6}$/, "An appearance color must use #RRGGBB.")
  .brand<"AppearanceColor">()
export type AppearanceColor = z.infer<typeof appearanceColorSchema>
export const partAppearanceValueSchema = z
  .object({
    presetId: appearancePresetIdSchema.nullable(),
    color: appearanceColorSchema.optional(),
  })
  .strict()
export type PartAppearanceValue = Readonly<z.infer<typeof partAppearanceValueSchema>>
export const partAppearanceSchema = z
  .object({ partId: partIdSchema, appearance: partAppearanceValueSchema })
  .strict()
export type PartAppearance = Readonly<z.infer<typeof partAppearanceSchema>>

export const setPartAppearanceChangeSchema = z
  .object({
    kind: z.literal("part.set-appearance"),
    partId: partIdSchema,
    appearance: partAppearanceValueSchema.nullable(),
  })
  .strict()
export type SetPartAppearanceChange = Readonly<z.infer<typeof setPartAppearanceChangeSchema>>

/** Display color without a preset uses neutral dielectric shading; it is not a material claim. */
const customColorMaterial = { roughness: 0.6, metalness: 0, opacity: 1 } as const

/** Resolves the displayed appearance of a part; null keeps the host's default body display. */
export function resolvePartAppearanceMaterial(
  appearance: PartAppearanceValue | null | undefined,
): AppearanceMaterial | null {
  if (!appearance) return null
  const preset = appearance.presetId ? appearancePresets[appearance.presetId] : null
  if (preset) return appearance.color ? { ...preset, color: appearance.color } : preset
  return appearance.color ? { ...customColorMaterial, color: appearance.color } : null
}
