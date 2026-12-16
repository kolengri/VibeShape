import { isAssemblyLibraryToolName } from "@vibeshape/automation-api/assembly-result-context"
import {
  binaryExportFilename,
  binaryExportMimeType,
  isLocalBinaryExport,
} from "@vibeshape/automation-api/binary-exports"
import {
  automationDraftOperationRequestSchema,
  createAutomationDraftRequestSchema,
} from "@vibeshape/automation-api/drafts"
import { historyOperationSchema } from "@vibeshape/automation-api/history-tools"
import { isLocalImport, type LocalImportOperation } from "@vibeshape/automation-api/imports"
import { lightweightingOperationSchema } from "@vibeshape/automation-api/lightweighting-tools"
import {
  isLocalSketchTextOperation,
  type LocalSketchTextOperation,
} from "@vibeshape/automation-api/local-sketch-text-tools"
import {
  isLocalDraftCommand,
  isLocalDraftInspection,
  isLocalInspection,
  isLocalLifecycleCommand,
  isLocalMetadataRead,
  isLocalPrimitiveCommand,
  isProjectOperation,
  LOCAL_EXPORT_MAX_BYTES,
  type LocalMetadataReadOperation,
  type LocalOperation,
  localFailure,
} from "@vibeshape/automation-api/local-tools"
import { numericalOperationSchema } from "@vibeshape/automation-api/numerical-jobs"
import {
  isLocalPlanarImport,
  type LocalPlanarImportOperation,
} from "@vibeshape/automation-api/planar-imports"
import { printOptimizationOperationSchema } from "@vibeshape/automation-api/print-optimization-tools"
import type {
  CadInspectionDetailQuery,
  CadInspectionListQuery,
  ModelBodyMeasurementQuery,
  ModelBodyTopologyQuery,
  ModelDependenciesQuery,
  ModelEdgeQuery,
  ModelMeasurementQuery,
  ModelVariableUsageQuery,
  QueryResult,
  SketchSolutionQuery,
  VariableListQuery,
} from "@vibeshape/automation-api/queries"
import { serializedQueryBytes } from "@vibeshape/automation-api/query-byte-budget"
import { quickLightweightingOperationSchema } from "@vibeshape/automation-api/quick-lightweighting-tools"
import {
  type RenderPreviewArguments,
  type RenderPreviewResult,
  renderDraftPreviewRequestSchema,
} from "@vibeshape/automation-api/render-preview"
import {
  isLocalSketchCornerOperation,
  type LocalSketchCornerOperation,
} from "@vibeshape/automation-api/sketch-corner-tools"
import { isSurfaceTextureToolName } from "@vibeshape/automation-api/surface-texture-tools"
import type { AutomationHost, AutomationHostResult } from "@vibeshape/automation-host/host"
import type { CommandActor, FeatureRecord } from "@vibeshape/domain"
import { structuralMaterialCatalog } from "@vibeshape/domain/lightweighting-materials"
import { holeFeatureTypeV5 } from "@vibeshape/domain/part-design-hole"
import { booleanFeatureTypeV3 } from "@vibeshape/domain/part-design-subtract"
import type { MeshExportQuality } from "@vibeshape/protocol"
import type { ActiveAutomationInfo } from "../document/document-controller"
import type { createBrowserAssemblyAutomationSession } from "./assembly-automation-session"
import type { createBinaryExportSession } from "./binary-export-session"
import type { DraftRecoveryPort } from "./draft-recovery-owner"
import type { createBrowserHistoryAutomationSession } from "./history-automation-session"
import type { createHistoryMoveAutomationSession } from "./history-move-automation-session"
import type { createImportAutomationSession } from "./import-automation-session"
import type { createBrowserLightweightingAutomationSession } from "./lightweighting-automation-session"
import { createLocalBasicFeatureCommand } from "./local-basic-feature-command"
import { createLocalCadCommand } from "./local-cad-command"
import {
  executeFaceAlignedPlacementCommand,
  type FaceAlignmentPreparationPort,
} from "./local-face-alignment-command"
import { createLocalInspectionQuery } from "./local-inspection-query"
import { createLocalLifecycleCommand } from "./local-lifecycle-command"
import {
  executeModelMeasurementQuery,
  type MeasurementPreparationPort,
} from "./local-measurement-query"
import { anchorSketchModelSplines } from "./local-model-spline-anchors"
import { createLocalPrimitiveCommand } from "./local-primitive-command"
import { executePrintReadinessQuery } from "./local-print-readiness-query"
import { executeSketchCornerCommand } from "./local-sketch-corner-command"
import { executeSketchTextCommand } from "./local-sketch-text-command"
import { createLocalVariableCommand } from "./local-variable-command"
import type { createMetadataAutomationSession } from "./metadata-automation-session"
import { modelExportFailure } from "./model-export-failure"
import type { createMotionClearanceAutomationSession } from "./motion-clearance-automation-session"
import type { createNumericalJobSession } from "./numerical-job-session"
import type { createPlanarImportAutomationSession } from "./planar-import-automation-session"
import type { createBrowserPrintOptimizationAutomationSession } from "./print-optimization-automation-session"
import type { ProjectChatPort } from "./project-chat-port"
import type { ProjectToolPort } from "./project-tool-port"
import type { createBrowserQuickLightweightingAutomationSession } from "./quick-lightweighting-automation-session"
import type { createBrowserSurfaceTextureAutomationSession } from "./surface-texture-automation-session"

