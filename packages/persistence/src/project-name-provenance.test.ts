import { expect, it, mock } from "bun:test"
import {
  type DocumentAuthorityEvent,
  documentAuthorityEventSchema,
  documentIdSchema,
  sessionIdSchema,
} from "@vibeshape/domain"
import { storeAuthorityEvent } from "./authority-records"
import type { VibeShapeDatabase } from "./database"
import { VersionedLocalDocumentRepository } from "./versioned-repository"

const id = documentIdSchema.parse("0195b5ac-b250-7a2c-8c33-000000000001")
const ownerId = sessionIdSchema.parse("0195b5ac-b250-7a2c-8c33-000000000002")
const anotherOwnerId = sessionIdSchema.parse("0195b5ac-b250-7a2c-8c33-000000000003")
const defaultName = "Untitled project"
const at = "2026-10-22T00:00:00Z"

function event(
  revision: number,
  data: Record<string, unknown>,
  schemaVersion = 1,
): DocumentAuthorityEvent {
  return documentAuthorityEventSchema.parse({
    schemaVersion,
    commandId: `0195b5ac-b250-7a2c-8c33-0000000001${revision.toString().padStart(2, "0")}`,
    documentId: id,
    baseRevision: revision - 1,
    revision,
    issuedAt: at,
    actor: { type: "user", userId: null },
    transactionId: null,
    ...data,
  })
}

const created = event(1, { type: "org.vibeshape.document.created", name: defaultName })
const upgraded = (revision: number) =>
  event(revision, { type: "org.vibeshape.document.upgraded-v2", partEffects: [] }, 2)
const renamed = (revision: number, previousName: string, name: string) =>
  event(revision, { type: "org.vibeshape.document.renamed", previousName, name })
const authored = (modelEvent: DocumentAuthorityEvent) =>
  event(
    modelEvent.revision,
    { type: "org.vibeshape.document.model-changed", modelEvent, partEffects: [] },
    2,
  )

async function fixture(events: readonly DocumentAuthorityEvent[], legacyRevision = 0) {
  const revision = events.length
  const head = {
    documentId: id,
    headRevision: revision,
    latestSnapshotRevision: revision,
    cleanCloseRevision: null,
    name: defaultName,
    createdAt: at,
    updatedAt: at,
    lastExternalBackupAt: null,
  }
  const projectsV1 = mock(async () => ({
    ...head,
    schemaVersion: 2,
    upgradeRevision: legacyRevision ? legacyRevision + 1 : 2,
    migrationProvenance: "current",
    migrationDiagnostic: null,
    unavailableRecords: [],
  }))
  const records = await Promise.all(events.map((value) => storeAuthorityEvent(value, at)))
  const lease = {
    schemaVersion: 0,
    documentId: id,
    ownerId,
    epoch: 1,
    expiresAt: Date.now() + 60_000,
  }
  const leases = mock(async () => lease)
  const database = {
    projectsV1: { get: projectsV1 },
    projects: {
      get: async () =>
        legacyRevision
          ? {
              ...head,
              schemaVersion: 0,
              headRevision: legacyRevision,
              latestSnapshotRevision: legacyRevision,
            }
          : undefined,
    },
    leases: { get: leases },
    events: {
      bulkGet: async (keys: [string, number][]) =>
        keys.map(([, index]) => ({ ...records[index - 1], schemaVersion: 0 })),
    },
    eventsV1: { bulkGet: async (keys: [string, number][]) => keys.map(([, i]) => records[i - 1]) },
    transaction: async (_mode: string, _tables: unknown, run: () => Promise<unknown>) => run(),
  } as unknown as VibeShapeDatabase
  const repository = new VersionedLocalDocumentRepository(database)
  const expected = { id, revision, name: defaultName, createdAt: at }
  return {
    check: () => repository.hasUntouchedProjectName(expected, ownerId),
    lease,
    leases,
    head,
    projectsV1,
    records,
  }
}

it.each([0, 1])(
  "accepts an untouched project with %i legacy events and later edits",
  async (legacy) => {
    const unitsChanged = event(3, {
      type: "org.vibeshape.document.display-units-changed",
      previousDisplayUnits: { length: "mm", angle: "deg" },
      displayUnits: { length: "in", angle: "deg" },
    })
    const project = await fixture([created, upgraded(2), authored(unitsChanged)], legacy)
    expect(await project.check()).toBe(true)
  },
)

it.each(["rename", "undo", "legacy"] as const)(
  "rejects a project returned to the default title by %s",
  async (source) => {
    const changed = renamed(3, defaultName, "Bracket")
    const reverted = renamed(4, "Bracket", defaultName)
    const project =
      source === "legacy"
        ? await fixture(
            [
              created,
              renamed(2, defaultName, "Bracket"),
              renamed(3, "Bracket", defaultName),
              upgraded(4),
            ],
            3,
          )
        : await fixture([
            created,
            upgraded(2),
            authored(changed),
            source === "undo"
              ? event(
                  4,
                  { type: "org.vibeshape.document.restored", direction: "undo", targetRevision: 2 },
                  2,
                )
              : authored(reverted),
          ])
    expect(await project.check()).toBe(false)
  },
)

it("rejects unavailable title history even when the head still has the default name", async () => {
  const project = await fixture([created, upgraded(2)])
  const [creation] = project.records
  if (!creation) throw new Error("Expected a creation record.")
  project.records[0] = { ...creation, checksum: "0".repeat(64) }
  expect(await project.check()).toBe(false)
  project.records[0] = creation
  project.records.pop()
  expect(await project.check()).toBe(false)
})

it("rechecks the current writer and head even after verifying the journal", async () => {
  const project = await fixture([created, upgraded(2)])
  expect(await project.check()).toBe(true)
  project.leases.mockResolvedValueOnce({ ...project.lease, ownerId: anotherOwnerId })
  expect(await project.check()).toBe(false)
  project.leases.mockResolvedValue({ ...project.lease, expiresAt: Date.now() - 1 })
  expect(await project.check()).toBe(true)
  project.head.headRevision = 3
  expect(await project.check()).toBe(false)
})

it("rejects a head that advances during the first journal read", async () => {
  const project = await fixture([created, upgraded(2)])
  project.projectsV1.mockResolvedValueOnce(await project.projectsV1())
  project.head.headRevision = 3
  expect(await project.check()).toBe(false)
})
