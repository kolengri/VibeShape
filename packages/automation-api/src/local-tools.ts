import { assemblyLibraryItemSchema } from "@vibeshape/domain/assembly-library"
import {
  commandIdSchema,
  documentIdSchema,
  draftIdSchema,
  featureIdSchema,
  revisionSchema,
} from "@vibeshape/domain/identifiers"
import { structuralMaterialCatalogSchema } from "@vibeshape/domain/lightweighting-materials"
import { modelDiagnosticsEvidenceSchema } from "@vibeshape/domain/model-diagnostics"
import {
  chamferFeatureParametersV3Schema,
  filletFeatureParametersV3Schema,
} from "@vibeshape/domain/part-design"
import { edgeTopoRefSchema } from "@vibeshape/domain/topology"
import { variableExpressionSchema } from "@vibeshape/domain/variables"
import { z } from "zod"
import {
  derivedReadOperations,
  derivedReadToolInputs,
  motionClearanceReportSchema,
  pictureRenderReceiptSchema,
} from "./derived-reads"
import { utf8StringBytes } from "./query-byte-budget"

export const designRecipeExportArgumentsSchema = z.object({ revision: revisionSchema }).strict()
export const designRecipeExportViewSchema = z
  .object({
    documentId: documentIdSchema,
    revision: revisionSchema,
    format: z.literal("vibeshape.recipe"),
    version: z.literal(1),
    source: z
      .string()
      .max(128 * 1024)
      .refine(
        (source) => utf8StringBytes(source, 128 * 1024) <= 128 * 1024,
        "Recipe source exceeds 128 KiB.",
      ),
  })
  .strict()
export function designRecipeExportResultContextMatches(
  operation: unknown,
  result: { ok: boolean; value?: unknown },
  documentId?: string,
): boolean | null {
  const parsed = z
    .object({
      tool: z.literal("export_design_recipe"),
      arguments: designRecipeExportArgumentsSchema,
    })
    .strict()
    .safeParse(operation)
  if (!parsed.success) return null
  if (!result.ok) return true
  const view = designRecipeExportViewSchema.safeParse(result.value)
  return (
    view.success &&
    view.data.revision === parsed.data.arguments.revision &&
    (documentId === undefined || view.data.documentId === documentId)
  )
}

export const printReadinessArgumentsSchema = z
  .object({
    revision: revisionSchema,
    tensileDirection: z
      .tuple([z.number().finite(), z.number().finite(), z.number().finite()])
      .refine(
        (direction) => direction.some((component) => component !== 0),
        "Expected a nonzero model-space tensile direction.",
      )
      .optional(),
    minimumWallMm: z.number().finite().positive().max(1000).default(0.8),
    overhangAngleDeg: z.number().finite().min(0).max(90).default(45),
    rotationX: z.number().finite().min(-180).max(180),
    rotationY: z.number().finite().min(-180).max(180),
    rotationZ: z.number().finite().min(-180).max(180),
  })
  .strict()
/** Absolute projection onto print Z after the validated model-to-print X and Y rotations. */
export function tensileAcrossLayersFraction(
  direction: [number, number, number],
  settings: { rotationX: number; rotationY: number },
) {
  const scale = Math.max(...direction.map(Math.abs))
  const [x, y, z] = direction
  const rx = (settings.rotationX * Math.PI) / 180
  const ry = (settings.rotationY * Math.PI) / 180
  const normalComponent =
    -(x / scale) * Math.sin(ry) +
    ((y / scale) * Math.sin(rx) + (z / scale) * Math.cos(rx)) * Math.cos(ry)
  return Math.min(1, Math.abs(normalComponent) / Math.hypot(x / scale, y / scale, z / scale))
}

export const printReadinessViewSchema = z
  .object({
    documentId: documentIdSchema,
    ...printReadinessArgumentsSchema.shape,
    heightMm: z.number().finite().nonnegative().optional(),
    tensileAcrossLayersFraction: z.number().finite().min(0).max(1).optional(),
    status: z.enum(["no-findings", "warnings", "unknown"]),
    bodies: z
      .array(
        z
          .object({
            name: z.string().max(512),
            triangleCount: z.number().int().nonnegative(),
            topology: z.enum(["closed", "open-or-invalid", "complexity-limit"]),
            thinTriangles: z.number().int().nonnegative(),
            overhangTriangles: z.number().int().nonnegative(),
            unknownTriangles: z.number().int().nonnegative(),
            minimumThicknessMm: z.number().finite().nonnegative().nullable(),
            bedContactAreaMm2: z.number().finite().nonnegative().optional(),
            thinAreaMm2: z.number().finite().nonnegative(),
            overhangAreaMm2: z.number().finite().nonnegative(),
          })
          .strict(),
      )
      .max(8),
  })
  .strict()
  .superRefine((view, context) => {
    if (!matchesTensileEvidence(view)) {
      context.addIssue({
        code: "custom",
        message: "Tensile evidence must agree with the requested direction and print rotation.",
      })
    }
    const expected =
      view.bodies.length === 0 ||
      view.bodies.some(
        (body) =>
          body.topology !== "closed" ||
          body.unknownTriangles > 0 ||
          body.triangleCount === 0 ||
          body.minimumThicknessMm === null,
      )
        ? "unknown"
        : view.bodies.some((body) => body.thinTriangles > 0 || body.overhangTriangles > 0)
          ? "warnings"
          : "no-findings"
    if (
      view.status !== expected ||
      view.bodies.some(
        (body) =>
          Math.max(body.thinTriangles, body.overhangTriangles, body.unknownTriangles) >
          body.triangleCount,
      )
    )
      context.addIssue({
        code: "custom",
        message: "Print readiness status and coverage must agree with body evidence.",
      })
  })

function matchesTensileEvidence(
  view: z.infer<typeof printReadinessArgumentsSchema> & {
    status: string
    tensileAcrossLayersFraction?: number | undefined
  },
) {
  const score = view.tensileAcrossLayersFraction
  if (!view.tensileDirection) return score === undefined
  if (score === undefined) return view.status === "unknown"
  return Math.abs(score - tensileAcrossLayersFraction(view.tensileDirection, view)) <= 1e-12
}