type ModelExportFormat = "step" | "stl" | "3mf" | "glb" | "obj"
type LocalExportResult =
  | { ok: true; format: ModelExportFormat; file: Uint8Array; documentName: string }
  | {
      ok: false
      diagnostic: {
        code: string
        message: string
        retryable: boolean
        sourceCode?: string | null | undefined
      }
    }

type LocalSessionPort = Readonly<{
  documentId: string
  revision: number
  host: AutomationHost
  measurements?: MeasurementPreparationPort
  faceAlignment?: FaceAlignmentPreparationPort
  metadata?: ReturnType<typeof createMetadataAutomationSession>
  readSketchSolution?: (query: SketchSolutionQuery) => Promise<QueryResult>
  readRenderPreview?: (
    documentId: import("@vibeshape/domain/identifiers").DocumentId,
    request: RenderPreviewArguments,
    signal?: AbortSignal,
  ) => Promise<AutomationHostResult<Extract<RenderPreviewResult, { source: "model" }>>>
  historyMoves?: ReturnType<typeof createHistoryMoveAutomationSession>
  history?: ReturnType<typeof createBrowserHistoryAutomationSession>
  assembly?: ReturnType<typeof createBrowserAssemblyAutomationSession>
  surfaceTextures?: ReturnType<typeof createBrowserSurfaceTextureAutomationSession>
  lightweighting?: ReturnType<typeof createBrowserLightweightingAutomationSession>
  quickLightweighting?: ReturnType<typeof createBrowserQuickLightweightingAutomationSession>
  printOptimization?: ReturnType<typeof createBrowserPrintOptimizationAutomationSession>
  numericalJobs?: ReturnType<typeof createNumericalJobSession>
  motionClearance?: ReturnType<typeof createMotionClearanceAutomationSession>
  exports?: ReturnType<typeof createBinaryExportSession>
  imports?: ReturnType<typeof createImportAutomationSession>
  planarImports?: ReturnType<typeof createPlanarImportAutomationSession>
  readInfo: () => ActiveAutomationInfo | null
  readCad: (
    query:
      | CadInspectionListQuery
      | CadInspectionDetailQuery
      | VariableListQuery
      | ModelEdgeQuery
      | ModelMeasurementQuery
      | ModelBodyMeasurementQuery
      | ModelBodyTopologyQuery
      | ModelDependenciesQuery
      | ModelVariableUsageQuery,
  ) => QueryResult
  exportRevisionBound: (
    format: ModelExportFormat,
    revision: number,
    meshQuality?: MeshExportQuality,
    partId?: string,
  ) => Promise<LocalExportResult>
}>

export type LocalToolExecutor = Readonly<{
  execute: (operation: LocalOperation, signal?: AbortSignal) => Promise<unknown>
}>

function diagnostic(result: Extract<AutomationHostResult<unknown>, { ok: false }>) {
  return localFailure(
    result.diagnostic.code,
    result.diagnostic.message,
    result.diagnostic.retryable,
  )
}

