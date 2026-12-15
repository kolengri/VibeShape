import { z } from "zod"

const coordinate = z.number().finite().min(-100_000).max(100_000)
const vector = z.tuple([coordinate, coordinate, coordinate])
const structuralBoxRegionSchema = z
  .object({ min: vector, max: vector })
  .strict()
  .refine(({ min, max }) => min.every((value, axis) => value <= (max[axis] ?? value - 1)), {
    message: "Region minima must not exceed maxima.",
  })
export const structuralSurfaceRegionSchema = z
  .object({
    kind: z.literal("surface"),
    triangleIndices: z
      .array(z.number().int().nonnegative())
      .min(1)
      .refine((indices) => new Set(indices).size === indices.length, {
        message: "Surface triangle indices must be unique.",
      }),
    depthMm: z.number().finite().positive().max(100_000),
  })
  .strict()
export const structuralRegionSchema = z.union([
  structuralBoxRegionSchema,
  structuralSurfaceRegionSchema,
])
const structuralObstacleRegionSchema = structuralBoxRegionSchema.refine(
  ({ min, max }) => min.every((value, axis) => value < (max[axis] ?? value)),
  { message: "Obstacle boxes must have positive extent on every axis." },
)
export type StructuralRegion = z.infer<typeof structuralRegionSchema>
export type StructuralSurfaceRegion = z.infer<typeof structuralSurfaceRegionSchema>
const structuralLoadForceSchema = z
  .tuple([
    z.number().finite().min(-1_000_000).max(1_000_000),
    z.number().finite().min(-1_000_000).max(1_000_000),
    z.number().finite().min(-1_000_000).max(1_000_000),
  ])
  .refine((force) => force.some((component) => component !== 0), "Force must be nonzero.")
const structuralLoadTermSchema = z
  .object({ region: structuralRegionSchema, forceN: structuralLoadForceSchema })
  .strict()
const structuralRelativePerformanceSchema = z
  .object({
    minStiffnessFraction: z.number().finite().positive().max(1),
    minStrengthFraction: z.number().finite().positive().max(1),
  })
  .strict()
const minimumMassObjectiveSchema = z.object({ kind: z.literal("minimize-mass") }).strict()
const stiffnessObjectiveSchema = z
  .object({
    kind: z.literal("maximize-stiffness"),
    retainedMassFraction: z.number().finite().min(0.1).max(1),
  })
  .strict()
const structuralObjectiveSchema = z.discriminatedUnion("kind", [
  minimumMassObjectiveSchema,
  stiffnessObjectiveSchema,
])
export const structuralFdmSettingsSchema = z
  .object({
    buildDirection: z.enum(["+x", "-x", "+y", "-y", "+z", "-z"]),
    supportMode: z.enum(["forbidden", "allowed"]),
    minFeatureSizeMm: z.number().finite().min(0.01).max(100_000),
    layerHeightMm: z.number().finite().min(0.001).max(100_000),
    maxOverhangAngleDeg: z.number().finite().min(0).max(89),
  })
  .strict()
export type StructuralFdmSettings = z.infer<typeof structuralFdmSettingsSchema>
export const structuralAlgorithmSettingsSchema = z.discriminatedUnion("kind", [
  z
    .object({
      kind: z.literal("simp"),
      volumeFraction: z.number().finite().min(0.1).max(1),
      filterRadiusMm: z.number().finite().min(0.01).max(100_000),
      penalty: z.number().finite().min(1).max(5),
    })
    .strict(),
  z
    .object({
      kind: z.literal("adaptive-lattice"),
      lattice: z.enum(["gyroid", "schwarz-p", "schwarz-d"]),
      cellPeriodMm: z.number().finite().min(0.01).max(100_000),
      minWallThicknessMm: z.number().finite().min(0.01).max(100_000),
      maxWallThicknessMm: z.number().finite().min(0.01).max(100_000),
      skinThicknessMm: z.number().finite().min(0).max(100_000),
      field: z.enum(["strain-energy", "von-mises"]),
      gamma: z.number().finite().min(0.1).max(8),
    })
    .strict(),
  z
    .object({
      kind: z.literal("beso"),
      volumeFraction: z.number().finite().min(0.1).max(1),
      filterRadiusMm: z.number().finite().min(0.01).max(100_000),
      evolutionRate: z.number().finite().min(0.01).max(0.5),
    })
    .strict(),
])
export type StructuralAlgorithmSettings = z.infer<typeof structuralAlgorithmSettingsSchema>

