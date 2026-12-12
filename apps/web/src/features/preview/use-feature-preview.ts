import { createModelDiagnosticsEvidence } from "@vibeshape/application/model-diagnostics"
import { createDocumentWorkerSession } from "@vibeshape/document-worker/session"
import {
  canonicalJson,
  type DocumentSnapshot,
  documentSnapshotSchema,
  type FeatureRecord,
  isReferenceGeometryFeature,
  readDatumPlaneFeatureParameters,
  readDatumPointFeatureParameters,
  readHoleFeatureParameters,
  readRevolveFeatureParameters,
} from "@vibeshape/domain"
import type { ModelDiagnosticsEvidence } from "@vibeshape/domain/model-diagnostics"
import { type DocumentWorkerResponse, featureForwardsDiagnosticMessage } from "@vibeshape/protocol"
import type { ViewerMesh } from "@vibeshape/viewer/three-viewport"
import { useLayoutEffect, useMemo, useRef, useState } from "react"
import {
  createBrowserDocumentId,
  materializeActiveDocumentSourceAssets,
} from "../../document/document-controller"
import { PRODUCT_MESH_POLICY } from "../../document/document-worker-settings"
import { type ModelBodyGeometry, terminalModelBodies } from "../part-design/model-bodies"
import {
  isBodyTransformFeature,
  isBooleanFeature,
  isBoxFeature,
  isChamferFeature,
  isConeFeature,
  isCylinderFeature,
  isFilletFeature,
  isPyramidFeature,
  isShellFeature,
  isSphereFeature,
  isTorusFeature,
} from "../part-design/part-design-tool"
import {
  completeFeaturePreviewResponse,
  scopeFeaturePreviewDocument,
} from "./feature-preview-scope"
import { transformPreview } from "./transform-preview"

type PreviewSession = Pick<ReturnType<typeof createDocumentWorkerSession>, "rebuild" | "terminate">

type PreviewQueue = { running: boolean; pending: (() => Promise<void>) | null }
type PreviewWorkerSession = {
  worker: PreviewSession
  queue: PreviewQueue
  featureId: FeatureRecord["id"]
}

function enqueuePreview(queue: PreviewQueue, task: () => Promise<void>) {
  queue.pending = task
  if (queue.running) return
  queue.running = true
  void (async () => {
    try {
      while (queue.pending) {
        const next = queue.pending
        queue.pending = null
        await next()
      }
    } finally {
      queue.running = false
    }
  })()
}

function previewDelay(
  session: PreviewWorkerSession,
  pending: FeaturePreviewState,
  isTransform: boolean,
) {
  // Coalesce typing but let small single-body edits reach the exact gate sooner.
  const shortDelay =
    isTransform &&
    !session.queue.running &&
    pending.meshes.length === 1 &&
    pending.candidateMesh &&
    pending.candidateMesh.indices.length <= 64 * 3
  return shortDelay ? 60 : 180
}

function schedulePreview(queue: PreviewQueue, delay: number, task: () => Promise<void>) {
  if (delay) {
    const timer = window.setTimeout(() => enqueuePreview(queue, task), delay)
    return () => window.clearTimeout(timer)
  }
  enqueuePreview(queue, task)
  return undefined
}

type PreviewGeometryIdentity = Readonly<{
  contentHash: string
  featureId: string
  outputRole?: string
}>

export type FeaturePreviewKind =
  | "edge-treatment"
  | "hole"
  | "datum-plane"
  | "datum-point"
  | "extrusion"
  | "primitive"
  | "revolve"
  | "subtract"

function preparePreviewSession(
  previous: PreviewWorkerSession | null,
  previewDocumentId: DocumentSnapshot["id"],
  candidate: FeatureRecord,
  kind: FeaturePreviewKind,
) {
  const isTransform = isBodyTransformFeature(candidate)
  const isTreatment = kind === "edge-treatment" || isShellFeature(candidate)
  // Start the first treatment candidate immediately, while coalescing subsequent edits.
  const debounce = isTransform || (isTreatment && previous?.featureId === candidate.id)
  const session: PreviewWorkerSession = previous ?? {
    worker: createDocumentWorkerSession(previewDocumentId, {
      prewarmKernel: isTransform || isTreatment,
      retryRecoverableFailure: false,
      materializeSourceAssets: materializeActiveDocumentSourceAssets,
    }),
    queue: { running: false, pending: null },
    featureId: candidate.id,
  }
  session.featureId = candidate.id
  return { session, debounce, isTransform }
}

