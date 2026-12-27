import type { OrientationRotation } from "@vibeshape/print-analysis/orientation"
import type { PrintPreparationMesh } from "@vibeshape/protocol"
import type { DirectionalStressSample } from "@vibeshape/structural-optimization/directional-stress"
import { useCallback, useEffect, useRef, useState } from "react"
import { runOrientationStudy } from "./client"
import type { OrientationResult } from "./contract"
import { sameRotation } from "./model"

type Ready = Extract<OrientationResult, { type: "ready" }>
type Estimate = Ready["estimate"]
type Preset = "strongest" | "balanced" | "fewestSupports" | "manual"

export function useOrientations(
  meshes: PrintPreparationMesh[],
  initial: OrientationRotation,
  samples: DirectionalStressSample[],
) {
  const [mode, setMode] = useState<Preset>("manual")
  const [manual, setManual] = useState(initial)
  const [data, setData] = useState<{
    samples: DirectionalStressSample[]
    search: Ready["search"]
    estimate: Estimate
  } | null>(null)
  const [failure, setFailure] = useState<"limit" | "failed" | null>(null)
  const client = useRef<ReturnType<typeof runOrientationStudy> | null>(null)
  const last = useRef(initial)
  useEffect(() => {
    setFailure(null)
    setMode("manual")
    setData(null)
    try {
      client.current = runOrientationStudy(
        { version: 1, type: "start", meshes, samples, rotation: last.current },
        (result) => {
          if (result.type === "failure") setFailure(result.limit ? "limit" : "failed")
          else if (result.type === "ready")
            setData({ samples, search: result.search, estimate: result.estimate })
          else setData((previous) => previous && { ...previous, estimate: result.estimate })
        },
      )
    } catch {
      setFailure("failed")
    }
    return () => {
      client.current?.stop()
      client.current = null
    }
  }, [meshes, samples])
  const ready = data?.samples === samples ? data : null
  const search = ready?.search
  const estimate = ready && sameRotation(ready.estimate.rotation, manual) ? ready.estimate : null
  const active = mode === "manual" ? estimate : search?.[mode]
  function choose(preset: Preset) {
    setMode(preset)
  }
  const rotate = useCallback((rotation: OrientationRotation) => {
    last.current = rotation
    setManual(rotation)
    setMode("manual")
    client.current?.evaluate(rotation)
  }, [])
  return { mode, choose, manual, rotate, estimate, active, search, failure, ready: !!ready }
}