type LatticeSettings = Extract<StructuralAlgorithmSettings, { kind: "adaptive-lattice" }>
type AlgorithmIssue = (key: string, message: string) => void

function refineTopologySettings(
  settings: Exclude<StructuralAlgorithmSettings, LatticeSettings>,
  cellSizeMm: number,
  objective: z.infer<typeof structuralObjectiveSchema> | undefined,
  reject: AlgorithmIssue,
) {
  if (settings.filterRadiusMm < cellSizeMm)
    reject("filterRadiusMm", "The topology filter radius must be at least one cell.")
  if (
    objective?.kind === "maximize-stiffness" &&
    objective.retainedMassFraction !== settings.volumeFraction
  )
    reject(
      "volumeFraction",
      "Topology volume fraction must match the stiffness objective retained fraction.",
    )
}

function refineLatticeSettings(
  settings: LatticeSettings,
  cellSizeMm: number,
  reject: AlgorithmIssue,
) {
  if (settings.cellPeriodMm < 8 * cellSizeMm)
    reject("cellPeriodMm", "TPMS requires at least eight cells per period.")
  if (settings.minWallThicknessMm < 2 * cellSizeMm)
    reject("minWallThicknessMm", "TPMS minimum wall thickness requires at least two cells.")
  if (
    settings.maxWallThicknessMm < settings.minWallThicknessMm ||
    settings.maxWallThicknessMm > settings.cellPeriodMm / 2
  )
    reject(
      "maxWallThicknessMm",
      "Maximum wall thickness must lie between minimum thickness and half a period.",
    )
  if (settings.skinThicknessMm > 0 && settings.skinThicknessMm < cellSizeMm)
    reject("skinThicknessMm", "A nonzero skin requires at least one cell.")
}

export const structuralOptimizationSettingsSchema = z
  .object({
    objective: structuralObjectiveSchema.optional(),
    algorithm: structuralAlgorithmSettingsSchema.optional(),
    fdm: structuralFdmSettingsSchema.optional(),
    relativePerformance: structuralRelativePerformanceSchema.optional(),
    material: z
      .object({
        youngModulusMpa: z.number().finite().min(0.001).max(1_000_000),
        poissonRatio: z.number().finite().min(0).max(0.45),
        yieldStrengthMpa: z.number().finite().min(0.000001).max(100_000),
        densityKgM3: z.number().finite().min(0.001).max(100_000),
      })
      .strict(),
    safetyFactor: z.number().finite().min(1).max(100),
    maxDisplacementMm: z.number().finite().min(1e-9).max(100_000),
    cellSizeMm: z.number().finite().min(0.01).max(100_000),
    supports: z.array(structuralRegionSchema).min(1),
    loadCases: z
      .array(
        z
          .object({
            name: z.string().trim().min(1).max(80),
            region: structuralRegionSchema,
            forceN: structuralLoadForceSchema,
            additionalLoads: z.array(structuralLoadTermSchema).min(1).optional(),
          })
          .strict(),
      )
      .min(1)
      .refine((cases) => new Set(cases.map(({ name }) => name)).size === cases.length, {
        message: "Load case names must be unique.",
      }),
    preserveRegions: z.array(structuralRegionSchema),
    obstacleRegions: z.array(structuralObstacleRegionSchema).optional(),
    maxIterations: z.number().int().min(0),
  })
  .strict()
  .refine(({ fdm, cellSizeMm }) => !fdm || fdm.layerHeightMm <= cellSizeMm, {
    path: ["fdm", "layerHeightMm"],
    message: "FDM layer height must not exceed the voxel cell size for one-slice support coverage.",
  })
  .superRefine(({ algorithm, objective, cellSizeMm }, context) => {
    if (!algorithm) return
    const reject = (key: string, message: string) =>
      context.addIssue({ code: "custom", path: ["algorithm", key], message })
    if (algorithm.kind !== "adaptive-lattice")
      refineTopologySettings(algorithm, cellSizeMm, objective, reject)
    else refineLatticeSettings(algorithm, cellSizeMm, reject)
  })
export const structuralMaterialSchema = structuralOptimizationSettingsSchema.shape.material
export type StructuralMaterial = z.infer<typeof structuralMaterialSchema>
const nonnegative = z.number().finite().nonnegative()
const positive = z.number().finite().positive()
const caseMetrics = z
  .object({
    name: z.string().min(1).max(80),
    maxVonMisesMpa: nonnegative,
    maxDisplacementMm: nonnegative,
    safetyFactor: positive,
    complianceNmm: nonnegative,
  })
  .strict()
