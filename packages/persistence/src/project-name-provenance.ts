import type { DocumentAuthorityEvent, DocumentSnapshot, SessionId } from "@vibeshape/domain"
import { validAuthorityEvent, validLegacyEvent } from "./authority-records"
import type { VibeShapeDatabase } from "./database"
import { type ProjectCatalogRecord, requireAuthoritativeProject } from "./project-catalog"
import { leaseRecordSchema, projectRecordSchema } from "./schemas"

type ProjectNameHead = Pick<DocumentSnapshot, "id" | "revision" | "name" | "createdAt">
const NAME_HISTORY_BATCH_SIZE = 64
const optionalLeaseSchema = leaseRecordSchema.optional()
const optionalLegacyProjectSchema = projectRecordSchema.optional()

async function legacyNameHistoryRevision(database: VibeShapeDatabase, head: ProjectCatalogRecord) {
  if (head.schemaVersion === 0) return head.headRevision
  if (head.migrationDiagnostic !== null || head.unavailableRecords.length > 0) return null
  const legacy = optionalLegacyProjectSchema.parse(await database.projects.get(head.documentId))
  const revision = legacy?.headRevision ?? 0
  return revision <= head.headRevision ? revision : null
}

async function readNameHead(
  database: VibeShapeDatabase,
  expected: ProjectNameHead,
  sessionId: SessionId,
) {
  return database.transaction(
    "r",
    [database.projects, database.projectsV1, database.leases],
    async () => {
      const { id, revision, name, createdAt } = expected
      const project = await requireAuthoritativeProject(database, id)
      if (
        project.headRevision !== revision ||
        project.name !== name ||
        project.createdAt !== createdAt
      )
        return null

      const lease = optionalLeaseSchema.parse(await database.leases.get(id))
      // The ordinary write path can reacquire an expired lease at an exact snapshot.
      if (
        lease &&
        (lease.expiresAt > Date.now()
          ? lease.ownerId !== sessionId
          : project.latestSnapshotRevision !== revision)
      )
        return null

      const legacyRevision = await legacyNameHistoryRevision(database, project)
      return legacyRevision === null ? null : { legacyRevision, updatedAt: project.updatedAt }
    },
  )
}

function keepsOriginalName(event: DocumentAuthorityEvent, originalName: string): boolean {
  switch (event.type) {
    case "org.vibeshape.document.authored-changed":
      return keepsOriginalName(event.authoredEvent, originalName)
    case "org.vibeshape.document.model-changed":
      return keepsOriginalName(event.modelEvent, originalName)
    case "org.vibeshape.document.created":
      return event.revision === 1 && event.name === originalName
    case "org.vibeshape.document.renamed":
      return false
    default:
      return event.revision > 1
  }
}

async function journalKeepsName(
  database: VibeShapeDatabase,
  expected: ProjectNameHead,
  legacyRevision: number,
  signal?: AbortSignal,
) {
  const { id, name, revision } = expected
  for (let last = revision; last >= 1; ) {
    if (signal?.aborted) return false
    const legacy = last <= legacyRevision
    const first = Math.max(legacy ? 1 : legacyRevision + 1, last - NAME_HISTORY_BATCH_SIZE + 1)
    const keys: [string, number][] = Array.from({ length: last - first + 1 }, (_, i) => [
      id,
      first + i,
    ])
    const records = await (legacy ? database.events : database.eventsV1).bulkGet(keys)
    const events = await Promise.all(records.map(legacy ? validLegacyEvent : validAuthorityEvent))
    if (
      !events.every((event, i) => event?.revision === first + i && keepsOriginalName(event, name))
    )
      return false
    last = first - 1
  }
  return true
}

/** Reads only the title's event provenance. An incomplete history cannot prove eligibility. */
export async function hasUntouchedProjectName(
  database: VibeShapeDatabase,
  expected: ProjectNameHead,
  sessionId: SessionId,
  verified: WeakMap<ProjectNameHead, string>,
  signal?: AbortSignal,
): Promise<boolean> {
  if (expected.revision < 1) return false
  try {
    const head = await readNameHead(database, expected, sessionId)
    if (!head || signal?.aborted) return false
    // Reuse the immutable snapshot's journal proof, but always check the current head and writer.
    if (verified.get(expected) === head.updatedAt) return true
    if (!(await journalKeepsName(database, expected, head.legacyRevision, signal))) return false
    const current = await readNameHead(database, expected, sessionId)
    if (
      !current ||
      current.updatedAt !== head.updatedAt ||
      current.legacyRevision !== head.legacyRevision
    )
      return false
    verified.set(expected, head.updatedAt)
    return true
  } catch {
    return false
  }
}