/** Both transports check echoed source/thresholds; triangle data remains in the browser. */
export function printReadinessResultContextMatches(
  operation: unknown,
  result: { ok: boolean; value?: unknown },
  documentId?: string,
): boolean | null {
  const parsed = z
    .object({
      tool: z.literal("analyze_print_readiness"),
      arguments: printReadinessArgumentsSchema,
      projectId: documentIdSchema.optional(),
    })
    .strict()
    .safeParse(operation)
  if (!parsed.success) return null
  if (!result.ok) return true
  const view = printReadinessViewSchema.safeParse(result.value)
  if (
    !view.success ||
    (documentId !== undefined && view.data.documentId !== documentId) ||
    (parsed.data.projectId !== undefined && view.data.documentId !== parsed.data.projectId)
  )
    return false
  const direction = parsed.data.arguments.tensileDirection
  if (
    direction
      ? !direction.every((v, i) => v === view.data.tensileDirection?.[i])
      : view.data.tensileDirection !== undefined
  )
    return false
  return (
    Object.keys(parsed.data.arguments) as (keyof z.infer<typeof printReadinessArgumentsSchema>)[]
  ).every((key) => key === "tensileDirection" || view.data[key] === parsed.data.arguments[key])
}

import {
  assemblyBomViewSchema,
  assemblyCommitViewSchema,
  assemblyDiscardViewSchema,
  assemblyDraftPreviewSchema,
  assemblyDraftStateSchema,
  assemblyInspectionViewSchema,
  assemblyModelViewSchema,
  assemblyMotionSamplesViewSchema,
  assemblyOperations,
  assemblyToolInputs,
  assemblyToolNames,
} from "./assembly-tools"
import {
  authoredFoldersViewSchema,
  authoredHistoryListArgumentsSchema,
  authoredHistoryViewSchema,
  authoredListArgumentsSchema,
  authoredPartsViewSchema,
  metadataChangeArgumentsSchema,
  metadataCommitViewSchema,
} from "./authored-metadata"
import {
  binaryExportChunkSchema,
  binaryExportDescriptorSchema,
  binaryExportDiscardSchema,
  localBinaryExportInputs,
  localBinaryExportOperations,
} from "./binary-exports"
import { automationDraftInspectionViewSchema } from "./draft-inspection"
import {
  recoverableDraftsViewSchema,
  restoreDraftArgumentsSchema,
  restoredDraftViewSchema,
} from "./draft-recovery"
import {
  automationDraftCommitViewSchema,
  automationDraftDiscardViewSchema,
  automationDraftPreviewSchema,
  automationDraftStateSchema,
} from "./drafts"
import { faceAlignmentOperations, faceAlignmentToolInputs } from "./face-alignment-tools"
import {
  historyMoveCommitViewSchema,
  historyMoveOperationSchema,
  historyMoveToolInputs,
} from "./history-move-tools"
import {
  historyCommitViewSchema,
  historyOperations,
  historyStateViewSchema,
  historyToolInputs,
} from "./history-tools"
import {
  importUploadCommitSchema,
  importUploadDescriptorSchema,
  importUploadDiscardSchema,
  importUploadInspectionSchema,
  localImportInputs,
  localImportOperations,
} from "./imports"
import {
  libraryItemsViewSchema,
  libraryOperations,
  libraryToolInputs,
  libraryVersionViewSchema,
} from "./library-tools"
import {
  lightweightingAnalysisSchema,
  lightweightingOperations,
  lightweightingRequestSchema,
  lightweightingToolInputs,
  lightweightingToolNames,
} from "./lightweighting-tools"
import { localCadInputs, localCadOperations } from "./local-cad-tools"
import {
  localDraftInspectionInputs,
  localDraftInspectionOperations,
} from "./local-draft-inspection"
import { localFailureSchema } from "./local-failure"
import {
  lifecycleToolNames,
  localLifecycleInputs,
  localLifecycleOperations,
} from "./local-lifecycle-tools"
import {
  localPrimitiveInputs,
  localPrimitiveOperations,
  primitiveToolNames,
} from "./local-primitive-tools"
import { localSketchTextInputs, localSketchTextOperations } from "./local-sketch-text-tools"
import { localVariableInputs, localVariableOperations } from "./local-variable-tools"
import {
  measurementOperations,
  measurementToolInputs,
  measurementViewSchema,
} from "./measurement-tools"
import {
  numericalJobOperations,
  numericalJobReceiptSchema,
  numericalJobStatusSchema,
  numericalJobToolInputs,
  numericalJobToolNames,
} from "./numerical-jobs"
import {
  localPlanarImportInputs,
  localPlanarImportOperations,
  planarUploadCommitSchema,
  planarUploadDescriptorSchema,
  planarUploadInspectionSchema,
} from "./planar-imports"
import {
  printOptimizationAnalysisSchema,
  printOptimizationOperations,
  printOptimizationRequestSchema,
  printOptimizationToolInputs,
  printOptimizationToolNames,
} from "./print-optimization-tools"
import { projectChatPageSchema, readProjectChatArgumentsSchema } from "./project-chat"
import {
  projectListSchema,
  projectOperations,
  projectToolInputs,
  projectToolNames,
  projectViewSchema,
} from "./project-tools"
import {
  cadInspectionDetailQuerySchema,
  cadInspectionDetailViewSchema,
  cadInspectionListQuerySchema,
  cadInspectionListViewSchema,
  documentSummaryViewSchema,
  modelBodyMeasurementArgumentsSchema,
  modelBodyMeasurementViewSchema,
  modelBodyTopologyArgumentsSchema,
  modelBodyTopologyViewSchema,
  modelDependenciesArgumentsSchema,
  modelDependenciesViewSchema,
  modelEdgeQuerySchema,
  modelEdgeViewSchema,
  modelMeasurementQuerySchema,
  modelMeasurementViewSchema,
  modelVariableUsageArgumentsSchema,
  modelVariableUsageViewSchema,
  variableListQuerySchema,
  variableListViewSchema,
} from "./queries"
import {
  quickLightweightingAnalysisSchema,
  quickLightweightingOperations,
  quickLightweightingRequestSchema,
  quickLightweightingToolInputs,
  quickLightweightingToolNames,
} from "./quick-lightweighting-tools"
import { renderPreviewArgumentsSchema, renderPreviewResultSchema } from "./render-preview"
import { localSketchCornerInputs, localSketchCornerOperations } from "./sketch-corner-tools"
import { sketchSolutionArgumentsSchema, sketchSolutionViewSchema } from "./sketch-solution-queries"
import {
  surfaceTextureCommitViewSchema,
  surfaceTextureOperations,
  surfaceTexturesViewSchema,
  surfaceTextureToolInputs,
  surfaceTextureToolNames,
} from "./surface-texture-tools"

