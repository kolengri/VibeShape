import { documentIdSchema, partIdSchema, revisionSchema } from "@vibeshape/domain/identifiers"
import { z } from "zod"
import { prepareDrawingExportArgumentsSchema } from "./drawing-export-arguments"
import type { LocalOperation } from "./local-tools"
import { preparePictureRenderArgumentsSchema } from "./picture-render-arguments"

export const BINARY_EXPORT_MAX_BYTES = 6 * 1024 * 1024
export const BINARY_EXPORT_CHUNK_MAX_BYTES = 90 * 1024
export const BINARY_EXPORT_TTL_MS = 5 * 60 * 1000
const exportId = z.uuid()
const byteOffset = z.number().int().min(0).max(BINARY_EXPORT_MAX_BYTES)
const meshExportQualitySchema = z.strictObject({
  chordTolerance: z.number().finite().min(0.005).max(1),
  angularTolerance: z.number().finite().min(0.01).max(0.5),
})
export const binaryExportFormatSchema = z.enum([
  "step",
  "stl",
  "3mf",
  "glb",
  "obj",
  "vshape",
  "png",
  "svg",
  "dxf",
  "pdf",
])
const descriptorFields = {
  exportId,
  documentId: documentIdSchema,
  revision: revisionSchema,
  format: binaryExportFormatSchema,
  filename: z
    .string()
    .regex(/^(?:model\.(?:step|stl|3mf|glb|zip|vshape|png)|drawing\.(?:svg|dxf|pdf))$/),
  mimeType: z.enum([
    "model/step",
    "model/stl",
    "model/3mf",
    "model/gltf-binary",
    "application/zip",
    "application/octet-stream",
    "image/png",
    "image/svg+xml",
    "image/vnd.dxf",
    "application/pdf",
  ]),
  byteLength: z.number().int().positive().max(BINARY_EXPORT_MAX_BYTES),
  sha256: z.string().regex(/^[a-f0-9]{64}$/),
  expiresAt: z.iso.datetime(),
  chunkMaxBytes: z.literal(BINARY_EXPORT_CHUNK_MAX_BYTES),
}
export const binaryExportDescriptorSchema = z
  .object(descriptorFields)
  .strict()
  .refine(
    (value) =>
      value.filename === binaryExportFilename(value.format) &&
      value.mimeType === binaryExportMimeType(value.format),
    "Export filename and media type must match its format.",
  )
export const binaryExportChunkSchema = z
  .object({
    exportId,
    documentId: documentIdSchema,
    revision: revisionSchema,
    offset: byteOffset,
    totalBytes: descriptorFields.byteLength,
    byteLength: z.number().int().min(0).max(BINARY_EXPORT_CHUNK_MAX_BYTES),
    base64: z
      .string()
      .max((BINARY_EXPORT_CHUNK_MAX_BYTES / 3) * 4)
      .regex(/^[A-Za-z0-9+/]*={0,2}$/)
      .refine((value) => value.length % 4 === 0),
    nextOffset: byteOffset.nullable(),
  })
  .strict()
  .refine(chunkIsConsistent, "Export chunk length and next offset must match its bytes.")