export type FeaturePreviewState = Readonly<{
  assistantDraft?: Readonly<{ documentId: string; draftId: string; baseRevision: number }>
  display?: "result" | "changes"
  candidateMesh?: ViewerMesh
  kind?: FeaturePreviewKind
  meshes: readonly ViewerMesh[]
  status: "idle" | "loading" | "ready" | "error"
  retained?: true
  diagnostic?: string
  diagnostics?: ModelDiagnosticsEvidence["entries"]
}>

type ExactPreview = {
  snapshot: DocumentSnapshot
  featureId: FeatureRecord["id"]
  preview: FeaturePreviewState
}

function committedTransformSource(
  snapshot: DocumentSnapshot | null,
  response: Extract<DocumentWorkerResponse, { type: "documentRebuilt" }> | null,
) {
  if (!snapshot || !response || !matchesCommittedRevision(snapshot, response)) return null
  let meshes: readonly ViewerMesh[] | undefined
  return {
    response,
    meshes: () => (meshes ??= createFeaturePreviewMeshes(snapshot, response, response.geometry)),
  }
}

function pendingPreview(
  previous: ExactPreview | null,
  snapshot: DocumentSnapshot,
  candidate: FeatureRecord,
  kind: FeaturePreviewKind,
  retainPrevious: boolean,
  source: ReturnType<typeof committedTransformSource>,
): FeaturePreviewState {
  if (source) {
    const provisional = transformPreview(snapshot, candidate, source.response, source.meshes)
    if (provisional) return { status: "loading", kind, retained: true, ...provisional }
  }
  if (retainPrevious && previous?.snapshot === snapshot && previous.featureId === candidate.id)
    return { ...previous.preview, status: "loading", kind, retained: true }
  return { status: "loading", meshes: [], kind }
}

function failedPreview(kind: FeaturePreviewKind, error: unknown): FeaturePreviewState {
  return {
    status: "error",
    meshes: [],
    kind,
    ...(error instanceof FeaturePreviewFailure && error.diagnostics.length > 0
      ? { diagnostics: error.diagnostics }
      : {}),
    // Only a kernel message from the worker replaces the localized advice; generic failures do not.
    ...(error instanceof FeaturePreviewFailure && error.workerMessage
      ? { diagnostic: error.workerMessage }
      : {}),
  }
}

function createFeaturePreviewCandidateMesh(
  geometry: readonly (PreviewGeometryIdentity &
    Readonly<{ geometry: { mesh: Omit<ViewerMesh, "featureId"> } }>)[],
  featureId: FeatureRecord["id"],
) {
  const candidate = geometry.find((result) => result.featureId === featureId)
  return candidate
    ? ({
        ...candidate.geometry.mesh,
        appearance: "preview",
        featureId,
        ...(candidate.outputRole === undefined ? {} : { outputRole: candidate.outputRole }),
      } satisfies ViewerMesh)
    : undefined
}

function previewFeatures(snapshot: DocumentSnapshot, candidate: FeatureRecord) {
  const index = snapshot.features.findIndex(({ id }) => id === candidate.id)
  if (index < 0) return [...snapshot.features, candidate]
  return snapshot.features.map((feature) => (feature.id === candidate.id ? candidate : feature))
}

export function createFeaturePreviewDocument(
  snapshot: DocumentSnapshot,
  candidate: FeatureRecord,
  previewDocumentId: DocumentSnapshot["id"],
) {
  return documentSnapshotSchema.parse({
    ...snapshot,
    id: previewDocumentId,
    features: previewFeatures(snapshot, candidate),
  })
}

export function createFeaturePreviewMeshes(
  document: DocumentSnapshot,
  response: Extract<DocumentWorkerResponse, { type: "documentRebuilt" }>,
  committedGeometry: readonly PreviewGeometryIdentity[],
): readonly ViewerMesh[] {
  const datumIds = new Set<string>(
    document.features.filter(isReferenceGeometryFeature).map(({ id }) => id),
  )
  const committedHashes = new Map(
    committedGeometry.map(({ contentHash, featureId }) => [featureId, contentHash]),
  )
  const bodies = terminalModelBodies(document.features, response, [...datumIds])
  if (!bodies) return []
  const modelMeshes = bodies.map(({ geometry: body }: { geometry: ModelBodyGeometry }) => {
    const { contentHash, featureId, outputRole, mesh } = body
    return {
      ...mesh,
      featureId,
      ...(outputRole === undefined ? {} : { outputRole }),
      appearance: committedHashes.get(featureId) === contentHash ? "model" : "preview",
    }
  }) satisfies readonly ViewerMesh[]
  const datumMeshes = response.geometry
    .filter(({ featureId }) => datumIds.has(featureId))
    .map(({ featureId, geometry }) => ({
      ...geometry.mesh,
      featureId,
      appearance: "datum" as const,
    }))
  return [...modelMeshes, ...datumMeshes]
}

