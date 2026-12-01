import { describe, expect, it } from "bun:test"
import {
  BINARY_EXPORT_CHUNK_MAX_BYTES,
  BINARY_EXPORT_MAX_BYTES,
  binaryExportChunkSchema,
  binaryExportDescriptorSchema,
  binaryExportFilename,
  binaryExportMimeType,
  binaryExportResultMatches,
  localBinaryExportInputs,
} from "./binary-exports"
import { localOperationSchema, localToolOutputs, mcpToolInputJsonSchema } from "./local-tools"
import {
  REMOTE_MESSAGE_MAX_BYTES,
  REMOTE_SESSION_MAX_OPERATIONS,
  remoteBrowserMessageSchema,
  remoteOperationSchema,
} from "./remote-session"

const id = (n: number) => `0195b5ac-b250-7a2c-8c33-${String(n).padStart(12, "0")}`
describe("MCP model export scope", () => {
  it.each(["prepare_model_export", "export_model"] as const)(
    "advertises optional stable Part identity for %s",
    (tool) => {
      const schema = mcpToolInputJsonSchema(tool)
      expect(schema.properties).toHaveProperty("partId")
      expect(schema.required).not.toContain("partId")
      for (const format of ["step", "stl", "3mf", "glb", "obj"]) {
        for (const partId of [undefined, id(10), "Result", ""]) {
          const operation = { tool, arguments: { revision: 4, format, partId } }
          const valid = partId === undefined || partId === id(10)
          expect(localOperationSchema.safeParse(operation).success).toBe(valid)
          expect(remoteOperationSchema.safeParse(operation).success).toBe(
            valid && tool === "prepare_model_export",
          )
        }
      }
    },
  )
})
describe("MCP export tessellation quality", () => {
  it.each(["stl", "3mf", "glb", "obj", "step"] as const)(
    "advertises bounded %s quality on both transports",
    (format) => {
      const meshQuality = { chordTolerance: 0.01, angularTolerance: 0.05 }
      const arguments_ = { revision: 4, format, meshQuality }
      expect(localBinaryExportInputs.prepare_model_export.safeParse(arguments_).success).toBe(
        format !== "step",
      )
      expect(
        remoteOperationSchema.safeParse({ tool: "prepare_model_export", arguments: arguments_ })
          .success,
      ).toBe(format !== "step")
      expect(
        localOperationSchema.safeParse({ tool: "export_model", arguments: arguments_ }).success,
      ).toBe(format !== "step")
      expect(
        remoteOperationSchema.safeParse({
          tool: "prepare_model_export",
          arguments: { ...arguments_, meshQuality: { ...meshQuality, chordTolerance: 0 } },
        }).success,
      ).toBe(false)
    },
  )
})
const descriptor = {
  exportId: id(1),
  documentId: id(2),
  revision: 4,
  format: "step",
  filename: "model.step",
  mimeType: "model/step",
  byteLength: 5,
  sha256: "a".repeat(64),
  expiresAt: "2026-10-04T01:00:00Z",
  chunkMaxBytes: BINARY_EXPORT_CHUNK_MAX_BYTES,
}
const chunk = {
  exportId: id(1),
  documentId: id(2),
  revision: 4,
  offset: 0,
  totalBytes: 5,
  byteLength: 3,
  base64: "AQID",
  nextOffset: 3,
}
describe("drawing export descriptors", () => {
  it.each([
    ["svg", "drawing.svg", "image/svg+xml"],
    ["dxf", "drawing.dxf", "image/vnd.dxf"],
    ["pdf", "drawing.pdf", "application/pdf"],
  ] as const)("names %s sheets as drawings, never model files", (format, filename, mimeType) => {
    expect(binaryExportFilename(format)).toBe(filename)
    expect(binaryExportMimeType(format)).toBe(mimeType)
    expect(
      binaryExportDescriptorSchema.safeParse({ ...descriptor, format, filename, mimeType }).success,
    ).toBe(true)
    expect(
      binaryExportDescriptorSchema.safeParse({
        ...descriptor,
        format,
        filename: `model.${format}`,
        mimeType,
      }).success,
    ).toBe(false)
    const operation = { tool: "prepare_drawing_export", arguments: { revision: 4, format } }
    expect(remoteOperationSchema.safeParse(operation).success).toBe(true)
    expect(
      remoteOperationSchema.safeParse({
        tool: "prepare_model_export",
        arguments: { revision: 4, format },
      }).success,
    ).toBe(false)
    const parsed = localOperationSchema.parse(operation)
    if (parsed.tool !== "prepare_drawing_export") throw new Error("Expected drawing export.")
    expect(parsed.arguments.settings.views).toEqual(["front", "top", "right", "isometric"])
    expect(
      binaryExportResultMatches(
        parsed,
        { ...descriptor, format, filename, mimeType },
        descriptor.documentId,
      ),
    ).toBe(true)
  })
})
describe("visual mesh export descriptors", () => {
  it("names GLB as model/gltf-binary and delivers OBJ with its MTL as a ZIP", () => {
    expect(binaryExportFilename("glb")).toBe("model.glb")
    expect(binaryExportMimeType("glb")).toBe("model/gltf-binary")
    expect(binaryExportFilename("obj")).toBe("model.zip")
    expect(binaryExportMimeType("obj")).toBe("application/zip")
    expect(
      binaryExportDescriptorSchema.safeParse({
        ...descriptor,
        format: "obj",
        filename: "model.zip",
        mimeType: "application/zip",
      }).success,
    ).toBe(true)
    expect(
      binaryExportDescriptorSchema.safeParse({
        ...descriptor,
        format: "obj",
        filename: "model.obj",
        mimeType: "application/zip",
      }).success,
    ).toBe(false)
    expect(
      binaryExportDescriptorSchema.safeParse({
        ...descriptor,
        format: "glb",
        filename: "model.glb",
        mimeType: "model/gltf-binary",
      }).success,
    ).toBe(true)
  })
})
describe("binary export wire contract", () => {
  it("advertises the same four bounded operations locally and remotely, excluding the legacy monolithic remote export", () => {
    for (const operation of [
      { tool: "prepare_model_export", arguments: { revision: 4, format: "step" } },
      { tool: "prepare_project_backup", arguments: { revision: 4 } },
      { tool: "read_export_chunk", arguments: { exportId: id(1), offset: 0 } },
      { tool: "discard_export", arguments: { exportId: id(1) } },
    ])
      expect(remoteOperationSchema.parse(operation)).toEqual<unknown>(
        localOperationSchema.parse(operation),
      )
    expect(
      remoteOperationSchema.safeParse({
        tool: "export_model",
        arguments: { revision: 4, format: "step" },
      }).success,
    ).toBe(false)
    expect(
      remoteOperationSchema.safeParse({
        tool: "read_export_chunk",
        arguments: { exportId: id(1), offset: 0, limit: BINARY_EXPORT_CHUNK_MAX_BYTES + 1 },
      }).success,
    ).toBe(false)
    expect(
      remoteOperationSchema.safeParse({
        tool: "prepare_project_backup",
        arguments: { revision: 4, path: "/private/file" },
      }).success,
    ).toBe(false)
  })
  it("correlates document, revision, format, export identity, offset and exact requested chunk length", () => {
    const preparation = {
      tool: "prepare_model_export",
      arguments: { revision: 4, format: "step" },
    } as const
    expect(binaryExportResultMatches(preparation, descriptor, id(2))).toBe(true)
    expect(binaryExportResultMatches(preparation, { ...descriptor, revision: 3 }, id(2))).toBe(
      false,
    )
    expect(binaryExportResultMatches(preparation, descriptor, id(3))).toBe(false)
    const read = {
      tool: "read_export_chunk",
      arguments: { exportId: id(1), offset: 0, limit: 3 },
    } as const
    expect(binaryExportResultMatches(read, chunk, id(2))).toBe(true)
    expect(binaryExportResultMatches(read, { ...chunk, exportId: id(3) }, id(2))).toBe(false)
    expect(
      binaryExportResultMatches(
        { ...read, arguments: { ...read.arguments, limit: 4 } },
        chunk,
        id(2),
      ),
    ).toBe(false)
    expect(
      binaryExportResultMatches(
        { ...read, arguments: { ...read.arguments, offset: 1 } },
        chunk,
        id(2),
      ),
    ).toBe(false)
    expect(
      binaryExportResultMatches(
        { tool: "discard_export", arguments: { exportId: id(1) } },
        { exportId: id(3), discarded: true },
      ),
    ).toBe(false)
  })
  it("rejects inconsistent byte lengths, invented cursors, malformed base64 and mismatched file types", () => {
    expect(binaryExportDescriptorSchema.safeParse(descriptor).success).toBe(true)
    expect(
      binaryExportDescriptorSchema.safeParse({ ...descriptor, mimeType: "model/stl" }).success,
    ).toBe(false)
    expect(
      binaryExportDescriptorSchema.safeParse({
        ...descriptor,
        byteLength: BINARY_EXPORT_MAX_BYTES + 1,
      }).success,
    ).toBe(false)
    for (const invalid of [
      { ...chunk, byteLength: 2 },
      { ...chunk, nextOffset: null },
      { ...chunk, nextOffset: 4 },
      { ...chunk, base64: "AQI?" },
      { ...chunk, offset: 4 },
      { ...chunk, byteLength: 0, base64: "", nextOffset: 0 },
    ])
      expect(binaryExportChunkSchema.safeParse(invalid).success).toBe(false)
  })
  it("keeps a maximum decoded chunk under the remote wire budget including base64 and envelope", () => {
    const maximum = {
      ...chunk,
      totalBytes: BINARY_EXPORT_MAX_BYTES,
      byteLength: BINARY_EXPORT_CHUNK_MAX_BYTES,
      base64: "A".repeat((BINARY_EXPORT_CHUNK_MAX_BYTES / 3) * 4),
      nextOffset: BINARY_EXPORT_CHUNK_MAX_BYTES,
    }
    const message = remoteBrowserMessageSchema.parse({
      type: "result",
      protocolVersion: 1,
      requestId: id(4),
      tool: "read_export_chunk",
      result: { ok: true, value: maximum },
    })
    if (message.type !== "result") throw new Error("Expected a binary result envelope.")
    expect(localToolOutputs.read_export_chunk.parse(message.result)).toMatchObject({ ok: true })
    // Every envelope field and the encoded binary chunk contain ASCII only.
    expect(JSON.stringify(message).length).toBeLessThan(REMOTE_MESSAGE_MAX_BYTES)
    expect(Math.ceil(BINARY_EXPORT_MAX_BYTES / BINARY_EXPORT_CHUNK_MAX_BYTES) + 2).toBeLessThan(
      REMOTE_SESSION_MAX_OPERATIONS,
    )
  })
})
