import { hasCertifiedPlane } from "@vibeshape/application/model-body-topology"
import {
  PrintOptimizationSetupError,
  preparePrintOptimization,
} from "@vibeshape/structural-optimization/print-optimization"
import type { LightweightingFields, LightweightingSource } from "./lightweighting-model"
import { sameLightweightingSource } from "./lightweighting-model"

export type PrintOptimizationFields = {
  captured: LightweightingSource | null
  bedFace: number | null
  preserveFaces: number[]
  cellSizeMm: string
  minFeatureSizeMm: string
  layerHeightMm: string
  stiffnessPercent: string
  strengthPercent: string
  maxIterations: string
  supportMode: "allowed" | "forbidden"
}

export function initialPrintOptimizationFields(
  source: LightweightingSource | null,
): PrintOptimizationFields {
  const defaults = defaultPrintOptimizationParameters(source)
  return {
    captured: source,
    bedFace: null,
    preserveFaces: [],
    cellSizeMm: String(defaults.cellSizeMm),
    minFeatureSizeMm: String(defaults.minFeatureSizeMm),
    layerHeightMm: String(defaults.layerHeightMm),
    stiffnessPercent: "90",
    strengthPercent: "90",
    maxIterations: "24",
    supportMode: "allowed",
  }
}

/** The editor and paired automation resolve the same geometry-dependent defaults. */
export function defaultPrintOptimizationParameters(source: LightweightingSource | null) {
  const bounds = source?.body.shape.bounds ?? { min: [0, 0, 0], max: [16, 8, 8] }
  const spans = bounds.max.map((value, axis) => value - (bounds.min[axis] ?? 0))
  const envelopeCell = Math.max(0.01, Math.min(Math.max(...spans) / 16, Math.min(...spans) / 4))
  const shape = source?.body.shape
  // Mean wall scale seeds resolution for hollow parts; FDM validation still proves coverage.
  const wallCell =
    shape && shape.volume > 0 && shape.surfaceArea > 0
      ? 2 ** Math.ceil(Math.log2(shape.volume / (2 * shape.surfaceArea)))
      : envelopeCell
  // Binary cell widths and a zero print-frame phase avoid nominal-width rounding artifacts.
  const cell = Math.max(0.01, 2 ** Math.floor(Math.log2(Math.min(envelopeCell, wallCell))))
  return {
    cellSizeMm: cell,
    minFeatureSizeMm: Math.max(0.8, cell),
    layerHeightMm: Math.min(0.2, cell),
  }
}

const numeric = (value: string) => (value.trim() === "" ? Number.NaN : Number(value))

export function samePrintOptimizationSource(
  current: LightweightingSource | null,
  captured: LightweightingSource | null,
) {
  return (
    captured !== null &&
    sameLightweightingSource(current, captured) &&
    current?.body.mesh.triangleFaceIds === captured.body.mesh.triangleFaceIds
  )
}

export function printFaceTriangles(
  source: LightweightingSource,
  bedFaceId: number,
  preserveFaceIds: readonly number[],
) {
  const preserved = new Set(preserveFaceIds)
  const selected = new Set([bedFaceId, ...preserved])
  const bindings = source.body.topologyCandidates.filter(
    (face) =>
      face.kind === "face" && face.meshFaceId !== undefined && selected.has(face.meshFaceId),
  )
  if (
    bindings.length !== selected.size ||
    new Set(bindings.map((face) => face.meshFaceId)).size !== selected.size
  )
    throw new PrintOptimizationSetupError(
      "invalid-settings",
      "The selected faces have no unique current native tessellation binding.",
    )
  const bed = bindings.find((face) => face.meshFaceId === bedFaceId)
  if (!bed || !hasCertifiedPlane(bed))
    throw new PrintOptimizationSetupError("nonplanar-bed", "Select an exact planar print face.")

  const bedTriangleIndices: number[] = []
  const preserveTriangleIndices: number[] = []
  source.body.mesh.triangleFaceIds.forEach((face, triangle) => {
    selected.delete(face)
    if (face === bedFaceId) bedTriangleIndices.push(triangle)
    if (preserved.has(face)) preserveTriangleIndices.push(triangle)
  })
  if (selected.size)
    throw new PrintOptimizationSetupError(
      "invalid-settings",
      "A selected face has no current native tessellation triangles.",
    )
  return { bedTriangleIndices, preserveTriangleIndices }
}

export function preparePrintFields(
  source: LightweightingSource,
  material: LightweightingFields,
  fields: PrintOptimizationFields,
) {
  if (!samePrintOptimizationSource(source, fields.captured) || fields.bedFace === null) return null
  const faces = printFaceTriangles(source, fields.bedFace, fields.preserveFaces)
  const prepared = preparePrintOptimization({
    mesh: {
      vertices: Array.from(source.body.mesh.precisePositions ?? source.body.mesh.positions),
      indices: Array.from(source.body.mesh.indices),
    },
    ...faces,
    material: {
      youngModulusMpa: numeric(material.youngModulusMpa),
      poissonRatio: numeric(material.poissonRatio),
      yieldStrengthMpa: numeric(material.yieldStrengthMpa),
      densityKgM3: numeric(material.densityKgM3),
    },
    cellSizeMm: numeric(fields.cellSizeMm),
    minFeatureSizeMm: numeric(fields.minFeatureSizeMm),
    layerHeightMm: numeric(fields.layerHeightMm),
    maxIterations: numeric(fields.maxIterations),
    minStiffnessFraction: numeric(fields.stiffnessPercent) / 100,
    minStrengthFraction: numeric(fields.strengthPercent) / 100,
    supportMode: fields.supportMode,
  })
  return {
    ...prepared,
    analysisContext: {
      scenarioBasis: "normalized-longest-span-end-clamped" as const,
      sourceToPrintFrame: prepared.frame,
      bedTriangleIndices: faces.bedTriangleIndices,
      materialModel: "isotropic-without-layer-adhesion" as const,
    },
  }
}