class FeaturePreviewFailure extends Error {
  constructor(
    message: string,
    readonly diagnostics: ModelDiagnosticsEvidence["entries"],
    readonly workerMessage?: string,
  ) {
    super(message)
  }
}

function assertCandidatePreviewSucceeded(
  document: DocumentSnapshot,
  candidate: FeatureRecord,
  response: Extract<DocumentWorkerResponse, { type: "documentRebuilt" }>,
) {
  const evaluation = response.evaluation.records.find(({ featureId }) => featureId === candidate.id)
  if (evaluation?.status === "succeeded") return
  const diagnostic =
    evaluation?.status === "failed" && featureForwardsDiagnosticMessage(candidate.type)
      ? evaluation.diagnostics.find(({ values }) => typeof values.message === "string")?.values
          .message
      : null
  const evidence = createModelDiagnosticsEvidence(document, { ok: true, response })
  const diagnostics = evidence.ok
    ? evidence.evidence.entries.filter(
        (entry) => entry.entity.kind === "feature" && entry.entity.id === candidate.id,
      )
    : []
  throw new FeaturePreviewFailure(
    "The feature preview could not be evaluated.",
    diagnostics,
    typeof diagnostic === "string" ? diagnostic : undefined,
  )
}

async function rebuildPreview(
  session: PreviewSession,
  snapshot: DocumentSnapshot,
  candidate: FeatureRecord,
  previewDocumentId: DocumentSnapshot["id"],
  committedGeometry: readonly PreviewGeometryIdentity[],
  committedResponse: Extract<DocumentWorkerResponse, { type: "documentRebuilt" }> | null,
) {
  const document = createFeaturePreviewDocument(snapshot, candidate, previewDocumentId)
  const committed =
    committedResponse && matchesCommittedRevision(snapshot, committedResponse)
      ? committedResponse
      : null
  const scoped = committed ? scopeFeaturePreviewDocument(document, candidate.id) : document
  const response = await session.rebuild({ document: scoped, mesh: PRODUCT_MESH_POLICY })
  assertCandidatePreviewSucceeded(scoped, candidate, response)
  return {
    candidateMesh: createFeaturePreviewCandidateMesh(response.geometry, candidate.id),
    meshes: createFeaturePreviewMeshes(
      document,
      committed ? completeFeaturePreviewResponse(scoped, response, committed) : response,
      committedGeometry,
    ),
  }
}

export function featurePreviewKind(candidate: FeatureRecord): FeaturePreviewKind {
  if (isBooleanFeature(candidate)) return "subtract"
  if (readHoleFeatureParameters(candidate)) return "hole"
  if (readDatumPlaneFeatureParameters(candidate)) return "datum-plane"
  if (readDatumPointFeatureParameters(candidate)) return "datum-point"
  if (readRevolveFeatureParameters(candidate)) return "revolve"
  if (isFilletFeature(candidate) || isChamferFeature(candidate)) return "edge-treatment"
  if (
    [
      isBoxFeature,
      isCylinderFeature,
      isSphereFeature,
      isConeFeature,
      isPyramidFeature,
      isTorusFeature,
    ].some((matches) => matches(candidate))
  ) {
    return "primitive"
  }
  return "extrusion"
}

function currentFeatureGeometry(
  response: Extract<DocumentWorkerResponse, { type: "documentRebuilt" }>,
  featureId: string,
) {
  const evaluation = response.evaluation.records.find((record) => record.featureId === featureId)
  if (evaluation?.status !== "succeeded") return false
  const source = response.geometry.find((record) => record.featureId === featureId)
  return source?.contentHash === evaluation.contentHash
}

function matchesCommittedRevision(
  snapshot: DocumentSnapshot,
  response: Extract<DocumentWorkerResponse, { type: "documentRebuilt" }>,
) {
  return response.documentId === snapshot.id && response.revision === snapshot.revision
}