export {
  LOCAL_FAILURE_MESSAGE_MAX_LENGTH,
  type LocalFailure,
  localFailure,
  localFailureSchema,
} from "./local-failure"

function resultOf<Schema extends z.ZodType>(schema: Schema) {
  return z.discriminatedUnion("ok", [
    z.object({ ok: z.literal(true), value: schema }).strict(),
    localFailureSchema,
  ])
}
const draft = z.object({ draftId: draftIdSchema }).strict()
const feature = {
  draftId: draftIdSchema,
  baseRevision: revisionSchema,
  commandId: commandIdSchema,
  featureId: featureIdSchema,
  label: z.string().min(1).max(120).optional(),
}
const length = z.number().finite().positive().max(1_000_000)
const legacyFillet = z
  .object({
    ...feature,
    targetFeatureId: featureIdSchema,
    radiusMm: length,
    radiusExpression: variableExpressionSchema.optional(),
    edges: z.array(edgeTopoRefSchema).min(1).max(256).optional(),
  })
  .strict()
const fillet = z.union([
  legacyFillet,
  z.object({ ...feature, parameters: filletFeatureParametersV3Schema }).strict(),
])
const legacyChamfer = z
  .object({
    ...feature,
    targetFeatureId: featureIdSchema,
    distanceMm: length,
    distanceExpression: variableExpressionSchema.optional(),
    edges: z.array(edgeTopoRefSchema).min(1).max(256).optional(),
  })
  .strict()
const chamfer = z.union([
  legacyChamfer,
  z.object({ ...feature, parameters: chamferFeatureParametersV3Schema }).strict(),
])
export const localToolInputs = {
  ...derivedReadToolInputs,
  export_design_recipe: designRecipeExportArgumentsSchema,
  analyze_print_readiness: printReadinessArgumentsSchema,
  read_project_chat: readProjectChatArgumentsSchema,
  list_lightweighting_materials: z.object({}).strict(),
  ...projectToolInputs,
  ...lightweightingToolInputs,
  ...numericalJobToolInputs,
  ...quickLightweightingToolInputs,
  ...printOptimizationToolInputs,
  render_preview: renderPreviewArgumentsSchema,
  ...historyToolInputs,
  ...historyMoveToolInputs,
  ...measurementToolInputs,
  ...localPlanarImportInputs,
  ...localImportInputs,
  model_sketch_solution: sketchSolutionArgumentsSchema,
  ...localBinaryExportInputs,
  model_measurements: modelMeasurementQuerySchema.omit({
    kind: true,
    schemaVersion: true,
    documentId: true,
  }),
  ...assemblyToolInputs,
  ...libraryToolInputs,
  ...surfaceTextureToolInputs,
  model_history: authoredHistoryListArgumentsSchema,
  model_dependencies: modelDependenciesArgumentsSchema,
  model_variable_usage: modelVariableUsageArgumentsSchema,
  model_parts: authoredListArgumentsSchema,
  model_folders: authoredListArgumentsSchema,
  change_metadata: metadataChangeArgumentsSchema,
  ...localDraftInspectionInputs,
  model_edges: modelEdgeQuerySchema.omit({ kind: true, schemaVersion: true, documentId: true }),
  model_body_measurements: modelBodyMeasurementArgumentsSchema,
  model_body_topology: modelBodyTopologyArgumentsSchema,
  ...localCadInputs,
  ...localPrimitiveInputs,
  ...localLifecycleInputs,
  ...localSketchTextInputs,
  ...localSketchCornerInputs,
  ...faceAlignmentToolInputs,
  ...localVariableInputs,
  model_variables: variableListQuerySchema.omit({
    kind: true,
    schemaVersion: true,
    documentId: true,
  }),
  create_chamfer: chamfer,
  update_chamfer: chamfer,
  model_tree: cadInspectionListQuerySchema.omit({
    kind: true,
    schemaVersion: true,
    documentId: true,
  }),
  model_entity: cadInspectionDetailQuerySchema.omit({
    kind: true,
    schemaVersion: true,
    documentId: true,
  }),
  model_info: z.object({}).strict(),
  list_recoverable_drafts: z.object({}).strict(),
  restore_draft: restoreDraftArgumentsSchema,
  create_draft: z.object({ baseRevision: revisionSchema }).strict(),
  create_box: z.object({ ...feature, widthMm: length, depthMm: length, heightMm: length }).strict(),
  create_fillet: fillet,
  update_fillet: fillet,
  preview_draft: draft,
  commit_draft: draft,
  discard_draft: draft,
  export_model: localBinaryExportInputs.prepare_model_export,
} as const
export const localModelInfoSchema = z
  .object({
    summary: documentSummaryViewSchema,
    measurements: modelMeasurementViewSchema.nullable(),
    diagnostics: modelDiagnosticsEvidenceSchema.nullable().optional(),
    measurementDiagnostic: localFailureSchema.shape.diagnostic.nullable(),
  })
  .strict()
  .refine(
    (value) =>
      !value.diagnostics ||
      (value.diagnostics.documentId === value.summary.documentId &&
        value.diagnostics.revision === value.summary.revision &&
        (!value.measurements || value.diagnostics.generation === value.measurements.generation)),
    "Diagnostics must describe the same model revision and rebuild.",
  )
  .refine(
    (value) =>
      value.measurements === null ||
      (value.summary.documentId === value.measurements.documentId &&
        value.summary.revision === value.measurements.revision),
    "Model views must describe the same revision.",
  )
