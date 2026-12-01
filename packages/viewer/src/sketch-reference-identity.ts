export type ViewerSketchReferenceIdentity =
  | Readonly<{ kind?: "point"; sourcePointId: string; sourceSketchId: string }>
  | Readonly<{ kind: "line"; sourceLineId: string; sourceSketchId: string }>
  | Readonly<{ kind: "curve"; sourceEntityId: string; sourceSketchId: string }>
  | Readonly<{
      kind: "model-point" | "model-line" | "model-curve" | "model-spline"
      candidateId: string
      featureId: string
    }>

export function viewerSketchReferenceCandidateKey(candidate: ViewerSketchReferenceIdentity): string
export function viewerSketchReferenceCandidateKey(candidate: null): null
export function viewerSketchReferenceCandidateKey(
  candidate: ViewerSketchReferenceIdentity | null,
): string | null
export function viewerSketchReferenceCandidateKey(
  candidate: ViewerSketchReferenceIdentity | null,
): string | null {
  if (!candidate) return null
  if ("featureId" in candidate) {
    return `${candidate.kind}:${candidate.featureId}:${candidate.candidateId}`
  }
  const entityId =
    candidate.kind === "line"
      ? candidate.sourceLineId
      : candidate.kind === "curve"
        ? candidate.sourceEntityId
        : candidate.sourcePointId
  return `${candidate.sourceSketchId}:${entityId}`
}

/** Durable profile identity; boundary entity ordering is part of the selector contract. */
export type ViewerSketchProfileSelector = Readonly<{
  schemaVersion: 0
  sketchId: string
  outerBoundaryEntityIds: readonly string[]
  holeBoundaryEntityIds: readonly (readonly string[])[]
}>

export function viewerSketchProfileKey(selector: ViewerSketchProfileSelector) {
  return `${selector.schemaVersion}:${selector.sketchId}:${selector.outerBoundaryEntityIds.join(",")}|${selector.holeBoundaryEntityIds.map((hole) => hole.join(",")).join("|")}`
}