function operationRequest(operation: LocalOperation, documentId: string) {
  if (operation.tool === "create_draft")
    return createAutomationDraftRequestSchema.parse({
      schemaVersion: 1,
      documentId,
      baseRevision: operation.arguments.baseRevision,
    })
  const draftId = "draftId" in operation.arguments ? operation.arguments.draftId : undefined
  return automationDraftOperationRequestSchema.parse({ schemaVersion: 1, draftId })
}

function encodeExport(
  session: LocalSessionPort,
  operation: Extract<LocalOperation, { tool: "export_model" }>,
) {
  const { format, revision, meshQuality, partId } = operation.arguments
  const result = session.exportRevisionBound(format, revision, meshQuality, partId)
  return result.then((exported) => {
    if (!exported.ok) {
      const failure = modelExportFailure(exported.diagnostic)
      return localFailure(failure.code, failure.message, failure.retryable)
    }
    if (exported.file.byteLength > LOCAL_EXPORT_MAX_BYTES)
      return localFailure("export-too-large", "The exported model exceeds the size limit.")
    let binary = ""
    for (let index = 0; index < exported.file.length; index += 0x8000)
      binary += String.fromCharCode(...exported.file.subarray(index, index + 0x8000))
    return {
      ok: true as const,
      value: {
        documentId: session.documentId,
        revision: operation.arguments.revision,
        format: exported.format,
        filename: binaryExportFilename(exported.format),
        mimeType: binaryExportMimeType(exported.format),
        base64: btoa(binary),
      },
    }
  })
}

async function dispatchDraftLifecycle(
  session: LocalSessionPort,
  actor: CommandActor,
  operation: Extract<
    LocalOperation,
    { tool: "create_draft" | "preview_draft" | "commit_draft" | "discard_draft" }
  >,
) {
  const request = operationRequest(operation, session.documentId)
  switch (operation.tool) {
    case "create_draft":
      return session.host.createDraft(actor, request)
    case "preview_draft":
      return session.host.previewDraft(actor, request)
    case "commit_draft":
      return session.host.commitDraft(actor, request)
    case "discard_draft":
      return session.host.discardDraft(actor, request)
  }
}

function readModelInfo(session: LocalSessionPort) {
  const info = session.readInfo()
  if (info && serializedQueryBytes(info) > 128 * 1024)
    return localFailure(
      "query-result-too-large",
      "Complete model diagnostics and measurements exceed the 128 KiB response budget.",
    )
  return info
    ? { ok: true as const, value: info }
    : localFailure("stale-revision", "The active document changed.", true)
}

function isVariableCommand(operation: LocalOperation): operation is Extract<
  LocalOperation,
  {
    tool:
      | "create_variable"
      | "set_variable_expression"
      | "rename_variable"
      | "remove_variable"
      | "replace_variable_table"
  }
> {
  return (
    operation.tool === "create_variable" ||
    operation.tool === "set_variable_expression" ||
    operation.tool === "rename_variable" ||
    operation.tool === "remove_variable" ||
    operation.tool === "replace_variable_table"
  )
}

type EditorUpdateProtection = Readonly<{
  type: FeatureRecord["type"]
  missing: readonly [code: string, message: string]
  blocked: readonly [code: string, message: string]
}>

const protectedClearanceUpdate: EditorUpdateProtection = {
  type: booleanFeatureTypeV3.type,
  missing: ["subtract-update-inspection-unavailable", "Inspect the saved cut before updating it."],
  blocked: [
    "subtract-clearance-editor-only",
    "Edit this cut with fit clearance in the VibeShape editor.",
  ],
}
const savedTypeUpdates: Partial<Record<LocalOperation["tool"], EditorUpdateProtection | null>> = {
  update_cone: null,
  update_press_pull: null,
  update_hole: {
    type: holeFeatureTypeV5.type,
    missing: ["hole-update-inspection-unavailable", "Inspect the saved hole before updating it."],
    blocked: ["hole-pattern-editor-only", "Edit this hole pattern in the VibeShape editor."],
  },
  update_boolean: protectedClearanceUpdate,
  update_body_subtract: protectedClearanceUpdate,
}

