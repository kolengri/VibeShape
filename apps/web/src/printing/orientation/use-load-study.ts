import type { PrintPreparationMesh } from "@vibeshape/protocol"
import {
  analyzeDirectionalStress,
  type DirectionalStressSample,
} from "@vibeshape/structural-optimization/directional-stress"
import { useEffect, useRef, useState } from "react"

type LoadValues = { fixed: string; loaded: string; x: string; y: string; z: string }
const empty: LoadValues = { fixed: "", loaded: "", x: "0", y: "0", z: "-20" }

function facetIndex(value: string, body?: PrintPreparationMesh) {
  const index = Number(value) - 1
  return body && Number.isInteger(index) && index >= 0 && index < body.triangles.length / 3
    ? index
    : null
}

export function useLoadStudy(meshes: PrintPreparationMesh[]) {
  const body = meshes.length === 1 ? meshes[0] : undefined
  const [values, setValues] = useState(empty)
  const [samples, setSamples] = useState<DirectionalStressSample[]>([])
  const [failure, setFailure] = useState<string | null>(null)
  const [pending, setPending] = useState<"loading" | "solving" | null>(null)
  const attempt = useRef<AbortController | null>(null)
  useEffect(
    () => () => {
      attempt.current?.abort()
    },
    [],
  )
  const fixed = facetIndex(values.fixed, body)
  const loaded = facetIndex(values.loaded, body)
  const forceN: [number, number, number] = [Number(values.x), Number(values.y), Number(values.z)]
  const valid =
    fixed !== null &&
    loaded !== null &&
    fixed !== loaded &&
    [values.x, values.y, values.z].every((s) => s.trim() && Number.isFinite(Number(s))) &&
    Math.hypot(...forceN) > 0
  function cancel() {
    attempt.current?.abort()
    attempt.current = null
    setPending(null)
  }
  function change(next: LoadValues) {
    cancel()
    setFailure(null)
    if (samples.length) setSamples([])
    setValues(next)
  }
  async function solve() {
    if (!valid || !body || attempt.current) return
    const controller = new AbortController()
    attempt.current = controller
    setFailure(null)
    setPending("loading")
    try {
      const data = await analyzeDirectionalStress(
        {
          mesh: { vertices: body.vertices, indices: body.triangles },
          fixedFacets: [fixed],
          loadedFacets: [loaded],
          forceN,
        },
        {
          signal: controller.signal,
          runtimeBaseUrl: new URL(
            `${import.meta.env.BASE_URL}structural-runtime/`,
            window.location.href,
          ).href,
          onProgress: (stage) => {
            if (!controller.signal.aborted) setPending(stage)
          },
        },
      )
      if (!controller.signal.aborted) setSamples(data)
    } catch (error) {
      if (!controller.signal.aborted) setFailure(error instanceof Error ? error.message : "")
    } finally {
      if (attempt.current === controller) {
        attempt.current = null
        setPending(null)
      }
    }
  }
  return { body, values, change, samples, failure, pending, solve, cancel, valid, fixed, loaded }
}
