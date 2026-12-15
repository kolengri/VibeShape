import type { StructuralFdmSettings } from "@vibeshape/domain/lightweighting"
import { structuralMaterialCatalog } from "@vibeshape/domain/lightweighting-materials"
import type {
  StructuralMesh,
  StructuralOptimizationInput,
} from "@vibeshape/structural-optimization/contract"
import { generativeDesignInputSchema } from "@vibeshape/structural-optimization/generative-design"
import type { RegionFields } from "./lightweighting-model"

export type GenerativeBodyRole = "preserve" | "keep-out"
export type GenerativeBodyMesh = { role: GenerativeBodyRole; mesh: StructuralMesh }

export type GenerativeDesignFields = {
  retainedMassPercents: string
  additionalMaterialIds: string[]
  obstacles: { id: number; region: RegionFields }[]
  roundEdges: boolean
  fdm: Pick<StructuralFdmSettings, "buildDirection" | "supportMode"> & {
    minFeatureSizeMm: string
    layerHeightMm: string
    maxOverhangAngleDeg: string
  }
}

export function generativeDesignInput(
  analysis: StructuralOptimizationInput,
  fields: GenerativeDesignFields,
  currentMaterialName: string,
  bodies: readonly GenerativeBodyMesh[] = [],
) {
  const number = (value: string) => (value.trim() === "" ? Number.NaN : Number(value))
  const additional = fields.additionalMaterialIds.map((id) =>
    structuralMaterialCatalog.presets.find((preset) => preset.id === id),
  )
  if (additional.some((preset) => !preset)) return null
  const preserveBodies = bodies.filter(({ role }) => role === "preserve").map(({ mesh }) => mesh)
  const obstacleBodies = bodies.filter(({ role }) => role === "keep-out").map(({ mesh }) => mesh)
  const parsed = generativeDesignInputSchema.safeParse({
    schemaVersion: 1,
    analysis: {
      ...analysis,
      fdm: {
        ...fields.fdm,
        minFeatureSizeMm: number(fields.fdm.minFeatureSizeMm),
        layerHeightMm: number(fields.fdm.layerHeightMm),
        maxOverhangAngleDeg: number(fields.fdm.maxOverhangAngleDeg),
      },
      obstacleRegions: fields.obstacles.map(({ region }) => ({
        min: region.min.map(number),
        max: region.max.map(number),
      })),
      ...(preserveBodies.length ? { preserveBodies } : {}),
      ...(obstacleBodies.length ? { obstacleBodies } : {}),
      ...(fields.roundEdges &&
      fields.fdm.supportMode === "allowed" &&
      analysis.algorithm?.kind !== "adaptive-lattice"
        ? { roundEdges: true }
        : {}),
    },
    materials: [
      { id: "current", name: currentMaterialName, material: analysis.material },
      ...additional.flatMap((preset) =>
        preset ? [{ id: preset.id, name: preset.referenceName, material: preset.material }] : [],
      ),
    ],
    retainedMassFractions: fields.retainedMassPercents
      .split(",")
      .map((value) => number(value) / 100),
  })
  return parsed.success ? parsed.data : null
}