function editorUpdateRejection(
  protection: EditorUpdateProtection,
  type: FeatureRecord["type"] | null,
  inspected: AutomationHostResult<unknown> | undefined,
) {
  if (!type)
    return inspected?.ok === false ? diagnostic(inspected) : localFailure(...protection.missing)
  if (
    type.typeId === protection.type.typeId &&
    type.schemaVersion === protection.type.schemaVersion
  )
    return localFailure(...protection.blocked)
  return null
}

function inspectedFeatureType(
  result: Awaited<ReturnType<AutomationHost["inspectDraft"]>> | undefined,
) {
  if (!result?.ok) return null
  const { view } = result.value
  return view.kind === "org.vibeshape.cad.inspection.detail" && view.data.entityKind === "feature"
    ? view.data.record.type
    : null
}

/** Reads the saved type for versioned updates and protects newer editor-owned features. */
async function savedFeatureType(
  session: LocalSessionPort,
  actor: CommandActor,
  operation: Extract<LocalOperation, { arguments: { commandId: string; draftId: string } }>,
) {
  const protection = savedTypeUpdates[operation.tool]
  const input = operation.arguments
  if (protection === undefined || !("featureId" in input)) return { ok: true as const, type: null }
  const result = await session.host.inspectDraft(actor, {
    schemaVersion: 1,
    draftId: input.draftId,
    query: {
      kind: "org.vibeshape.cad.inspection.detail",
      schemaVersion: 1,
      documentId: session.documentId,
      revision: input.baseRevision,
      entity: { kind: "feature", id: input.featureId },
    },
  })
  const type = inspectedFeatureType(result)
  const rejected = protection && editorUpdateRejection(protection, type, result)
  return rejected ?? { ok: true as const, type }
}

function draftCommandRequest(
  operation: Exclude<
    Extract<LocalOperation, { arguments: { commandId: string; draftId: string } }>,
    | LocalSketchTextOperation
    | LocalSketchCornerOperation
    | Extract<LocalOperation, { tool: "create_face_aligned_placement" }>
  >,
  actor: CommandActor,
  documentId: string,
  savedType: FeatureRecord["type"] | null,
) {
  if (isVariableCommand(operation)) return createLocalVariableCommand(operation, actor, documentId)
  if (isLocalPrimitiveCommand(operation))
    return createLocalPrimitiveCommand(operation, actor, documentId, savedType)
  if (isLocalLifecycleCommand(operation))
    return createLocalLifecycleCommand(operation, actor, documentId)
  switch (operation.tool) {
    case "create_box":
    case "create_fillet":
    case "update_fillet":
    case "create_chamfer":
    case "update_chamfer":
      return createLocalBasicFeatureCommand(operation, actor, documentId)
    default:
      return createLocalCadCommand(operation, actor, documentId, savedType)
  }
}

async function withAnchoredModelSplines<
  Operation extends Extract<LocalOperation, { arguments: { commandId: string; draftId: string } }>,
>(session: LocalSessionPort, actor: CommandActor, operation: Operation, signal?: AbortSignal) {
  if (operation.tool !== "create_sketch" && operation.tool !== "update_sketch")
    return { ok: true as const, operation }
  const anchored = await anchorSketchModelSplines(
    actor,
    session.documentId,
    operation.arguments,
    session.faceAlignment,
    signal,
  )
  if (!anchored.ok) return anchored
  return {
    ok: true as const,
    operation: { ...operation, arguments: { ...operation.arguments, sketch: anchored.sketch } },
  }
}

async function dispatchDraftCommand(
  session: LocalSessionPort,
  actor: CommandActor,
  operation: Extract<LocalOperation, { arguments: { commandId: string; draftId: string } }>,
  signal?: AbortSignal,
) {
  if (operation.tool === "create_face_aligned_placement")
    return session.faceAlignment
      ? executeFaceAlignedPlacementCommand(
          session.host,
          actor,
          session.documentId,
          operation,
          session.faceAlignment,
          signal,
        )
      : localFailure(
          "face-alignment-unavailable",
          "The paired session cannot prepare face alignment.",
        )
  if (isLocalSketchCornerOperation(operation))
    return executeSketchCornerCommand(session.host, actor, session.documentId, operation, signal)
  if (isLocalSketchTextOperation(operation))
    return executeSketchTextCommand(session.host, actor, session.documentId, operation, signal)
  const anchored = await withAnchoredModelSplines(session, actor, operation, signal)
  if (!anchored.ok) return anchored
  const savedType = await savedFeatureType(session, actor, anchored.operation)
  if (!savedType.ok) return savedType
  const request = draftCommandRequest(anchored.operation, actor, session.documentId, savedType.type)
  const result = await session.host.applyCommand(actor, request)
  return result.ok ? { ok: true as const, value: result.value } : diagnostic(result)
}

