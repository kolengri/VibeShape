import { describe, expect, it } from "bun:test"
import { projectDocumentSnapshotV6ToV5 } from "./document-v6"
import { applyDocumentV6MetadataCommand, reduceDocumentV6Event } from "./document-v6-commands"
import {
  historyRepairJournalFixture,
  repairActor,
  repairId,
  repairIssuedAt,
} from "./history-repair.test-fixture"
import { positionPrintPlateMesh, printPlateBoundsFit, printPlatesSchema } from "./print-plates"

const bed = { width: 100, depth: 100, height: 50, margin: 5 }
const pose = { x: 20, y: -10, rotationX: 90, rotationY: 0, rotationZ: 90 }
const plate = {
  id: repairId(300),
  name: "Housing",
  bed,
  parts: [{ partId: repairId(101), ...pose }],
}

describe("saved print plates", () => {
  it("adopts and replays metadata while projecting the identical model", () => {
    const before = historyRepairJournalFixture().removed.snapshot
    const command = {
      schemaVersion: 6,
      kind: "org.vibeshape.document.metadata-command",
      commandId: repairId(301),
      documentId: before.id,
      baseRevision: before.revision,
      issuedAt: repairIssuedAt,
      actor: repairActor,
      payload: { kind: "print-plates.replace", plates: [plate] },
    }
    const result = applyDocumentV6MetadataCommand(before, command)
    if (!result.ok) throw new Error(result.diagnostic.message)
    expect(result.snapshot.printPlates).toEqual(printPlatesSchema.parse([plate]))
    expect(projectDocumentSnapshotV6ToV5(result.snapshot)).toEqual({
      ...before,
      revision: result.event.revision,
      updatedAt: result.event.issuedAt,
    })
    expect(reduceDocumentV6Event(before, result.event)).toEqual({
      ok: true,
      snapshot: result.snapshot,
    })
    expect(reduceDocumentV6Event(result.snapshot, result.event)).toMatchObject({
      ok: false,
      diagnostic: { code: "stale-revision" },
    })
    const restored = reduceDocumentV6Event(
      result.snapshot,
      {
        schemaVersion: 6,
        commandId: repairId(302),
        documentId: before.id,
        issuedAt: repairIssuedAt,
        actor: repairActor,
        transactionId: null,
        type: "org.vibeshape.document.restored",
        direction: "undo",
        baseRevision: result.snapshot.revision,
        revision: result.snapshot.revision + 1,
        targetRevision: before.revision,
      },
      before,
    )
    expect(restored).toMatchObject({ ok: true, snapshot: { schemaVersion: 6 } })
    if (restored.ok) expect(restored.snapshot.printPlates).toBeUndefined()
    expect(
      applyDocumentV6MetadataCommand(before, {
        ...command,
        payload: {
          ...command.payload,
          plates: [{ ...plate, parts: [{ ...pose, partId: repairId(999) }] }],
        },
      }),
    ).toMatchObject({ ok: false })
    expect(
      printPlatesSchema.safeParse([{ ...plate, parts: [...plate.parts, ...plate.parts] }]).success,
    ).toBe(false)
  })

  it("rotates in order, preserves the source and drops the export to the bed", () => {
    const points = [0, 0, 0, 4, 0, 0, 0, 8, 0, 0, 0, 2]
    const output: number[] = []
    const bounds = positionPrintPlateMesh(points, pose, output)
    expect(bounds.height).toBeCloseTo(8)
    expect(bounds.minX).toBeCloseTo(19)
    expect(bounds.maxX).toBeCloseTo(21)
    expect(bounds.minY).toBeCloseTo(-12)
    expect(bounds.maxY).toBeCloseTo(-8)
    expect(Math.min(...output.filter((_, index) => index % 3 === 2))).toBeCloseTo(0)
    expect(points).toEqual([0, 0, 0, 4, 0, 0, 0, 8, 0, 0, 0, 2])
    expect(printPlateBoundsFit(bounds, bed)).toBe(true)
    expect(printPlateBoundsFit(bounds, { ...bed, width: 40 })).toBe(false)
    expect(printPlateBoundsFit(bounds, { ...bed, height: 7 })).toBe(false)
    expect(
      positionPrintPlateMesh(output, { x: 20, y: -10, rotationX: 0, rotationY: 0, rotationZ: 0 }),
    ).toEqual(bounds)
  })
})