function committedPreview(
  snapshot: DocumentSnapshot | null,
  candidate: FeatureRecord | null,
  response: Extract<DocumentWorkerResponse, { type: "documentRebuilt" }> | null,
): ExactPreview | null {
  if (!snapshot || !candidate || !response) return null
  if (!matchesCommittedRevision(snapshot, response)) return null
  const saved = snapshot.features.find(({ id }) => id === candidate.id)
  if (!saved || canonicalJson(saved) !== canonicalJson(candidate)) return null
  if (!currentFeatureGeometry(response, candidate.id)) return null
  const candidateMesh = createFeaturePreviewCandidateMesh(response.geometry, candidate.id)
  return {
    snapshot,
    featureId: candidate.id,
    preview: {
      status: "ready",
      kind: featurePreviewKind(candidate),
      ...(candidateMesh ? { candidateMesh } : {}),
      meshes: createFeaturePreviewMeshes(snapshot, response, response.geometry),
    },
  }
}

export function useFeaturePreview(
  snapshot: DocumentSnapshot | null,
  candidate: FeatureRecord | null,
  committedGeometry: readonly PreviewGeometryIdentity[],
  sessionActive = candidate !== null,
  committedResponse: Extract<DocumentWorkerResponse, { type: "documentRebuilt" }> | null = null,
  retainPreviousGeometry = false,
) {
  const [state, setState] = useState<FeaturePreviewState>({ status: "idle", meshes: [] })
  const sequenceRef = useRef(0)
  const lastReadyRef = useRef<ExactPreview | null>(null)
  const sessionRef = useRef<PreviewWorkerSession | null>(null)
  const previewDocumentId = useMemo(
    () => (snapshot ? createBrowserDocumentId() : null),
    [snapshot?.id],
  )
  const transformSource = useMemo(
    () => committedTransformSource(snapshot, committedResponse),
    [snapshot, committedResponse],
  )
  const candidateKey = canonicalJson(candidate)
  const cached = useMemo(
    () => committedPreview(snapshot, candidate, committedResponse),
    [snapshot, candidateKey, committedResponse],
  )
  useLayoutEffect(() => {
    if (!previewDocumentId || !sessionActive) return
    return () => {
      const session = sessionRef.current
      sessionRef.current = null
      if (session) {
        session.queue.pending = null
        session.worker.terminate()
      }
    }
  }, [previewDocumentId, sessionActive])

  useLayoutEffect(() => {
    const sequence = sequenceRef.current + 1
    sequenceRef.current = sequence
    if (sessionRef.current) sessionRef.current.queue.pending = null
    if (cached) {
      lastReadyRef.current = cached
      setState(cached.preview)
      return
    }
    if (!snapshot || !candidate || !previewDocumentId || !sessionActive) {
      lastReadyRef.current = null
      setState({ status: "idle", meshes: [] })
      return
    }
    // An untouched History edit or a debouncing form needs no extra kernel worker.
    const kind = featurePreviewKind(candidate)
    const { session, debounce, isTransform } = preparePreviewSession(
      sessionRef.current,
      previewDocumentId,
      candidate,
      kind,
    )
    sessionRef.current = session
    const pending = pendingPreview(
      lastReadyRef.current,
      snapshot,
      candidate,
      kind,
      retainPreviousGeometry,
      transformSource,
    )
    if (!pending.retained) lastReadyRef.current = null
    setState(pending)
    const delay = debounce ? previewDelay(session, pending, isTransform) : 0
    const cancel = schedulePreview(session.queue, delay, () =>
      rebuildPreview(
        session.worker,
        snapshot,
        candidate,
        previewDocumentId,
        committedGeometry,
        committedResponse,
      ).then(
        ({ candidateMesh, meshes }) => {
          if (sequenceRef.current === sequence) {
            const preview = {
              status: "ready" as const,
              meshes,
              kind,
              ...(candidateMesh ? { candidateMesh } : {}),
            }
            lastReadyRef.current = { snapshot, featureId: candidate.id, preview }
            setState(preview)
          }
        },
        (error: unknown) => {
          if (sequenceRef.current === sequence) {
            lastReadyRef.current = null
            setState(failedPreview(kind, error))
          }
        },
      ),
    )
    return () => {
      cancel?.()
      sequenceRef.current += 1
      session.queue.pending = null
    }
  }, [
    candidateKey,
    cached,
    committedGeometry,
    committedResponse,
    previewDocumentId,
    snapshot,
    sessionActive,
    retainPreviousGeometry,
    transformSource,
  ])

  return state
}