const metrics = z
  .object({
    volumeMm3: positive,
    massKg: positive,
    maxVonMisesMpa: nonnegative,
    maxDisplacementMm: nonnegative,
    safetyFactor: positive,
    cases: z.array(caseMetrics).min(1),
  })
  .strict()
const structuralFdmMetricsSchema = z
  .object({
    unsupportedAreaMm2: nonnegative,
    requiresSupports: z.boolean(),
    minFeatureSizeBoundMm: positive,
    buildHeightMm: positive,
  })
  .strict()
export const structuralFdmSummarySchema = z
  .object({
    settings: structuralFdmSettingsSchema,
    approximation: z.literal("conservative-voxel"),
    minimumFeatureCubeCells: z.number().int().min(1),
    horizontalReachMm: nonnegative,
    buildPlateCoordinateMm: coordinate,
    baseline: structuralFdmMetricsSchema,
    optimized: structuralFdmMetricsSchema,
  })
  .strict()
export type StructuralFdmSummary = z.infer<typeof structuralFdmSummarySchema>

function fdmMetricsMatch(
  metrics: StructuralFdmSummary["baseline"],
  settings: StructuralFdmSettings,
  cellSizeMm: number,
  cubeCells: number,
) {
  const heightCells = metrics.buildHeightMm / cellSizeMm
  return (
    metrics.minFeatureSizeBoundMm >= settings.minFeatureSizeMm &&
    metrics.minFeatureSizeBoundMm <= cubeCells * cellSizeMm + cellSizeMm * 1e-6 &&
    metrics.requiresSupports === metrics.unsupportedAreaMm2 > 0 &&
    (settings.supportMode === "allowed" || !metrics.requiresSupports) &&
    heightCells >= cubeCells &&
    Math.abs(heightCells - Math.round(heightCells)) <= 1e-8
  )
}

/** Semantic association after both payloads have passed their runtime schemas. */
export function structuralFdmSummaryMatches(
  summary: StructuralFdmSummary | undefined,
  settings: StructuralFdmSettings | undefined,
  cellSizeMm: number,
): boolean {
  if (!settings) return summary === undefined
  if (!summary || !Number.isFinite(cellSizeMm) || cellSizeMm < 0.01 || cellSizeMm > 100_000)
    return false
  if (settings.layerHeightMm > cellSizeMm) return false
  const keys = [
    "buildDirection",
    "supportMode",
    "minFeatureSizeMm",
    "layerHeightMm",
    "maxOverhangAngleDeg",
  ] as const
  const nominalCubeCells = Math.ceil(settings.minFeatureSizeMm / cellSizeMm)
  const cubeCells = summary.minimumFeatureCubeCells
  const cubeCountMatches = cubeCells === nominalCubeCells || cubeCells === nominalCubeCells + 1
  // An extra cell must establish strictly more resolved width than the nominal cube.
  const largerCubeProven =
    cubeCells === nominalCubeCells ||
    [summary.baseline, summary.optimized].every(
      (metrics) => metrics.minFeatureSizeBoundMm > nominalCubeCells * cellSizeMm,
    )
  const reach = settings.layerHeightMm * Math.tan((settings.maxOverhangAngleDeg * Math.PI) / 180)
  return (
    keys.every((key) => summary.settings[key] === settings[key]) &&
    cubeCountMatches &&
    largerCubeProven &&
    Math.abs(summary.horizontalReachMm - reach) <= Math.max(1e-12, reach * 1e-10) &&
    summary.optimized.buildHeightMm <= summary.baseline.buildHeightMm &&
    [summary.baseline, summary.optimized].every((metrics) =>
      fdmMetricsMatch(metrics, settings, cellSizeMm, cubeCells),
    )
  )
}
const simpAlgorithmSchema = structuralAlgorithmSettingsSchema.options[0]
const latticeAlgorithmSchema = structuralAlgorithmSettingsSchema.options[1]
export const structuralAlgorithmSummarySchema = z.discriminatedUnion("kind", [
  z
    .object({
      kind: z.literal("simp"),
      settings: simpAlgorithmSchema,
      densityIterations: z.number().int().min(0),
      converged: z.boolean(),
      maxDensityChange: z.number().finite().min(0).max(1),
      targetCellCount: z.number().int().min(1),
      achievedCellCount: z.number().int().min(1),
      targetStatus: z.enum(["reached", "not-reached"]),
      projectionEvaluations: z.number().int().min(0),
    })
    .strict(),
  z
    .object({
      kind: z.literal("adaptive-lattice"),
      settings: latticeAlgorithmSchema,
      fieldMin: z.number().finite().nonnegative(),
      fieldMax: z.number().finite().nonnegative(),
      requestedWallMinMm: z.number().finite().positive(),
      requestedWallMaxMm: z.number().finite().positive(),
      minimumFeatureSizeBoundMm: z.number().finite().positive(),
      projectionEvaluations: z.number().int().min(0),
      thresholdPasses: z.number().int().min(0),
    })
    .strict(),
  z
    .object({
      kind: z.literal("beso"),
      settings: structuralAlgorithmSettingsSchema.options[2],
      evolutionIterations: z.number().int().nonnegative(),
      reintroducedCellCount: z.number().int().nonnegative(),
      targetCellCount: z.number().int().positive(),
      achievedCellCount: z.number().int().positive(),
      targetStatus: z.enum(["reached", "not-reached"]),
      projectionEvaluations: z.number().int().nonnegative(),
    })
    .strict(),
])
export type StructuralAlgorithmSummary = z.infer<typeof structuralAlgorithmSummarySchema>

