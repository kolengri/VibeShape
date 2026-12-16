import { expect, test } from "bun:test"
import { applyDocumentV6MetadataCommand } from "@vibeshape/domain/document-v6-commands"
import { repairActor, repairId, repairIssuedAt } from "../../domain/src/history-repair.test-fixture"
import { partAppearanceJournalFixture } from "../../domain/src/part-appearance.test-fixture"
import { readVShapeV7, writeVShapeV7 } from "./vshape"

test("native V7 retains print layouts and rejects a layout changed outside its journal", async () => {
  const { payload } = partAppearanceJournalFixture()
  const before = payload.snapshot
  const parts = [{ partId: repairId(101), x: 15, y: -5, rotationX: 0, rotationY: 0, rotationZ: 90 }]
  const bed = { width: 140, depth: 150, height: 100, margin: 3 }
  const plates = [
    { id: repairId(301), name: "Assembly", bed, parts },
    { id: repairId(302), name: "Spare", bed, parts: [] },
  ]
  const saved = applyDocumentV6MetadataCommand(before, {
    kind: "org.vibeshape.document.metadata-command",
    schemaVersion: 6,
    commandId: repairId(303),
    documentId: before.id,
    baseRevision: before.revision,
    issuedAt: repairIssuedAt,
    actor: repairActor,
    payload: { kind: "print-plates.replace", plates },
  })
  if (!saved.ok) throw new Error(saved.diagnostic.message)
  const input = {
    ...payload,
    snapshot: saved.snapshot,
    versionedEvents: [...payload.versionedEvents, saved.event],
    exportedAt: repairIssuedAt,
    createdBy: { application: "VibeShape", version: "test", build: null },
    engine: null,
  }
  const bytes = await writeVShapeV7(input)
  if (!bytes.ok) throw new Error(bytes.diagnostic.message)
  const read = await readVShapeV7(bytes.value)
  expect(read).toMatchObject({ ok: true, value: { snapshot: { printPlates: plates } } })
  expect(
    await writeVShapeV7({
      ...input,
      snapshot: { ...saved.snapshot, printPlates: [] },
    }),
  ).toMatchObject({ ok: false, diagnostic: { code: "history-mismatch" } })
})
