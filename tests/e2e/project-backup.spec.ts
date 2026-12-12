import { resolve } from "node:path"
import { expect, test } from "@playwright/test"

const root = resolve(import.meta.dirname, "../..")

test("native backup worker reads a persisted revision without blocking the page or changing authority", async ({
  page,
}) => {
  await page.route("**/backup-evidence.html", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: "<!doctype html><title>Backup evidence</title>",
    }),
  )
  await page.goto("/backup-evidence.html")
  const report = await page.evaluate(async (root) => {
    const persistence: typeof import("../../packages/persistence/src/database") &
      typeof import("../../packages/persistence/src/versioned-repository") = await import(
      `/@fs${root}/packages/persistence/src/index.ts`
    )
    const fixtureModule: typeof import("../../scripts/authority-persistence-fixture") =
      await import(`/@fs${root}/scripts/authority-persistence-fixture.ts`)
    const client: typeof import("../../apps/web/src/document/project-backup-client") = await import(
      `/@fs${root}/apps/web/src/document/project-backup-client.ts`
    )
    const formats: typeof import("../../packages/formats/src/vshape") = await import(
      `/@fs${root}/packages/formats/src/vshape.ts`
    )
    const database = new persistence.VibeShapeDatabase(`backup-worker-${crypto.randomUUID()}`)
    try {
      const { created, added, upgraded, renamed } = fixtureModule.authorityFixture()
      const portable = {
        snapshot: renamed.snapshot,
        seed: null,
        legacyEvents: [],
        versionedEvents: [created.event, added.event, upgraded.event, renamed.event],
        historyMode: "complete",
        promotionRevision: 0,
        upgradeRevision: upgraded.snapshot.revision,
        migrationDiagnostic: null,
        unavailableRecords: [],
      }
      const repository = new persistence.VersionedLocalDocumentRepository(database)
      const stored = await repository.copyPortableProjectV3({
        ...portable,
        copiedAt: fixtureModule.authorityTimestamp,
      })
      if (!stored.ok) throw new Error(stored.diagnostic.message)
      const headBefore = await database.projectsV1.get(renamed.snapshot.id)
      let ticks = 0
      const stages: string[] = []
      const timer = setInterval(() => ticks++, 0)
      let backup: Awaited<ReturnType<typeof client.exportProjectBackup>>
      try {
        backup = await client.exportProjectBackup(
          {
            databaseName: database.name,
            documentId: renamed.snapshot.id,
            revision: renamed.snapshot.revision,
          },
          undefined,
          (stage) => stages.push(stage),
        )
      } finally {
        clearInterval(timer)
      }
      if (!backup.ok) throw new Error(backup.diagnostic.message)
      const decoded = await formats.readVShapeV3(backup.file)
      if (!decoded.ok) throw new Error(decoded.diagnostic.message)
      const stale = await client.exportProjectBackup({
        databaseName: database.name,
        documentId: renamed.snapshot.id,
        revision: renamed.snapshot.revision - 1,
      })
      const request = {
        databaseName: database.name,
        documentId: renamed.snapshot.id,
        revision: renamed.snapshot.revision,
      }
      const key: [typeof request.documentId, number] = [request.documentId, request.revision]
      const badChecksum = "0".repeat(64)
      await database.snapshotsV1.update(key, { checksum: badChecksum })
      const recovered = await client.exportProjectBackup(request)
      if (!recovered.ok) throw new Error(recovered.diagnostic.message)
      const replayed = await formats.readVShapeV3(recovered.file)
      if (!replayed.ok) throw new Error(replayed.diagnostic.message)
      const untouched = (await database.snapshotsV1.get(key))?.checksum === badChecksum
      await database.eventsV1.update(key, { checksum: badChecksum })
      const damaged = await client.exportProjectBackup(request)
      return {
        ticks,
        stages,
        snapshot: decoded.value.snapshot,
        expectedSnapshot: renamed.snapshot,
        events: decoded.value.versionedEvents,
        expectedEvents: portable.versionedEvents,
        historyMode: decoded.value.manifest.historyMode,
        stale,
        recoveredSnapshot: replayed.value.snapshot,
        recoveredEvents: replayed.value.versionedEvents,
        recoveredMode: replayed.value.manifest.historyMode,
        untouched,
        damaged,
        headUnchanged:
          JSON.stringify(await database.projectsV1.get(renamed.snapshot.id)) ===
          JSON.stringify(headBefore),
      }
    } finally {
      await database.delete()
    }
  }, root)
  expect(report.ticks).toBeGreaterThan(0)
  expect(report.stages).toEqual(["reading-project", "building-archive"])
  expect(report.snapshot).toEqual(report.expectedSnapshot)
  expect(report.events).toEqual(report.expectedEvents)
  expect(report.historyMode).toBe("complete")
  expect(report.stale).toMatchObject({
    ok: false,
    diagnostic: { code: "project-action-blocked" },
  })
  expect(report.recoveredSnapshot).toEqual(report.expectedSnapshot)
  expect(report.recoveredEvents).toEqual(report.expectedEvents)
  expect(report.recoveredMode).toBe("complete")
  expect(report.untouched).toBe(true)
  expect(report.damaged).toMatchObject({ ok: false, diagnostic: { code: "corrupt-history" } })
  expect(report.headUnchanged).toBe(true)
})