export { BINARY_EXPORT_MAX_BYTES as LOCAL_EXPORT_MAX_BYTES } from "./binary-exports"
export const localExportSchema = z
  .object({
    documentId: documentSummaryViewSchema.shape.documentId,
    revision: revisionSchema,
    format: z.enum(["step", "stl", "3mf", "glb", "obj"]),
    filename: z.string().regex(/^[a-zA-Z0-9_-]{1,100}\.(step|stl|3mf|glb|zip)$/),
    mimeType: z.enum([
      "model/step",
      "model/stl",
      "model/3mf",
      "model/gltf-binary",
      "application/zip",
    ]),
    base64: z
      .string()
      .max(8 * 1024 * 1024)
      .regex(/^[A-Za-z0-9+/]*={0,2}$/)
      .refine((value) => value.length % 4 === 0, "Base64 requires complete groups."),
  })
  .strict()
export const localToolOutputs = {
  export_design_recipe: resultOf(designRecipeExportViewSchema),
  analyze_print_readiness: resultOf(printReadinessViewSchema),
  read_project_chat: resultOf(projectChatPageSchema),
  list_recoverable_drafts: resultOf(recoverableDraftsViewSchema),
  restore_draft: resultOf(restoredDraftViewSchema),
  list_lightweighting_materials: resultOf(structuralMaterialCatalogSchema),
  get_numerical_job: resultOf(numericalJobStatusSchema),
  cancel_numerical_job: resultOf(numericalJobStatusSchema),
  analyze_lightweighting: resultOf(
    z.union([
      lightweightingAnalysisSchema,
      numericalJobReceiptSchema.extend({ tool: z.literal("analyze_lightweighting") }),
    ]),
  ),
  request_lightweighting: resultOf(
    z.union([
      lightweightingRequestSchema,
      numericalJobReceiptSchema.extend({ tool: z.literal("request_lightweighting") }),
    ]),
  ),
  analyze_quick_lightweighting: resultOf(
    z.union([
      quickLightweightingAnalysisSchema,
      numericalJobReceiptSchema.extend({ tool: z.literal("analyze_quick_lightweighting") }),
    ]),
  ),
  request_quick_lightweighting: resultOf(
    z.union([
      quickLightweightingRequestSchema,
      numericalJobReceiptSchema.extend({ tool: z.literal("request_quick_lightweighting") }),
    ]),
  ),
  analyze_print_optimization: resultOf(
    z.union([
      printOptimizationAnalysisSchema,
      numericalJobReceiptSchema.extend({ tool: z.literal("analyze_print_optimization") }),
    ]),
  ),
  request_print_optimization: resultOf(
    z.union([
      printOptimizationRequestSchema,
      numericalJobReceiptSchema.extend({ tool: z.literal("request_print_optimization") }),
    ]),
  ),
  list_projects: resultOf(projectListSchema),
  create_project: resultOf(projectViewSchema),
  open_project: resultOf(projectViewSchema),
  render_preview: resultOf(renderPreviewResultSchema),
  model_history_state: resultOf(historyStateViewSchema),
  undo_model: resultOf(historyCommitViewSchema),
  redo_model: resultOf(historyCommitViewSchema),
  move_history_item: resultOf(historyMoveCommitViewSchema),
  measure_model: resultOf(measurementViewSchema),
  model_surface_textures: resultOf(surfaceTexturesViewSchema),
  create_surface_texture: resultOf(surfaceTextureCommitViewSchema),
  update_surface_texture: resultOf(surfaceTextureCommitViewSchema),
  remove_surface_texture: resultOf(surfaceTextureCommitViewSchema),
  begin_planar_import_upload: resultOf(planarUploadDescriptorSchema),
  append_planar_import_chunk: resultOf(planarUploadDescriptorSchema),
  inspect_planar_import_upload: resultOf(planarUploadInspectionSchema),
  commit_planar_import_upload: resultOf(planarUploadCommitSchema),
  discard_planar_import_upload: resultOf(importUploadDiscardSchema),
  create_connect_mounts: resultOf(automationDraftStateSchema),
  update_connect_mounts: resultOf(automationDraftStateSchema),
  update_box: resultOf(automationDraftStateSchema),
  create_cylinder: resultOf(automationDraftStateSchema),
  update_cylinder: resultOf(automationDraftStateSchema),
  create_cone: resultOf(automationDraftStateSchema),
  update_cone: resultOf(automationDraftStateSchema),
  create_sphere: resultOf(automationDraftStateSchema),
  update_sphere: resultOf(automationDraftStateSchema),
  create_torus: resultOf(automationDraftStateSchema),
  update_torus: resultOf(automationDraftStateSchema),
  create_pyramid: resultOf(automationDraftStateSchema),
  update_pyramid: resultOf(automationDraftStateSchema),
  remove_feature: resultOf(automationDraftStateSchema),
  remove_sketch: resultOf(automationDraftStateSchema),
  set_feature_suppressed: resultOf(automationDraftStateSchema),
  rename_project: resultOf(automationDraftStateSchema),
  create_placement: resultOf(automationDraftStateSchema),
  create_face_aligned_placement: resultOf(automationDraftStateSchema),
  update_placement: resultOf(automationDraftStateSchema),
  create_sketch_text: resultOf(automationDraftStateSchema),
  treat_sketch_corner: resultOf(automationDraftStateSchema),
  update_sketch_text: resultOf(automationDraftStateSchema),
  detach_sketch_text: resultOf(automationDraftStateSchema),
  begin_import_upload: resultOf(importUploadDescriptorSchema),
  append_import_chunk: resultOf(importUploadDescriptorSchema),
  inspect_import_upload: resultOf(importUploadInspectionSchema),
  commit_import_upload: resultOf(importUploadCommitSchema),
  discard_import_upload: resultOf(importUploadDiscardSchema),
  model_sketch_solution: resultOf(sketchSolutionViewSchema),
  draft_sketch_solution: resultOf(automationDraftInspectionViewSchema),
  inspect_motion_clearance: resultOf(motionClearanceReportSchema),
  prepare_picture_render: resultOf(pictureRenderReceiptSchema),
  prepare_drawing_export: resultOf(binaryExportDescriptorSchema),
  prepare_model_export: resultOf(binaryExportDescriptorSchema),
  prepare_project_backup: resultOf(binaryExportDescriptorSchema),
  read_export_chunk: resultOf(binaryExportChunkSchema),
  discard_export: resultOf(binaryExportDiscardSchema),
  model_measurements: resultOf(modelMeasurementViewSchema),
  draft_measurements: resultOf(automationDraftInspectionViewSchema),
  model_assembly: resultOf(assemblyModelViewSchema),
  model_assembly_bom: resultOf(assemblyBomViewSchema),
  sample_assembly_motion_study: resultOf(assemblyMotionSamplesViewSchema),
  create_assembly_motion_study: resultOf(assemblyDraftStateSchema),
  update_assembly_motion_study: resultOf(assemblyDraftStateSchema),
  remove_assembly_motion_study: resultOf(assemblyDraftStateSchema),
  inspect_assembly: resultOf(assemblyInspectionViewSchema),
  create_assembly_draft: resultOf(assemblyDraftStateSchema),
  upgrade_assembly: resultOf(assemblyDraftStateSchema),
  create_assembly_definition: resultOf(assemblyDraftStateSchema),
  update_assembly_definition: resultOf(assemblyDraftStateSchema),
  relink_assembly_definition: resultOf(assemblyDraftStateSchema),
  remove_assembly_definition: resultOf(assemblyDraftStateSchema),
  create_assembly_instance: resultOf(assemblyDraftStateSchema),
  update_assembly_instance: resultOf(assemblyDraftStateSchema),
  remove_assembly_instance: resultOf(assemblyDraftStateSchema),
  create_assembly_joint: resultOf(assemblyDraftStateSchema),
  update_assembly_joint: resultOf(assemblyDraftStateSchema),
  remove_assembly_joint: resultOf(assemblyDraftStateSchema),
  preview_assembly_draft: resultOf(assemblyDraftPreviewSchema),
  commit_assembly_draft: resultOf(assemblyCommitViewSchema),
  discard_assembly_draft: resultOf(assemblyDiscardViewSchema),
  library_items: resultOf(libraryItemsViewSchema),
  library_version: resultOf(libraryVersionViewSchema),
  save_library_definition: resultOf(libraryVersionViewSchema),
  update_library_metadata: resultOf(assemblyLibraryItemSchema),
  insert_library_version: resultOf(assemblyDraftStateSchema),
  relink_library_definition: resultOf(assemblyDraftStateSchema),
  detach_library_definition: resultOf(assemblyDraftStateSchema),

  model_history: resultOf(authoredHistoryViewSchema),
  model_parts: resultOf(authoredPartsViewSchema),
  model_folders: resultOf(authoredFoldersViewSchema),
  change_metadata: resultOf(metadataCommitViewSchema),
  draft_tree: resultOf(automationDraftInspectionViewSchema),
  draft_entity: resultOf(automationDraftInspectionViewSchema),
  draft_variables: resultOf(automationDraftInspectionViewSchema),
  draft_edges: resultOf(automationDraftInspectionViewSchema),
  draft_body_measurements: resultOf(automationDraftInspectionViewSchema),
  draft_body_topology: resultOf(automationDraftInspectionViewSchema),
  model_edges: resultOf(modelEdgeViewSchema),
  model_body_measurements: resultOf(modelBodyMeasurementViewSchema),
  model_body_topology: resultOf(modelBodyTopologyViewSchema),
  model_variables: resultOf(variableListViewSchema),
  create_variable: resultOf(automationDraftStateSchema),
  set_variable_expression: resultOf(automationDraftStateSchema),
  rename_variable: resultOf(automationDraftStateSchema),
  remove_variable: resultOf(automationDraftStateSchema),
  replace_variable_table: resultOf(automationDraftStateSchema),
  create_chamfer: resultOf(automationDraftStateSchema),
  update_chamfer: resultOf(automationDraftStateSchema),

  model_tree: resultOf(cadInspectionListViewSchema),
  model_entity: resultOf(cadInspectionDetailViewSchema),
  model_dependencies: resultOf(modelDependenciesViewSchema),
  model_variable_usage: resultOf(modelVariableUsageViewSchema),
  create_sketch: resultOf(automationDraftStateSchema),
  update_sketch: resultOf(automationDraftStateSchema),
  create_extrude: resultOf(automationDraftStateSchema),
  update_extrude: resultOf(automationDraftStateSchema),
  create_face_extent_extrude: resultOf(automationDraftStateSchema),
  update_face_extent_extrude: resultOf(automationDraftStateSchema),
  create_body_revolve: resultOf(automationDraftStateSchema),
  update_body_revolve: resultOf(automationDraftStateSchema),
  create_body_subtract: resultOf(automationDraftStateSchema),
  update_body_subtract: resultOf(automationDraftStateSchema),
  create_revolve: resultOf(automationDraftStateSchema),
  update_revolve: resultOf(automationDraftStateSchema),
  create_hole: resultOf(automationDraftStateSchema),
  update_hole: resultOf(automationDraftStateSchema),
  create_reference_mirror: resultOf(automationDraftStateSchema),
  update_reference_mirror: resultOf(automationDraftStateSchema),
  create_reference_split: resultOf(automationDraftStateSchema),
  update_reference_split: resultOf(automationDraftStateSchema),
  create_reference_body_pattern: resultOf(automationDraftStateSchema),
  update_reference_body_pattern: resultOf(automationDraftStateSchema),
  create_mirror: resultOf(automationDraftStateSchema),
  create_shell: resultOf(automationDraftStateSchema),
  update_mirror: resultOf(automationDraftStateSchema),
  update_shell: resultOf(automationDraftStateSchema),
  create_face_draft: resultOf(automationDraftStateSchema),
  update_face_draft: resultOf(automationDraftStateSchema),
  create_scale: resultOf(automationDraftStateSchema),
  create_thicken: resultOf(automationDraftStateSchema),
  update_thicken: resultOf(automationDraftStateSchema),
  create_press_pull: resultOf(automationDraftStateSchema),
  update_press_pull: resultOf(automationDraftStateSchema),
  update_scale: resultOf(automationDraftStateSchema),
  create_fdm: resultOf(automationDraftStateSchema),
  update_fdm: resultOf(automationDraftStateSchema),
  create_thread: resultOf(automationDraftStateSchema),
  update_thread: resultOf(automationDraftStateSchema),
  create_body_pattern: resultOf(automationDraftStateSchema),
  update_body_pattern: resultOf(automationDraftStateSchema),
  create_split: resultOf(automationDraftStateSchema),
  update_split: resultOf(automationDraftStateSchema),
  create_loft: resultOf(automationDraftStateSchema),
  update_loft: resultOf(automationDraftStateSchema),
  create_sweep: resultOf(automationDraftStateSchema),
  update_sweep: resultOf(automationDraftStateSchema),
  create_coil: resultOf(automationDraftStateSchema),
  update_coil: resultOf(automationDraftStateSchema),
  create_datum_plane: resultOf(automationDraftStateSchema),
  update_datum_plane: resultOf(automationDraftStateSchema),
  create_datum_point: resultOf(automationDraftStateSchema),
  update_datum_point: resultOf(automationDraftStateSchema),
  create_boolean: resultOf(automationDraftStateSchema),
  update_boolean: resultOf(automationDraftStateSchema),
  create_union: resultOf(automationDraftStateSchema),
  update_union: resultOf(automationDraftStateSchema),
  create_compound: resultOf(automationDraftStateSchema),
  update_compound: resultOf(automationDraftStateSchema),
  model_info: resultOf(localModelInfoSchema),
  create_draft: resultOf(automationDraftStateSchema),
  create_box: resultOf(automationDraftStateSchema),
  create_fillet: resultOf(automationDraftStateSchema),
  update_fillet: resultOf(automationDraftStateSchema),
  preview_draft: resultOf(automationDraftPreviewSchema),
  commit_draft: resultOf(automationDraftCommitViewSchema),
  discard_draft: resultOf(automationDraftDiscardViewSchema),
  export_model: resultOf(localExportSchema),
} as const
export const localToolNameSchema = z.enum([
  "read_project_chat",
  "list_recoverable_drafts",
  "restore_draft",
  "list_lightweighting_materials",
  ...projectToolNames,
  ...lightweightingToolNames,
  ...numericalJobToolNames,
  ...quickLightweightingToolNames,
  ...printOptimizationToolNames,
  "render_preview",
  "model_history_state",
  "undo_model",
  "redo_model",
  "move_history_item",
  "measure_model",
  "analyze_print_readiness",
  "export_design_recipe",
  "begin_planar_import_upload",
  "append_planar_import_chunk",
  "inspect_planar_import_upload",
  "commit_planar_import_upload",
  "discard_planar_import_upload",
  ...primitiveToolNames,
  ...lifecycleToolNames,
  "create_placement",
  "create_face_aligned_placement",
  "update_placement",
  "create_sketch_text",
  "treat_sketch_corner",
  "update_sketch_text",
  "detach_sketch_text",
  "begin_import_upload",
  "append_import_chunk",
  "inspect_import_upload",
  "commit_import_upload",
  "discard_import_upload",
  "model_sketch_solution",
  "draft_sketch_solution",
  "prepare_picture_render",
  "inspect_motion_clearance",
  "prepare_drawing_export",
  "prepare_model_export",
  "prepare_project_backup",
  "read_export_chunk",
  "discard_export",
  "model_measurements",
  "draft_measurements",
  ...assemblyToolNames,
  ...surfaceTextureToolNames,
  "library_items",
  "library_version",
  "save_library_definition",
  "update_library_metadata",
  "insert_library_version",
  "relink_library_definition",
  "detach_library_definition",
  "model_history",
  "model_parts",
  "model_folders",
  "change_metadata",
  "draft_tree",
  "draft_entity",
  "draft_variables",
  "draft_edges",
  "draft_body_measurements",
  "draft_body_topology",
  "model_edges",
  "model_body_measurements",
  "model_body_topology",
  "model_variables",
  "create_variable",
  "set_variable_expression",
  "rename_variable",
  "remove_variable",
  "replace_variable_table",
  "create_chamfer",
  "update_chamfer",

  "model_tree",
  "model_entity",
  "model_dependencies",
  "model_variable_usage",
  "create_sketch",
  "update_sketch",
  "create_extrude",
  "update_extrude",
  "create_face_extent_extrude",
  "update_face_extent_extrude",
  "create_body_revolve",
  "update_body_revolve",
  "create_body_subtract",
  "update_body_subtract",
  "create_revolve",
  "update_revolve",
  "create_hole",
  "update_hole",
  "create_reference_mirror",
  "update_reference_mirror",
  "create_reference_split",
  "update_reference_split",
  "create_reference_body_pattern",
  "update_reference_body_pattern",
  "create_mirror",
  "create_shell",
  "update_mirror",
  "update_shell",
  "create_face_draft",
  "update_face_draft",
  "create_scale",
  "create_thicken",
  "update_thicken",
  "create_press_pull",
  "update_press_pull",
  "update_scale",
  "create_fdm",
  "update_fdm",
  "create_thread",
  "update_thread",
  "create_body_pattern",
  "update_body_pattern",
  "create_split",
  "update_split",
  "create_loft",
  "update_loft",
  "create_sweep",
  "update_sweep",
  "create_coil",
  "update_coil",
  "create_datum_plane",
  "update_datum_plane",
  "create_datum_point",
  "update_datum_point",
  "create_boolean",
  "update_boolean",
  "create_union",
  "update_union",
  "create_compound",
  "update_compound",
  "model_info",
  "create_draft",
  "create_box",
  "create_fillet",
  "update_fillet",
  "preview_draft",
  "commit_draft",
  "discard_draft",
  "export_model",
])
export type LocalToolName = z.infer<typeof localToolNameSchema>
const untargetedOperationSchema = z.discriminatedUnion("tool", [
  ...derivedReadOperations,
  z
    .object({
      tool: z.literal("export_design_recipe"),
      arguments: designRecipeExportArgumentsSchema,
    })
    .strict(),
  z
    .object({
      tool: z.literal("analyze_print_readiness"),
      arguments: printReadinessArgumentsSchema,
    })
    .strict(),
  z
    .object({
      tool: z.literal("list_lightweighting_materials"),
      arguments: localToolInputs.list_lightweighting_materials,
    })
    .strict(),
  z.strictObject({
    tool: z.literal("read_project_chat"),
    arguments: readProjectChatArgumentsSchema,
  }),
  ...projectOperations,
  ...lightweightingOperations,
  ...numericalJobOperations,
  ...quickLightweightingOperations,
  ...printOptimizationOperations,
  z.object({ tool: z.literal("render_preview"), arguments: renderPreviewArgumentsSchema }).strict(),
  ...localPlanarImportOperations,
  ...localBinaryExportOperations,
  ...localImportOperations,
  z
    .object({
      tool: z.literal("model_sketch_solution"),
      arguments: localToolInputs.model_sketch_solution,
    })
    .strict(),
  z
    .object({
      tool: z.literal("model_measurements"),
      arguments: localToolInputs.model_measurements,
    })
    .strict(),
  ...historyOperations,
  historyMoveOperationSchema,
  ...measurementOperations,
  ...assemblyOperations,
  ...libraryOperations,
  ...surfaceTextureOperations,
  z.object({ tool: z.literal("model_history"), arguments: localToolInputs.model_history }).strict(),
  z.object({ tool: z.literal("model_parts"), arguments: localToolInputs.model_parts }).strict(),
  z.object({ tool: z.literal("model_folders"), arguments: localToolInputs.model_folders }).strict(),
  z
    .object({ tool: z.literal("change_metadata"), arguments: localToolInputs.change_metadata })
    .strict(),
  ...localDraftInspectionOperations,
  z
    .object({
      tool: z.literal("model_body_topology"),
      arguments: localToolInputs.model_body_topology,
    })
    .strict(),
  z.object({ tool: z.literal("model_edges"), arguments: localToolInputs.model_edges }).strict(),
  z
    .object({
      tool: z.literal("model_body_measurements"),
      arguments: localToolInputs.model_body_measurements,
    })
    .strict(),
  ...localCadOperations,
  ...localPrimitiveOperations,
  ...localLifecycleOperations,
  ...localSketchTextOperations,
  ...localSketchCornerOperations,
  ...faceAlignmentOperations,
  ...localVariableOperations,
  z
    .object({ tool: z.literal("model_variables"), arguments: localToolInputs.model_variables })
    .strict(),
  z
    .object({ tool: z.literal("create_chamfer"), arguments: localToolInputs.create_chamfer })
    .strict(),
  z
    .object({ tool: z.literal("update_chamfer"), arguments: localToolInputs.update_chamfer })
    .strict(),

  z.object({ tool: z.literal("model_tree"), arguments: localToolInputs.model_tree }).strict(),
  z.object({ tool: z.literal("model_entity"), arguments: localToolInputs.model_entity }).strict(),
  z
    .object({
      tool: z.literal("model_dependencies"),
      arguments: localToolInputs.model_dependencies,
    })
    .strict(),
  z
    .object({
      tool: z.literal("model_variable_usage"),
      arguments: localToolInputs.model_variable_usage,
    })
    .strict(),
  z.object({ tool: z.literal("model_info"), arguments: localToolInputs.model_info }).strict(),
  z
    .object({
      tool: z.literal("list_recoverable_drafts"),
      arguments: localToolInputs.list_recoverable_drafts,
    })
    .strict(),
  z.object({ tool: z.literal("restore_draft"), arguments: localToolInputs.restore_draft }).strict(),
  z.object({ tool: z.literal("create_draft"), arguments: localToolInputs.create_draft }).strict(),
  z.object({ tool: z.literal("create_box"), arguments: localToolInputs.create_box }).strict(),
  z.object({ tool: z.literal("create_fillet"), arguments: localToolInputs.create_fillet }).strict(),
  z.object({ tool: z.literal("update_fillet"), arguments: localToolInputs.update_fillet }).strict(),
  z.object({ tool: z.literal("preview_draft"), arguments: localToolInputs.preview_draft }).strict(),
  z.object({ tool: z.literal("commit_draft"), arguments: localToolInputs.commit_draft }).strict(),
  z.object({ tool: z.literal("discard_draft"), arguments: localToolInputs.discard_draft }).strict(),
  z.object({ tool: z.literal("export_model"), arguments: localToolInputs.export_model }).strict(),
])
// Target identity travels beside the command so strict authored payloads remain unchanged.
export const localOperationSchema = z
  .object({ projectId: documentIdSchema.optional() })
  .passthrough()
  .transform(({ projectId, ...operation }, context) => {
    const parsed = untargetedOperationSchema.safeParse(operation)
    if (!parsed.success) {
      context.addIssue({ code: "custom", message: "Invalid tool operation." })
      return z.NEVER
    }
    const targeted: z.infer<typeof untargetedOperationSchema> & {
      projectId?: z.infer<typeof documentIdSchema>
    } = projectId === undefined ? parsed.data : { ...parsed.data, projectId }
    return targeted
  })