function topologyEvidenceMatches(
  summary: Exclude<StructuralAlgorithmSummary, { kind: "adaptive-lattice" }>,
  settings: Exclude<StructuralAlgorithmSettings, LatticeSettings>,
  cellSizeMm: number,
  initialCellCount: number,
  finalCellCount: number,
) {
  const target = Math.ceil(initialCellCount * settings.volumeFraction)
  return [
    settings.filterRadiusMm >= cellSizeMm,
    summary.targetCellCount === target,
    summary.achievedCellCount === finalCellCount,
    finalCellCount >= target,
    (summary.targetStatus === "reached") === (finalCellCount === target),
    summary.kind === "simp"
      ? summary.converged === (summary.densityIterations > 0 && summary.maxDensityChange <= 0.01)
      : summary.reintroducedCellCount <= initialCellCount &&
        (summary.reintroducedCellCount === 0 || summary.projectionEvaluations >= 2),
  ].every(Boolean)
}

function latticeEvidenceMatches(
  summary: Extract<StructuralAlgorithmSummary, { kind: "adaptive-lattice" }>,
  settings: LatticeSettings,
  cellSizeMm: number,
) {
  return [
    settings.cellPeriodMm >= 8 * cellSizeMm,
    settings.minWallThicknessMm >= 2 * cellSizeMm,
    settings.maxWallThicknessMm >= settings.minWallThicknessMm,
    settings.maxWallThicknessMm <= settings.cellPeriodMm / 2,
    settings.skinThicknessMm === 0 || settings.skinThicknessMm >= cellSizeMm,
    summary.fieldMin <= summary.fieldMax,
    summary.requestedWallMinMm >= settings.minWallThicknessMm,
    summary.requestedWallMaxMm <= settings.maxWallThicknessMm,
    summary.requestedWallMinMm <= summary.requestedWallMaxMm,
    summary.minimumFeatureSizeBoundMm >= settings.minWallThicknessMm,
    summary.minimumFeatureSizeBoundMm <=
      Math.ceil(settings.minWallThicknessMm / cellSizeMm) * cellSizeMm + cellSizeMm * 1e-6,
  ].every(Boolean)
}

function algorithmExecutionMatches(
  summary: StructuralAlgorithmSummary,
  execution: { iterations: number; evaluations: number; maxIterations: number },
) {
  const { iterations, evaluations, maxIterations } = execution
  const counts = algorithmBudget(summary, maxIterations)
  return (
    counts.iterations === iterations &&
    iterations <= maxIterations &&
    summary.projectionEvaluations <= counts.projections &&
    evaluations === 2 + counts.densitySolves + summary.projectionEvaluations
  )
}

