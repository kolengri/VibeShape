import type { ResolvedAuthoredPart } from "@vibeshape/application/authored-parts"
import { structuralMeshSchema } from "@vibeshape/structural-optimization/contract"
import { compactStructuralSourceMesh } from "@vibeshape/structural-optimization/mesh"
import type { ViewerAnalysisOverlay, ViewerSelection } from "@vibeshape/viewer/three-viewport"
import { useLayoutEffect, useMemo, useState } from "react"
import type { DocumentControllerState } from "../../document/document-controller"
import type { GenerativeBodyMesh, GenerativeBodyRole } from "./generative-design-model"
import {
  availableLightweightingParts,
  type LightweightingSource,
  sameLightweightingSource,
  selectedLightweightingPart,
} from "./lightweighting-model"

type SelectedBody = GenerativeBodyMesh & {
  partId: string
  name: string
  contentHash: string
  overlay: Extract<ViewerAnalysisOverlay, { kind: "body" }>
}

type BodySelection = {
  source: LightweightingSource
  bodies: SelectedBody[]
}

const EMPTY_BODIES: readonly SelectedBody[] = []

function bodyStillMatches(selected: SelectedBody, parts: readonly ResolvedAuthoredPart[]) {
  return parts.some(
    ({ part, body }) =>
      part.id === selected.partId &&
      body?.featureId === selected.overlay.mesh.featureId &&
      (body.outputRole ?? "result") === selected.overlay.mesh.outputRole &&
      body.contentHash === selected.contentHash,
  )
}

function captureBody(target: ResolvedAuthoredPart, role: GenerativeBodyRole): SelectedBody | null {
  const { body, part } = target
  if (!body) return null
  const mesh = compactStructuralSourceMesh({
    vertices: Array.from(body.mesh.precisePositions ?? body.mesh.positions),
    indices: Array.from(body.mesh.indices),
  })
  if (!structuralMeshSchema.safeParse(mesh).success) return null
  return {
    role,
    mesh,
    partId: part.id,
    name: part.name,
    contentHash: body.contentHash,
    overlay: {
      kind: "body",
      mesh: { ...body.mesh, featureId: body.featureId, outputRole: body.outputRole ?? "result" },
      role,
    },
  }
}

export function useGenerativeDesignBodies({
  controller,
  source,
  active,
  editable,
  invalidate,
}: {
  controller: DocumentControllerState
  source: LightweightingSource | null
  active: boolean
  editable: boolean
  invalidate: () => void
}) {
  const [selection, setSelection] = useState<BodySelection | null>(null)
  const [reset, setReset] = useState(false)
  const parts = useMemo(
    () => (active ? availableLightweightingParts(controller) : []),
    [active, controller],
  )
  const stale =
    selection !== null &&
    (!sameLightweightingSource(source, selection.source) ||
      selection.bodies.some((body) => !bodyStillMatches(body, parts)))
  const selected = stale ? EMPTY_BODIES : (selection?.bodies ?? EMPTY_BODIES)
  const available = useMemo(
    () =>
      parts.filter(
        ({ part }) =>
          part.id !== source?.partId && !selected.some((body) => body.partId === part.id),
      ),
    [parts, selected, source?.partId],
  )
  const overlays = useMemo(() => selected.map(({ overlay }) => overlay), [selected])
  useLayoutEffect(() => {
    if (!stale) return
    setSelection(null)
    setReset(true)
    invalidate()
  }, [stale, invalidate])

  const choose = (role: GenerativeBodyRole, target: ResolvedAuthoredPart | undefined) => {
    if (!editable || !source || !target) return false
    const body = captureBody(target, role)
    if (!body) return false
    invalidate()
    setReset(false)
    setSelection({ source, bodies: [...selected, body] })
    return true
  }
  return {
    selected,
    available,
    overlays,
    stale,
    reset,
    choosePart: (role: GenerativeBodyRole, id: string) =>
      choose(
        role,
        available.find(({ part }) => part.id === id),
      ),
    pickPart: (role: GenerativeBodyRole, hit: ViewerSelection | null) => {
      // Resolve ambiguity before applying role and source exclusions.
      const target = selectedLightweightingPart(parts, null, hit)
      return choose(role, target && available.includes(target) ? target : undefined)
    },
    removePart: (id: string) => {
      if (!editable || !source) return
      const remaining = selected.filter((body) => body.partId !== id)
      invalidate()
      setSelection(remaining.length ? { source, bodies: remaining } : null)
    },
  }
}