export type LocalOperation = z.infer<typeof localOperationSchema> & {
  projectId?: z.infer<typeof documentIdSchema>
}
export type ProjectOperation = Extract<LocalOperation, { tool: (typeof projectToolNames)[number] }>
export function isProjectOperation(operation: LocalOperation): operation is ProjectOperation {
  return projectToolNames.some((name) => name === operation.tool)
}
export function mcpToolInputSchema(name: LocalToolName) {
  if (
    name === "create_chamfer" ||
    name === "update_chamfer" ||
    name === "create_fillet" ||
    name === "update_fillet"
  ) {
    const versioned = name.endsWith("_chamfer") ? chamfer : fillet
    return z.union([
      versioned.options[0].extend({ projectId: documentIdSchema.optional() }),
      versioned.options[1].extend({ projectId: documentIdSchema.optional() }),
    ])
  }
  if (name === "prepare_picture_render" || name === "inspect_motion_clearance")
    return localToolInputs[name].safeExtend({ projectId: documentIdSchema.optional() })
  if (name === "create_face_aligned_placement")
    return localToolInputs.create_face_aligned_placement.safeExtend({
      projectId: documentIdSchema.optional(),
    })
  if (name === "measure_model")
    return z.discriminatedUnion("source", [
      localToolInputs.measure_model.options[0].extend({ projectId: documentIdSchema.optional() }),
      localToolInputs.measure_model.options[1].extend({ projectId: documentIdSchema.optional() }),
    ])
  if (name === "render_preview")
    return z.discriminatedUnion("source", [
      localToolInputs.render_preview.options[0].extend({ projectId: documentIdSchema.optional() }),
      localToolInputs.render_preview.options[1].extend({ projectId: documentIdSchema.optional() }),
    ])
  return projectToolNames.some((projectTool) => projectTool === name)
    ? localToolInputs[name]
    : localToolInputs[name].extend({ projectId: documentIdSchema.optional() })
}
export function mcpToolInputJsonSchema(name: LocalToolName) {
  // Sketch preprocessing accepts legacy values whose custom input types cannot be represented.
  // Keep their canonical output shape; all other tools must advertise optional input defaults.
  const io = name === "create_sketch" || name === "update_sketch" ? "output" : "input"
  return {
    ...z.toJSONSchema(mcpToolInputSchema(name), { reused: "ref", io }),
    type: "object" as const,
    ...(name === "sample_assembly_motion_study"
      ? {
          not: {
            required: ["timesSeconds"],
            anyOf: [{ required: ["sampleCount"] }, { required: ["reverse"] }],
          },
        }
      : {}),
  }
}
export function parseMcpToolCall(name: string, input: unknown) {
  const tool = localToolNameSchema.safeParse(name)
  if (!tool.success) return localOperationSchema.safeParse({ tool: name, arguments: input })
  if (projectToolNames.some((projectTool) => projectTool === tool.data))
    return localOperationSchema.safeParse({ tool: name, arguments: input })
  const args = mcpToolInputSchema(tool.data).safeParse(input)
  if (!args.success) return localOperationSchema.safeParse(null)
  const { projectId, ...argumentsValue } = args.data
  return localOperationSchema.safeParse({
    tool: name,
    arguments: argumentsValue,
    ...(projectId ? { projectId } : {}),
  })
}
export type LocalToolResult = z.infer<(typeof localToolOutputs)[LocalToolName]>

