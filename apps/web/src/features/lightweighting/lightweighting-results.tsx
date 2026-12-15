import type { StructuralOptimizationSummary } from "@vibeshape/domain/lightweighting"
import { useTranslations } from "@vibeshape/i18n"
import type { StructuralOptimizationResult } from "@vibeshape/structural-optimization/contract"
import { FdmSupportDemand } from "./fdm-analysis-details"
import { LightweightingAlgorithmDetails } from "./lightweighting-algorithm-details"

type AnalysisResult = StructuralOptimizationSummary & Pick<StructuralOptimizationResult, "rounding">

export function MassTargetStatus({
  result,
  onlyMisses = false,
}: {
  result: AnalysisResult
  onlyMisses?: boolean
}) {
  const t = useTranslations("app.lightweighting")
  if (result.objective?.kind !== "maximize-stiffness") return null
  const reached = result.objective.targetStatus === "reached"
  if (onlyMisses && reached) return null
  if (result.rounding?.status === "applied")
    return <p>{t(reached ? "gridTargetReached" : "gridTargetNotReached")}</p>
  return <p>{t(reached ? "targetMassReached" : "targetMassNotReached")}</p>
}

export function LightweightingResults({ result }: { result: AnalysisResult }) {
  const t = useTranslations("app.lightweighting")
  const rows = [
    [t("volume"), result.baseline.volumeMm3, result.optimized.volumeMm3],
    [t("mass"), result.baseline.massKg, result.optimized.massKg],
    [t("worstStress"), result.baseline.maxVonMisesMpa, result.optimized.maxVonMisesMpa],
    [t("worstDisplacement"), result.baseline.maxDisplacementMm, result.optimized.maxDisplacementMm],
    [t("achievedSafetyFactor"), result.baseline.safetyFactor, result.optimized.safetyFactor],
  ] as const
  const rounded = (value: number) => Number(value.toPrecision(6))
  return (
    <section className="grid gap-3" aria-label={t("results")}>
      <p role="status" className="font-medium">
        {t(result.status === "improved" ? "improved" : "noImprovement")}
      </p>
      <p className="text-sm text-muted-foreground">
        {t("sourceVolumeLoss", {
          source: rounded(result.sourceVolumeMm3),
          loss: rounded(result.sourceVolumeLossFraction * 100),
        })}
      </p>
      <div className="overflow-x-auto">
        <table className="w-full text-left text-sm">
          <caption className="sr-only">{t("comparison")}</caption>
          <thead>
            <tr>
              <th className="p-2" scope="col">
                {t("metric")}
              </th>
              <th className="p-2" scope="col">
                {t("baseline")}
              </th>
              <th className="p-2" scope="col">
                {t("optimized")}
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map(([label, baseline, optimized]) => (
              <tr key={label} className="border-t">
                <th className="p-2 font-normal" scope="row">
                  {label}
                </th>
                <td className="p-2">{t("number", { value: rounded(baseline) })}</td>
                <td className="p-2">{t("number", { value: rounded(optimized) })}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="text-sm">
        {t("materialSaved", {
          percent: rounded((1 - result.optimized.volumeMm3 / result.baseline.volumeMm3) * 100),
        })}
      </p>
      {result.objective?.kind === "maximize-stiffness" && (
        <div className="grid gap-1 text-sm">
          <p>{t("targetMass", { value: rounded(result.objective.targetMassKg) })}</p>
          <p>
            {t("retainedMassAchieved", {
              value: rounded(result.objective.achievedRetainedMassFraction * 100),
            })}
          </p>
          <MassTargetStatus result={result} />
        </div>
      )}
      <p className="text-xs text-muted-foreground">
        {t("termination", {
          reason: t(
            result.termination === "target-mass-reached"
              ? "targetMassReachedTermination"
              : result.termination === "iteration-limit"
                ? "iterationLimit"
                : result.termination === "no-removable-cells"
                  ? "noRemovableCells"
                  : "constraintsOrTopology",
          ),
          iterations: result.iterations,
          evaluations: result.evaluations,
          initial: result.initialCellCount,
          final: result.finalCellCount,
        })}
      </p>
      {result.optimized.cases.map((item) => (
        <p key={item.name} className="text-xs">
          {t("caseResult", {
            name: item.name,
            stress: rounded(item.maxVonMisesMpa),
            displacement: rounded(item.maxDisplacementMm),
            safety: rounded(item.safetyFactor),
          })}
        </p>
      ))}
      {result.rounding?.status === "applied" && (
        <p role="status">
          {t("roundingApplied", { bound: rounded(result.rounding.minFeatureSizeBoundMm) })}
        </p>
      )}
      {result.rounding?.status === "skipped" && (
        <p role="status">{t("roundingSkipped", { reason: result.rounding.reason })}</p>
      )}
      <LightweightingAlgorithmDetails result={result} />
      {result.fdm && <FdmSupportDemand summary={result.fdm} />}
      {result.warnings.map((warning, index) => (
        <p key={`${index}-${warning}`} role="status" className="text-sm">
          {t("warning", { message: warning })}
        </p>
      ))}
      <p className="text-xs text-muted-foreground">{t("resultLimitations")}</p>
      <RelativePerformanceResults
        baseline={result.baseline}
        optimized={result.optimized}
        settings={result.relativePerformance}
      />
    </section>
  )
}

export function RelativePerformanceResults({
  baseline,
  optimized,
  settings,
}: {
  baseline: StructuralOptimizationSummary["baseline"]
  optimized: StructuralOptimizationSummary["optimized"]
  settings: StructuralOptimizationSummary["relativePerformance"]
}) {
  const t = useTranslations("app.lightweighting")
  if (!settings) return null
  return (
    <div className="grid gap-1 text-xs">
      <p>
        {t("relativePerformanceTarget", {
          stiffness: settings.minStiffnessFraction * 100,
          strength: settings.minStrengthFraction * 100,
        })}
      </p>
      {optimized.cases.map((candidate, index) => {
        const original = baseline.cases[index]
        if (!original || candidate.complianceNmm <= 0 || candidate.maxVonMisesMpa <= 0) return null
        return (
          <p key={candidate.name}>
            {t("relativePerformanceCase", {
              name: candidate.name,
              stiffness: (100 * original.complianceNmm) / candidate.complianceNmm,
              strength: (100 * original.maxVonMisesMpa) / candidate.maxVonMisesMpa,
            })}
          </p>
        )
      })}
    </div>
  )
}