export const binaryExportDiscardSchema = z.object({ exportId, discarded: z.literal(true) }).strict()
export const localBinaryExportInputs = {
  prepare_picture_render: preparePictureRenderArgumentsSchema,
  prepare_drawing_export: prepareDrawingExportArgumentsSchema,
  prepare_model_export: z
    .object({
      revision: revisionSchema,
      partId: partIdSchema
        .describe(
          "Stable Part ID from model_parts at the requested revision. Omit for all model bodies.",
        )
        .optional(),
      format: binaryExportFormatSchema.exclude(["vshape", "png", "svg", "dxf", "pdf"]),
      meshQuality: meshExportQualitySchema.optional(),
    })
    .strict()
    .refine((input) => !input.meshQuality || input.format !== "step", {
      message: "Mesh quality is available only for mesh export formats.",
    }),
  prepare_project_backup: z.object({ revision: revisionSchema }).strict(),
  read_export_chunk: z
    .object({
      exportId,
      offset: byteOffset,
      limit: z
        .number()
        .int()
        .min(1)
        .max(BINARY_EXPORT_CHUNK_MAX_BYTES)
        .default(BINARY_EXPORT_CHUNK_MAX_BYTES),
    })
    .strict(),
  discard_export: z.object({ exportId }).strict(),
}
export const localBinaryExportOperations = [
  z.strictObject({
    tool: z.literal("prepare_picture_render"),
    arguments: preparePictureRenderArgumentsSchema,
  }),
  z.strictObject({
    tool: z.literal("prepare_drawing_export"),
    arguments: prepareDrawingExportArgumentsSchema,
  }),
  z
    .object({
      tool: z.literal("prepare_model_export"),
      arguments: localBinaryExportInputs.prepare_model_export,
    })
    .strict(),
  z
    .object({
      tool: z.literal("prepare_project_backup"),
      arguments: localBinaryExportInputs.prepare_project_backup,
    })
    .strict(),
  z
    .object({
      tool: z.literal("read_export_chunk"),
      arguments: localBinaryExportInputs.read_export_chunk,
    })
    .strict(),
  z
    .object({
      tool: z.literal("discard_export"),
      arguments: localBinaryExportInputs.discard_export,
    })
    .strict(),
] as const
const operationSchema = z.discriminatedUnion("tool", localBinaryExportOperations)
export type LocalBinaryExportOperation = z.infer<typeof operationSchema>
export type BinaryExportDescriptor = z.infer<typeof binaryExportDescriptorSchema>
export type BinaryExportChunk = z.infer<typeof binaryExportChunkSchema>
export function isLocalBinaryExport(
  operation: LocalOperation,
): operation is LocalBinaryExportOperation {
  return (
    operation.tool === "prepare_picture_render" ||
    operation.tool === "prepare_drawing_export" ||
    operation.tool === "prepare_model_export" ||
    operation.tool === "prepare_project_backup" ||
    operation.tool === "read_export_chunk" ||
    operation.tool === "discard_export"
  )
}
export function binaryExportResultMatches(
  operation: LocalBinaryExportOperation,
  value: unknown,
  documentId?: string,
) {
  if (operation.tool === "prepare_picture_render") {
    const receipt = z.object({ file: binaryExportDescriptorSchema }).parse(value)
    return (
      receipt.file.format === "png" &&
      receipt.file.revision === operation.arguments.revision &&
      (documentId === undefined || receipt.file.documentId === documentId)
    )
  }
  if (operation.tool === "discard_export")
    return binaryExportDiscardSchema.parse(value).exportId === operation.arguments.exportId
  if (operation.tool === "read_export_chunk") {
    const chunk = binaryExportChunkSchema.parse(value)
    return (
      (documentId === undefined || chunk.documentId === documentId) &&
      chunk.exportId === operation.arguments.exportId &&
      chunk.offset === operation.arguments.offset &&
      chunk.byteLength === Math.min(operation.arguments.limit, chunk.totalBytes - chunk.offset)
    )
  }
  const file = binaryExportDescriptorSchema.parse(value)
  return (
    (documentId === undefined || file.documentId === documentId) &&
    file.revision === operation.arguments.revision &&
    file.format ===
      (operation.tool === "prepare_project_backup" ? "vshape" : operation.arguments.format)
  )
}
export function binaryExportMimeType(format: z.infer<typeof binaryExportFormatSchema>) {
  const types = {
    png: "image/png",
    svg: "image/svg+xml",
    dxf: "image/vnd.dxf",
    pdf: "application/pdf",
    step: "model/step",
    stl: "model/stl",
    "3mf": "model/3mf",
    glb: "model/gltf-binary",
    obj: "application/zip",
    vshape: "application/octet-stream",
  } as const
  return types[format]
}
/** OBJ travels as a ZIP with its MTL library; drawing sheets use a `drawing` stem. */
export function binaryExportFilename(format: z.infer<typeof binaryExportFormatSchema>) {
  if (format === "obj") return "model.zip"
  if (format === "svg" || format === "dxf" || format === "pdf") return `drawing.${format}`
  return `model.${format}`
}

function chunkIsConsistent(value: {
  base64: string
  byteLength: number
  offset: number
  totalBytes: number
  nextOffset: number | null
}) {
  const padding = value.base64.endsWith("==") ? 2 : value.base64.endsWith("=") ? 1 : 0
  const end = value.offset + value.byteLength
  return (
    value.byteLength === (value.base64.length / 4) * 3 - padding &&
    end <= value.totalBytes &&
    (value.byteLength > 0 || value.offset === value.totalBytes) &&
    value.nextOffset === (end === value.totalBytes ? null : end)
  )
}