export type LocalDraftCommandOperation = Extract<
  LocalOperation,
  { arguments: { commandId: string; draftId: string } }
>
export type LocalPrimitiveCommandOperation = Extract<
  LocalOperation,
  { tool: (typeof primitiveToolNames)[number] }
>
export type LocalLifecycleCommandOperation = Extract<
  LocalOperation,
  { tool: (typeof lifecycleToolNames)[number] }
>
export function isLocalPrimitiveCommand(
  operation: LocalOperation,
): operation is LocalPrimitiveCommandOperation {
  return operation.tool in localPrimitiveInputs
}
export function isLocalLifecycleCommand(
  operation: LocalOperation,
): operation is LocalLifecycleCommandOperation {
  return operation.tool in localLifecycleInputs
}

export function isLocalDraftCommand(
  operation: LocalOperation,
): operation is LocalDraftCommandOperation {
  return "commandId" in operation.arguments && "draftId" in operation.arguments
}

export type LocalInspectionOperation = Extract<
  LocalOperation,
  {
    tool:
      | "model_sketch_solution"
      | "model_measurements"
      | "model_tree"
      | "model_entity"
      | "model_dependencies"
      | "model_variable_usage"
      | "model_variables"
      | "model_edges"
      | "model_body_measurements"
      | "model_body_topology"
  }
