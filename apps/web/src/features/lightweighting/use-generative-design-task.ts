import { structuralMaterialCatalog } from "@vibeshape/domain/lightweighting-materials"
import {
  type GenerativeDesignProgress,
  type GenerativeDesignResult,
  generateStructuralDesigns,
} from "@vibeshape/structural-optimization/generative-design"
import { useCallback, useEffect, useState } from "react"
import { type GenerativeDesignFields, generativeDesignInput } from "./generative-design-model"
import {
  type LightweightingSource,
  lightweightingInput,
  sameLightweightingSource,
} from "./lightweighting-model"
import { useGenerativeDesignBodies } from "./use-generative-design-bodies"
import { type LightweightingAnalysisRunner, useLightweightingTask } from "./use-lightweighting-task"

function preferredCandidate(result: GenerativeDesignResult) {
  return (
    result.candidates.find((item) => item.pareto && item.result.status === "improved") ??
    result.candidates.find((item) => item.result.status === "improved") ??
    result.candidates[0]
  )
}

function availableStudyInput(
  task: Pick<ReturnType<typeof useLightweightingTask>, "source" | "fields">,
  fields: GenerativeDesignFields,
  materialName: string,
) {
  if (!task.source) return null
  return generativeDesignInput(lightweightingInput(task.source, task.fields), fields, materialName)
}

type CompletedStudy = { source: LightweightingSource; result: GenerativeDesignResult }

function studyForSource(study: CompletedStudy | null, source: LightweightingSource | null) {
  return study && sameLightweightingSource(source, study.source) ? study.result : null
}

function studyTaskAvailability(task: ReturnType<typeof useLightweightingTask>, stale: boolean) {
  if (stale) return { ready: null, canAnalyze: false, canApply: false, apply: async () => false }
  const { ready, canAnalyze, canApply, apply } = task
  return { ready, canAnalyze, canApply, apply }
}

function solveStudy(
  input: ReturnType<typeof generativeDesignInput>,
  context: Parameters<LightweightingAnalysisRunner>[1],
  report: (progress: GenerativeDesignProgress) => void,
) {
  if (!input) throw new Error("Generative design settings are invalid.")
  return generateStructuralDesigns(input, {
    signal: context.signal,
    runtimeBaseUrl: new URL(`${import.meta.env.BASE_URL}structural-runtime/`, window.location.href)
      .href,
    onProgress: (next) => {
      if (!context.current()) return
      report(next)
      if (next.stage !== "complete") context.onProgress(next.stage)
    },
  })
}

export function useGenerativeDesignTask(
  options: Parameters<typeof useLightweightingTask>[0],
  enabled: boolean,
  currentMaterialName: string,
) {
  const [fields, setFields] = useState<GenerativeDesignFields>({
    retainedMassPercents: "70",
    additionalMaterialIds: [],
    obstacles: [],
    roundEdges: false,
    fdm: {
      buildDirection: "+z",
      supportMode: "allowed",
      minFeatureSizeMm: "1.2",
      layerHeightMm: "0.2",
      maxOverhangAngleDeg: "45",
    },
  })
  const [study, setStudy] = useState<CompletedStudy | null>(null)
  const [progress, setProgress] = useState<{
    completed: number
    total: number
    materialName: string
  } | null>(null)
  const run: LightweightingAnalysisRunner = async (analysis, context) => {
    const input = generativeDesignInput(analysis, fields, currentMaterialName, bodies.selected)
    const captured = task.source
    if (!captured) throw new Error("Generative design source is unavailable.")
    const result = await solveStudy(input, context, setProgress)
    if (!context.current()) throw new DOMException("Study canceled.", "AbortError")
    setStudy({ source: captured, result })
    const candidate = preferredCandidate(result)
    if (!candidate) throw new Error("No feasible design candidates were found.")
    return { input: candidate.input, result: candidate.result }
  }
  const task = useLightweightingTask({
    ...options,
    study: enabled,
    ...(enabled ? { analysisRunner: run } : {}),
  })
  const identity = task.source
    ? `${task.source.context.documentId}:${task.source.context.revision}:${task.source.contentHash}:${task.source.partId}`
    : null
  const clear = useCallback(() => {
    setStudy(null)
    setProgress(null)
  }, [])
  useEffect(clear, [identity, clear])
  const cancel = useCallback(() => {
    task.cancel()
    clear()
  }, [task.cancel, clear])
  const bodies = useGenerativeDesignBodies({
    controller: options.controller,
    source: task.source,
    active: enabled,
    editable: !options.disabled && task.activity === "idle",
    invalidate: cancel,
  })
  const changeStudyFields = (next: GenerativeDesignFields) => {
    if (task.activity === "applying") return
    cancel()
    setFields(next)
  }
  const input = availableStudyInput(task, fields, currentMaterialName)
  const currentStudy = bodies.stale ? null : studyForSource(study, task.source)
  const availability = studyTaskAvailability(task, bodies.stale)
  const canAnalyze = availability.canAnalyze && (!enabled || input !== null)
  return {
    ...task,
    ...availability,
    canAnalyze,
    changeFields: (next: typeof task.fields) => {
      clear()
      task.changeFields(next)
    },
    choosePart: (id: string) => {
      clear()
      task.choosePart(id)
    },
    cancel,
    analyze: async () => {
      if (!canAnalyze) return
      clear()
      return task.analyze()
    },
    study: currentStudy,
    bodies,
    studyFields: fields,
    changeStudyFields,
    progress,
    scenarioCount: input ? input.materials.length * input.retainedMassFractions.length : 0,
    selectCandidate: (id: string) => {
      const candidate = currentStudy?.candidates.find((item) => item.id === id)
      if (candidate) return task.previewResult(candidate.input, candidate.result)
    },
    materialOptions: structuralMaterialCatalog.presets,
  }
}
