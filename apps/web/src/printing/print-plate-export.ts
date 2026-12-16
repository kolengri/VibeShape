import { resolveAuthoredParts } from "@vibeshape/application/authored-parts"
import type {
  PersistentDocumentSession,
  PersistentDocumentSessionReport,
} from "@vibeshape/application/persistent-document-session"
import { resolveSurfaceTextureExportLayers } from "@vibeshape/application/surface-textures"
import type { DocumentSnapshotV6 } from "@vibeshape/domain/document-v6"
import type { PrintPlate } from "@vibeshape/domain/print-plates"
import {
  DEFAULT_SURFACE_TEXTURE_QUALITY,
  type DocumentExportBodies,
  type MeshExportQuality,
} from "@vibeshape/protocol"
import {
  currentGeometryFailure,
  producedRevisionFailure,
} from "../document/document-geometry-export"
import type { ActiveDocumentExportResult } from "../document/document-session-export"

export function printPlateExportFailure(
  message: string,
  sourceCode: string,
): ActiveDocumentExportResult {
  return {
    ok: false,
    diagnostic: { code: "export-failed", message, retryable: false, sourceCode },
  }
}

function printPlateBodies(
  authority: DocumentSnapshotV6,
  report: PersistentDocumentSessionReport,
  plate: PrintPlate,
): DocumentExportBodies | null {
  const resolved = resolveAuthoredParts(authority, report)
  const current = new Map(resolved?.map((part) => [part.part.id, part]))
  const bodies: DocumentExportBodies = []
  for (const { partId } of plate.parts) {
    const part = current.get(partId)
    if (!part?.body) return null
    const { featureId, outputRole } = part.body
    bodies.push({ featureId, outputRole, name: part.part.name })
  }
  return bodies
}

export async function exportSavedPrintPlate(input: {
  session: Pick<PersistentDocumentSession, "authoredSnapshot" | "exportDocument">
  report: PersistentDocumentSessionReport
  plate: PrintPlate
  meshQuality?: MeshExportQuality | undefined
  isCurrent: () => boolean
}): Promise<ActiveDocumentExportResult> {
  const { session, report, plate } = input
  const authority = session.authoredSnapshot
  if (authority?.schemaVersion !== 6 || !plate.parts.length)
    return printPlateExportFailure("The print plate has no assigned parts.", "empty-print-plate")
  const notCurrent = currentGeometryFailure(report, authority.revision)
  if (notCurrent) return { ok: false, diagnostic: notCurrent }
  const bodies = printPlateBodies(authority, report, plate)
  if (!bodies)
    return printPlateExportFailure("An assigned part has no current body.", "part-not-found")
  try {
    const surfaceTextures = resolveSurfaceTextureExportLayers(
      report,
      authority.surfaceTextures,
      bodies,
    )
    const result = await session.exportDocument("3mf", {
      bodies,
      printPlate: {
        title: plate.name,
        bed: plate.bed,
        poses: plate.parts.map(({ partId: _partId, ...pose }) => pose),
      },
      ...(surfaceTextures.length
        ? { surfaceTextures, textureQuality: DEFAULT_SURFACE_TEXTURE_QUALITY }
        : {}),
      ...(input.meshQuality ? { meshQuality: input.meshQuality } : {}),
    })
    if (!input.isCurrent())
      return printPlateExportFailure("The print plate changed during export.", "stale-revision")
    if (!result.ok) return result
    const stale = producedRevisionFailure(result.response.revision, authority.revision)
    if (stale) return { ok: false, diagnostic: stale }
    return {
      ok: true,
      format: "3mf",
      documentName: `${authority.name} - ${plate.name}`,
      file: result.response.file,
      bodyCount: result.response.bodyCount,
    }
  } catch (error) {
    return printPlateExportFailure(
      error instanceof Error ? error.message : "The print plate could not be exported.",
      "print-plate-export-failed",
    )
  }
}