function hostResult(result: AutomationHostResult<unknown>) {
  return result.ok ? { ok: true as const, value: result.value } : diagnostic(result)
}

const metadataKinds = {
  model_parts: "parts",
  model_folders: "folders",
  model_history: "history",
} as const
function readMetadata(session: LocalSessionPort, operation: LocalMetadataReadOperation) {
  return session.metadata
    ? session.metadata.read(metadataKinds[operation.tool], operation.arguments)
    : localFailure("authored-metadata-unavailable", "The paired document has no authored metadata.")
}
function changeMetadata(
  session: LocalSessionPort,
  actor: CommandActor,
  operation: Extract<LocalOperation, { tool: "change_metadata" }>,
  signal?: AbortSignal,
) {
  return session.metadata
    ? session.metadata.change(actor, operation.arguments, signal)
    : localFailure("authored-metadata-unavailable", "The paired document has no authored metadata.")
}

async function dispatchBasicOperation(
  session: LocalSessionPort,
  actor: CommandActor,
  operation: LocalOperation,
) {
  switch (operation.tool) {
    case "list_lightweighting_materials":
      return { ok: true, value: structuredClone(structuralMaterialCatalog) }
    case "model_info":
      return readModelInfo(session)
    case "export_model":
      return encodeExport(session, operation)
    case "create_draft":
    case "preview_draft":
    case "commit_draft":
    case "discard_draft": {
      const result = await dispatchDraftLifecycle(session, actor, operation)
      return hostResult(result)
    }
    default:
      return localFailure("invalid-operation", "The named automation operation is unavailable.")
  }
}