>

export type LocalDraftInspectionOperation = Extract<
  LocalOperation,
  {
    tool:
      | "draft_sketch_solution"
      | "draft_measurements"
      | "draft_tree"
      | "draft_entity"
      | "draft_variables"
      | "draft_edges"
      | "draft_body_measurements"
      | "draft_body_topology"
  }
>

export function isLocalDraftInspection(
  operation: LocalOperation,
): operation is LocalDraftInspectionOperation {
  return (
    operation.tool === "draft_sketch_solution" ||
    operation.tool === "draft_measurements" ||
    operation.tool === "draft_tree" ||
    operation.tool === "draft_entity" ||
    operation.tool === "draft_variables" ||
    operation.tool === "draft_edges" ||
    operation.tool === "draft_body_measurements" ||
    operation.tool === "draft_body_topology"
  )
}

export function isLocalInspection(
  operation: LocalOperation,
): operation is LocalInspectionOperation {
  return (
    operation.tool === "model_sketch_solution" ||
    operation.tool === "model_measurements" ||
    operation.tool === "model_tree" ||
    operation.tool === "model_entity" ||
    operation.tool === "model_dependencies" ||
    operation.tool === "model_variable_usage" ||
    operation.tool === "model_variables" ||
    operation.tool === "model_edges" ||
    operation.tool === "model_body_measurements" ||
    operation.tool === "model_body_topology"
  )
}

export type LocalMetadataReadOperation = Extract<
  LocalOperation,
  { tool: "model_parts" | "model_folders" | "model_history" }
>
export function isLocalMetadataRead(
  operation: LocalOperation,
): operation is LocalMetadataReadOperation {
  return (
    operation.tool === "model_parts" ||
    operation.tool === "model_folders" ||
    operation.tool === "model_history"
  )
}
export function isLocalMetadataTool(tool: LocalToolName) {
  return (
    tool === "model_parts" ||
    tool === "model_folders" ||
    tool === "model_history" ||
    tool === "change_metadata"
  )
}
