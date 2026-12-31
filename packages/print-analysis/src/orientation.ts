import type { PrintPreparationMesh } from "@vibeshape/protocol"
import { type OrientationRotation, type Point, printRotationSchema } from "./mesh-geometry"
import { type OrientationStressSample, stressField } from "./orientation-stress"
import { type OrientationColumn, supportGeometry } from "./orientation-supports"

export { type OrientationRotation, printRotationSchema, undoPrintRotation } from "./mesh-geometry"
export type { OrientationStressSample } from "./orientation-stress"
export { exceedsOrientationBudget, type OrientationColumn } from "./orientation-supports"

export type OrientationEstimate = {
  rotation: OrientationRotation
  /** Combined XYZ spans of the rotated bodies, excluding supports. */
  dimensionsMm: Point
  supportVolumeCm3: number
  columnWidthMm: number
  columns: OrientationColumn[]
  /** Relative interlayer tension metric. Lower is better. Null without a load study. */
  risk: number | null
  peakTensionMPa: number | null
  /** Nearest-sample tension in MPa, one value per source vertex, in original mesh order. */
  heat: number[][] | null
}
export type OrientationSearch = {
  strongest: OrientationEstimate | null
  balanced: OrientationEstimate | null
  fewestSupports: OrientationEstimate
  worstRisk: number | null
  candidateCount: number
}

type Candidate = { rotation: OrientationRotation; flat: number; risk: number; supports: number }

function best(candidates: Candidate[], score: (candidate: Candidate) => number) {
  return candidates.reduce((a, b) => {
    const delta =
      score(a) - score(b) || a.supports - b.supports || a.risk - b.risk || b.flat - a.flat
    return delta <= 0 ? a : b
  })
}

function compromise(candidates: Candidate[], strong: Candidate, few: Candidate) {
  const riskSpan = few.risk - strong.risk
  const volumeSpan = strong.supports - few.supports
  if (riskSpan <= 0 || volumeSpan <= 0) return strong
  // Distance to the ideal (least risk, least support) on equally weighted axes.
  return best(candidates, (c) =>
    Math.hypot((c.risk - strong.risk) / riskSpan, (c.supports - few.supports) / volumeSpan),
  )
}

/** Disposable worker-local study. Stress positions and mesh vertices must share a model-space origin. */
export function createPrintOrientationAnalysis(
  meshes: readonly PrintPreparationMesh[],
  samples: readonly OrientationStressSample[] = [],
) {
  if (samples.length > 100_000) throw new Error("print-analysis.complexity-limit")
  if (samples.length && meshes.length !== 1)
    throw new Error("print-analysis.stress-requires-one-body")
  const geometry = supportGeometry(meshes)
  const stress = samples.length ? stressField(geometry.points, samples, geometry.volumeMm3) : null

  function evaluate(input: OrientationRotation): OrientationEstimate {
    const parsed = printRotationSchema.safeParse(input)
    if (!parsed.success) throw new Error("print-analysis.invalid-rotation")
    const rotation = parsed.data
    const measured = geometry.measure(rotation, true)
    if (!measured) throw new Error("print-analysis.invalid-rotation")
    const field = stress?.(measured.up, true) ?? { risk: null, peakTensionMPa: null, heat: null }
    return { rotation, dimensionsMm: measured.dimensionsMm, ...measured.support, ...field }
  }

  function search(): OrientationSearch {
    const candidates: Candidate[] = []
    for (const rotation of geometry.candidates()) {
      const measured = geometry.measure(rotation, false)
      if (!measured) continue
      candidates.push({
        rotation,
        flat: measured.flat,
        supports: measured.support.supportVolumeCm3,
        risk: stress?.(measured.up, false).risk ?? 0,
      })
    }
    if (!candidates.length) throw new Error("print-analysis.no-stable-orientation")
    const few = best(candidates, (c) => c.supports)
    const strong = best(candidates, (c) => c.risk)
    const balanced = compromise(candidates, strong, few)
    return {
      candidateCount: candidates.length,
      fewestSupports: evaluate(few.rotation),
      strongest: stress ? evaluate(strong.rotation) : null,
      balanced: stress ? evaluate(balanced.rotation) : null,
      worstRisk: stress ? Math.max(...candidates.map((c) => c.risk)) : null,
    }
  }
  return { evaluate, search }
}