export function createLocalToolExecutor(
  session: LocalSessionPort,
  actor: CommandActor,
  projects?: ProjectToolPort,
  recovery?: DraftRecoveryPort,
  chat?: ProjectChatPort,
): LocalToolExecutor {
  function readChat(
    operation: Extract<LocalOperation, { tool: "read_project_chat" }>,
    signal?: AbortSignal,
  ) {
    return chat
      ? chat.read(operation, signal)
      : localFailure("chat-unavailable", "This connection cannot read project chat.")
  }
  function transfer(
    operation: Extract<
      LocalOperation,
      {
        tool:
          | "prepare_picture_render"
          | "prepare_drawing_export"
          | "prepare_model_export"
          | "prepare_project_backup"
          | "read_export_chunk"
          | "discard_export"
      }
    >,
    signal?: AbortSignal,
  ) {
    return session.exports
      ? session.exports.execute(actor, operation, signal)
      : localFailure(
          "export-unavailable",
          "The paired session cannot prepare file transfers.",
          true,
        )
  }
  async function importFile(operation: LocalImportOperation, signal?: AbortSignal) {
    if (!session.imports)
      return localFailure("import-unavailable", "The paired session cannot import source files.")
    const result = await session.imports.execute(actor, operation, signal)
    if (operation.tool === "begin_import_upload" && result.ok) session.planarImports?.cancel()
    return result
  }
  async function planarImportFile(operation: LocalPlanarImportOperation, signal?: AbortSignal) {
    if (!session.planarImports)
      return localFailure(
        "planar-import-unavailable",
        "The paired session cannot import planar sources.",
      )
    const result = await session.planarImports.execute(actor, operation, signal)
    if (operation.tool === "begin_planar_import_upload" && result.ok) session.imports?.cancel()
    return result
  }
  function assemblyLibrary(operation: LocalOperation, signal?: AbortSignal) {
    return session.assembly
      ? session.assembly.execute(actor, operation, signal)
      : localFailure(
          "assembly-authority-unavailable",
          "The paired document has no assembly authority.",
        )
  }
  function surfaceTexture(operation: LocalOperation, signal?: AbortSignal) {
    return session.surfaceTextures
      ? session.surfaceTextures.execute(actor, operation, signal)
      : localFailure(
          "surface-texture-authority-unavailable",
          "The paired document has no surface texture authority.",
        )
  }
  function isSourceImport(
    operation: LocalOperation,
  ): operation is LocalImportOperation | LocalPlanarImportOperation {
    return isLocalImport(operation) || isLocalPlanarImport(operation)
  }
  function sourceImportFile(
    operation: LocalImportOperation | LocalPlanarImportOperation,
    signal?: AbortSignal,
  ) {
    return isLocalPlanarImport(operation)
      ? planarImportFile(operation, signal)
      : importFile(operation, signal)
  }
  function numericalJob(operation: LocalOperation) {
    const { projectId: _projectId, ...untargeted } = operation
    if (operation.tool === "get_numerical_job" || operation.tool === "cancel_numerical_job")
      return session.numericalJobs
        ? session.numericalJobs.read(
            actor,
            operation.arguments.jobId,
            operation.tool === "cancel_numerical_job",
          )
        : localFailure("numerical-jobs-unavailable", "This session cannot track numerical jobs.")
    if (session.numericalJobs && numericalOperationSchema.safeParse(untargeted).success)
      return session.numericalJobs.start(actor, untargeted)
    return null
  }
  function reviewedProposal(operation: LocalOperation, signal?: AbortSignal) {
    if (operation.tool === "move_history_item") return moveHistoryItem(operation, signal)
    const { projectId: _projectId, ...untargeted } = operation
    const numerical = numericalProposal(untargeted, signal)
    if (numerical) return numerical
    const history = historyOperationSchema.safeParse(untargeted)
    if (history.success)
      return session.history
        ? session.history.execute(actor, history.data, signal)
        : localFailure("history-unavailable", "The paired session cannot navigate saved changes.")
    return null
  }
  function numericalProposal(operation: unknown, signal?: AbortSignal) {
    const printOptimization = printOptimizationOperationSchema.safeParse(operation)
    if (printOptimization.success)
      return session.printOptimization
        ? session.printOptimization.execute(actor, printOptimization.data, signal)
        : localFailure(
            "print-optimization-unavailable",
            "The paired session cannot optimize an exact print solid.",
          )
    const quickLightweighting = quickLightweightingOperationSchema.safeParse(operation)
    if (quickLightweighting.success)
      return session.quickLightweighting
        ? session.quickLightweighting.execute(actor, quickLightweighting.data, signal)
        : localFailure(
            "lightweighting-unavailable",
            "The paired session cannot generate quick lightweighting.",
          )
    const lightweighting = lightweightingOperationSchema.safeParse(operation)
    if (lightweighting.success)
      return session.lightweighting
        ? session.lightweighting.execute(actor, lightweighting.data, signal)
        : localFailure(
            "lightweighting-unavailable",
            "The paired session cannot analyze structural lightweighting.",
          )
    return null
  }
  function measureModel(
    operation: Extract<LocalOperation, { tool: "measure_model" }>,
    signal?: AbortSignal,
  ) {
    return session.measurements
      ? executeModelMeasurementQuery(
          session.measurements,
          actor,
          session.documentId,
          operation,
          signal,
        )
      : localFailure("geometry-unavailable", "The paired session cannot measure exact topology.")
  }
  function moveHistoryItem(
    operation: Extract<LocalOperation, { tool: "move_history_item" }>,
    signal?: AbortSignal,
  ) {
    return session.historyMoves
      ? session.historyMoves.change(actor, operation.arguments, signal)
      : localFailure("history-unavailable", "The paired session cannot reorder History items.")
  }
  function committedReadOperation(operation: LocalOperation, signal?: AbortSignal) {
    if (operation.tool === "inspect_motion_clearance")
      return (
        session.motionClearance?.execute(actor, operation, signal) ??
        localFailure("clearance-unavailable", "The paired session cannot inspect motion clearance.")
      )

    if (operation.tool === "export_design_recipe")
      return session.metadata
        ? session.metadata.exportRecipe(operation.arguments)
        : localFailure("authored-metadata-unavailable", "The paired design cannot export recipes.")
    if (isLocalMetadataRead(operation)) return readMetadata(session, operation)
    if (operation.tool === "measure_model") return measureModel(operation, signal)
    if (operation.tool === "analyze_print_readiness")
      return session.measurements
        ? executePrintReadinessQuery(session.measurements, session.documentId, operation, signal)
        : localFailure("geometry-unavailable", "The paired session cannot analyze print meshes.")
    return null
  }
  function ownedOperation(operation: LocalOperation, signal?: AbortSignal) {
    const proposal = reviewedProposal(operation, signal)
    if (proposal !== null) return proposal
    if (isSourceImport(operation)) return sourceImportFile(operation, signal)
    if (isAssemblyLibraryToolName(operation.tool)) return assemblyLibrary(operation, signal)
    if (isSurfaceTextureToolName(operation.tool)) return surfaceTexture(operation, signal)
    if (isLocalBinaryExport(operation)) return transfer(operation, signal)
    const read = committedReadOperation(operation, signal)
    if (read !== null) return read
    if (operation.tool === "change_metadata")
      return changeMetadata(session, actor, operation, signal)
    return null
  }
  async function renderPreview(
    operation: Extract<LocalOperation, { tool: "render_preview" }>,
    signal?: AbortSignal,
  ) {
    const request = operation.arguments
    const { source: _source, ...options } = request
    const result =
      request.source === "draft"
        ? await session.host.renderDraft?.(
            actor,
            renderDraftPreviewRequestSchema.parse({ schemaVersion: 1, ...options }),
            signal,
          )
        : await session.readRenderPreview?.(
            session.documentId as import("@vibeshape/domain/identifiers").DocumentId,
            request,
            signal,
          )
    return result
      ? hostResult(result)
      : localFailure(
          "render-preview-unavailable",
          "The paired session cannot render model previews.",
        )
  }
  async function execute(operation: LocalOperation, signal?: AbortSignal) {
    if (operation.tool === "list_recoverable_drafts" || operation.tool === "restore_draft")
      return recovery
        ? recovery.execute(operation, signal)
        : localFailure(
            "draft-recovery-unavailable",
            "Recoverable intent is available only to its authenticated local connection owner.",
          )
    if (operation.tool === "render_preview") return renderPreview(operation, signal)
    const owned = ownedOperation(operation, signal)
    if (owned !== null) return owned
    if (isLocalDraftCommand(operation))
      return dispatchDraftCommand(session, actor, operation, signal)
    if (isLocalDraftInspection(operation)) {
      const result = await session.host.inspectDraft(actor, {
        schemaVersion: 1,
        draftId: operation.arguments.draftId,
        query: createLocalInspectionQuery(operation, session.documentId),
      })
      return hostResult(result)
    }
    if (isLocalInspection(operation)) return readCommittedInspection(session, operation)
    return dispatchBasicOperation(session, actor, operation)
  }
  return {
    async execute(operation, signal) {
      if (signal?.aborted)
        return localFailure("request-cancelled", "The automation request was cancelled.", true)
      if (operation.projectId && operation.projectId !== session.documentId)
        return localFailure(
          "project-target-mismatch",
          "The requested project is not active. Use open_project and read model_info before editing.",
        )
      const { projectId: _projectId, ...command } = operation
      operation = command
      if (operation.tool === "read_project_chat") return readChat(operation, signal)
      if (isProjectOperation(operation))
        return projects
          ? projects.execute(operation, signal)
          : localFailure(
              "project-management-unavailable",
              "This connection cannot manage projects.",
            )
      const job = numericalJob(operation)
      return job !== null ? job : execute(operation, signal)
    },
  }
}

export type { LocalOperation }

async function readCommittedInspection(
  session: LocalSessionPort,
  operation: import("@vibeshape/automation-api/local-tools").LocalInspectionOperation,
) {
  const query = createLocalInspectionQuery(operation, session.documentId)
  if (query.kind === "org.vibeshape.sketch.solution" && !session.readSketchSolution)
    return localFailure(
      "geometry-unavailable",
      "The paired session cannot inspect solved sketches.",
      true,
    )
  const result =
    query.kind === "org.vibeshape.sketch.solution"
      ? await session.readSketchSolution?.(query)
      : session.readCad(query)
  if (!result)
    return localFailure("geometry-unavailable", "Solved sketch inspection is unavailable.", true)
  return result.ok ? { ok: true, value: result.view } : diagnostic(result)
}