function algorithmBudget(summary: StructuralAlgorithmSummary, maxIterations: number) {
  switch (summary.kind) {
    case "beso":
      return {
        iterations: summary.evolutionIterations,
        projections: 12 * summary.evolutionIterations,
        densitySolves: 0,
      }
    case "simp":
      return {
        iterations: summary.densityIterations,
        projections: maxIterations === 0 ? 0 : maxIterations + 1,
        densitySolves: summary.densityIterations,
      }
    case "adaptive-lattice":
      return {
        iterations: summary.thresholdPasses,
        projections: summary.thresholdPasses,
        densitySolves: 0,
      }
  }
}

/** Associate already validated numerical evidence with the exact request and solid. */
export function structuralAlgorithmSummaryMatches(
  summary: StructuralAlgorithmSummary | undefined,
  settings: StructuralAlgorithmSettings | undefined,
  cellSizeMm: number,
  initialCellCount: number,
  finalCellCount: number,
  execution: { iterations: number; evaluations: number; maxIterations: number },
): boolean {
  if (execution.maxIterations === 0 && finalCellCount !== initialCellCount) return false
  if (!settings) return summary === undefined
  if (
    !summary ||
    summary.kind !== settings.kind ||
    summary.settings.kind !== settings.kind ||
    !Number.isFinite(cellSizeMm) ||
    cellSizeMm < 0.01 ||
    initialCellCount < finalCellCount ||
    !algorithmExecutionMatches(summary, execution)
  )
    return false
  if (
    Object.keys(settings).some(
      (key) => Reflect.get(settings, key) !== Reflect.get(summary.settings, key),
    )
  )
    return false
  if (summary.kind !== "adaptive-lattice" && settings.kind !== "adaptive-lattice")
    return topologyEvidenceMatches(summary, settings, cellSizeMm, initialCellCount, finalCellCount)
  if (summary.kind === "adaptive-lattice" && settings.kind === "adaptive-lattice")
    return latticeEvidenceMatches(summary, settings, cellSizeMm)
  return false
}

export const structuralOptimizationSummarySchema = z
  .object({
    schemaVersion: z.literal(1),
    status: z.enum(["improved", "no-improvement"]),
    fdm: structuralFdmSummarySchema.optional(),
    algorithm: structuralAlgorithmSummarySchema.optional(),
    relativePerformance: structuralRelativePerformanceSchema.optional(),
    baseline: metrics,
    optimized: metrics,
    sourceVolumeMm3: positive,
    sourceVolumeLossFraction: z.number().finite().min(0).max(1),
    cellSizeMm: positive,
    initialCellCount: z.number().int().min(1),
    finalCellCount: z.number().int().min(1),
    iterations: z.number().int().min(0),
    evaluations: z.number().int().min(2),
    objective: z
      .discriminatedUnion("kind", [
        minimumMassObjectiveSchema,
        stiffnessObjectiveSchema.extend({
          targetMassKg: positive,
          targetCellCount: z.number().int().min(1),
          achievedRetainedMassFraction: z.number().finite().min(0.1).max(1),
          targetStatus: z.enum(["reached", "not-reached"]),
        }),
      ])
      .optional(),
    termination: z.enum([
      "iteration-limit",
      "constraints-or-topology",
      "no-removable-cells",
      "target-mass-reached",
    ]),
    warnings: z.array(z.string().max(1_024)).max(16),
  })
  .strict()
export type StructuralOptimizationSettings = z.infer<typeof structuralOptimizationSettingsSchema>
export type StructuralOptimizationSummary = z.infer<typeof structuralOptimizationSummarySchema>

export function structuralRelativePerformanceMatches(
  result: StructuralOptimizationSummary,
  input: StructuralOptimizationSettings,
) {
  const requested = input.relativePerformance
  const reported = result.relativePerformance
  if (!requested) return reported === undefined
  if (
    reported?.minStiffnessFraction !== requested.minStiffnessFraction ||
    reported.minStrengthFraction !== requested.minStrengthFraction
  )
    return false
  return result.optimized.cases.every((candidate, index) => {
    const baseline = result.baseline.cases[index]
    if (!baseline || baseline.name !== candidate.name) return false
    // A loaded case keeps its relative budget even when its response is tiny.
    return (
      baseline.complianceNmm > 0 &&
      baseline.maxVonMisesMpa > 0 &&
      candidate.complianceNmm > 0 &&
      candidate.maxVonMisesMpa > 0 &&
      candidate.complianceNmm <= baseline.complianceNmm / requested.minStiffnessFraction &&
      candidate.maxVonMisesMpa <= baseline.maxVonMisesMpa / requested.minStrengthFraction
    )
  })
}
