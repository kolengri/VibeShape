import { createMcpTestClient } from "../../apps/mcp-server/test/client"
import { localToolOutputs } from "../../packages/automation-api/src/local-tools"
import { modelEdgeViewSchema } from "../../packages/automation-api/src/queries"
import {
  sketchConstraintIdSchema,
  sketchEntityIdSchema,
  sketchIdSchema,
} from "../../packages/domain/src/identifiers"
import { createRectangleSketch } from "../../packages/domain/src/rectangle-sketch"
import { createLengthQuantity, createScalarQuantity } from "../../packages/domain/src/units"
import { DEFAULT_IMPORT_LIMITS } from "../../packages/formats/src/import"
import { transformPoint } from "../../packages/formats/src/import/affine"
import { parseThreeMfGeometry } from "../../packages/formats/src/import/three-mf"
import { enableLocalAi, expectLocalAiReconnected } from "./application-menu-support"
import { expect, test } from "./fixtures"
import {
  createPlateDraft,
  inspectStl,
  inspectThreeMf,
  plateIds,
  positiveRectangleProfile,
  printingCommand,
  printingSuccess,
  reviewPrintingCommit,
  saveModelExport,
} from "./printing-journey-helpers"

const id = (n: number) => `0195b5ac-c360-7a2c-8c33-${String(n).padStart(12, "0")}`
const cut = id(1),
  bevel = id(2),
  pattern = id(3)

function notch() {
  let entity = 100,
    constraint = 200
  const rectangle = createRectangleSketch({
    id: sketchIdSchema.parse(id(4)),
    label: "Corner relief",
    plane: "xy",
    width: createLengthQuantity(80),
    height: createLengthQuantity(24),
    createEntityId: () => sketchEntityIdSchema.parse(id(entity++)),
    createConstraintId: () => sketchConstraintIdSchema.parse(id(constraint++)),
  })
  return positiveRectangleProfile({
    ...rectangle,
    entities: rectangle.entities.map((point) =>
      point.type === "point" ? { ...point, x: point.x + 20, y: point.y + 20 } : point,
    ),
  })
}

// Two 20 mm legs, three surviving clearance holes and one 1 mm corner bevel.
const volume = (width: number) => (20 * width + 20 * 20 - 3 * Math.PI * 2.2 ** 2 - 0.5) * 4

async function checkPrintedBracket(archive: Buffer) {
  const model = await parseThreeMfGeometry(archive, DEFAULT_IMPORT_LIMITS)
  if (model.kind !== "triangle-mesh" || !model.nodes[0])
    throw new Error("Missing printable bracket mesh.")
  expect(model.nodes).toHaveLength(1)
  // The selected corner stays beveled after regeneration, even though a different
  // vertical corner would give exactly the same volume and overall dimensions.
  const node = model.nodes[0]
  const mesh = model.meshes.find((candidate) => candidate.id === node.meshId)
  if (!mesh) throw new Error("Missing mesh for the printed bracket instance.")
  const vertices = mesh.vertices.map((point) => transformPoint(node.transform, point))
  for (const [axis, lower] of [100, 0, 0].entries()) {
    const values = vertices.map((point) => point[axis] ?? Number.NaN)
    expect(Math.min(...values)).toBeCloseTo(lower, 6)
    expect(Math.max(...values)).toBeCloseTo([190, 40, 4][axis] ?? 0, 6)
  }
  expect(Math.min(...vertices.map(([x, y]) => x + y))).toBeCloseTo(101, 6)
  for (const [x, y] of [
    [100, 1],
    [101, 0],
  ] as const) {
    for (const z of [0, 4])
      expect(vertices.some(([a, b, c]) => Math.hypot(x - a, y - b, z - c) < 1e-6)).toBe(true)
  }
}

test("regenerates a drilled L bracket and exports just the second patterned part through MCP", async ({
  page,
}, testInfo) => {
  test.setTimeout(300_000)
  const local = await createMcpTestClient(45130 + testInfo.parallelIndex)
  const call = async (name: string, args: Record<string, unknown>) =>
    (await local.callTool({ name, arguments: args })).structuredContent?.result
  const info = async () =>
    printingSuccess(localToolOutputs.model_info.parse(await call("model_info", {})))
  const draftAt = async (baseRevision: number) =>
    printingSuccess(
      localToolOutputs.create_draft.parse(await call("create_draft", { baseRevision })),
    )
  const check = async (width: number, after: number) => {
    await expect
      .poll(
        async () => {
          const current = await info()
          const part = current.measurements?.data.features.find((f) => f.featureId === bevel)
          return current.summary.revision > after && part?.status === "succeeded"
            ? part.shape.volume
            : null
        },
        { timeout: 30000 },
      )
      .toBeCloseTo(volume(width), 6)
    return (await info()).summary.revision
  }
  try {
    await page.goto(local.origin)
    await enableLocalAi(page)
    const { draft, revision } = await createPlateDraft(call, (await info()).summary.revision)
    const { draftId } = draft
    const { outline, profile } = notch()
    const sketch = printingSuccess(
      localToolOutputs.create_sketch.parse(
        await call("create_sketch", {
          draftId,
          baseRevision: revision,
          commandId: printingCommand(600),
          sketch: outline,
        }),
      ),
    )
    const relieved = printingSuccess(
      localToolOutputs.create_extrude.parse(
        await call("create_extrude", {
          draftId,
          baseRevision: sketch.revision,
          commandId: printingCommand(601),
          featureId: cut,
          label: "Cut bracket",
          dependencies: [plateIds.holes],
          references: [],
          suppressed: false,
          parameters: {
            profile,
            distance: createLengthQuantity(6),
            symmetric: false,
            operation: "remove",
          },
        }),
      ),
    )
    const query = printingSuccess(
      localToolOutputs.draft_edges.parse(
        await call("draft_edges", {
          draftId,
          revision: relieved.revision,
          featureId: cut,
          limit: 64,
        }),
      ),
    )
    const candidates = modelEdgeViewSchema
      .parse(query.view)
      .data.edges.filter(({ reference, resolution }) => {
        const [x, y, z] = reference.signature.centroid
        return resolution === "resolved" && Math.hypot(x, y, z - 2) < 1e-6
      })
    expect(candidates).toHaveLength(1)
    const edge = candidates[0]?.reference
    if (!edge) throw new Error("Missing bracket corner.")
    const treatment = { draftId, featureId: bevel, targetFeatureId: cut, distanceMm: 1 }
    const invalid = printingSuccess(
      localToolOutputs.create_chamfer.parse(
        await call("create_chamfer", {
          ...treatment,
          baseRevision: relieved.revision,
          commandId: printingCommand(602),
          edges: [
            {
              ...edge,
              semanticRole: "missing.bracket.corner",
              signature: { ...edge.signature, centroid: [999, 999, 999] },
            },
          ],
        }),
      ),
    )
    expect(await call("commit_draft", { draftId })).toMatchObject({
      ok: false,
      diagnostic: { code: "draft-geometry-invalid" },
    })
    expect((await info()).summary.revision).toBe(draft.revision)
    printingSuccess(
      localToolOutputs.update_chamfer.parse(
        await call("update_chamfer", {
          ...treatment,
          baseRevision: invalid.revision,
          commandId: printingCommand(605),
          edges: [edge],
        }),
      ),
    )
    const first = await reviewPrintingCommit(page, local, draftId)
    expect(await call("create_draft", { baseRevision: draft.revision })).toMatchObject({
      ok: false,
      diagnostic: { code: "stale-revision" },
    })
    await check(80, draft.revision)
    const edit = await draftAt(first.revision)
    printingSuccess(
      localToolOutputs.set_variable_expression.parse(
        await call("set_variable_expression", {
          draftId: edit.draftId,
          baseRevision: edit.revision,
          commandId: printingCommand(603),
          variableId: plateIds.width,
          expression: "90 mm",
        }),
      ),
    )
    const changed = await reviewPrintingCommit(page, local, edit.draftId)
    await check(90, first.revision)
    const toolbar = page.getByRole("toolbar", { name: "Model commands", exact: true })
    await toolbar.getByRole("button", { name: "Undo", exact: true }).click()
    const undone = await check(80, changed.revision)
    await toolbar.getByRole("button", { name: "Redo", exact: true }).click()
    const redone = await check(90, undone)
    const copies = await draftAt(redone)
    printingSuccess(
      localToolOutputs.create_body_pattern.parse(
        await call("create_body_pattern", {
          draftId: copies.draftId,
          baseRevision: copies.revision,
          commandId: printingCommand(604),
          featureId: pattern,
          label: "Bracket pair",
          dependencies: [bevel],
          references: [],
          suppressed: false,
          parameters: {
            kind: "linear",
            targetBody: { schemaVersion: 0, featureId: bevel, outputRole: "result" },
            axis: "X",
            count: createScalarQuantity(2),
            spacing: createLengthQuantity(100),
          },
        }),
      ),
    )
    const final = await reviewPrintingCommit(page, local, copies.draftId)
    await page.reload()
    await expectLocalAiReconnected(page)
    expect((await info()).summary.revision).toBe(final.revision)
    const parts = printingSuccess(
      localToolOutputs.model_parts.parse(await call("model_parts", { revision: final.revision })),
    ).parts.filter((p) => p.consumedBy === null)
    expect(parts).toHaveLength(2)
    for (const [index, x] of [0, 100].entries()) {
      const outputRole = `pattern.instance.${index}`
      const part = parts.find(
        (p) => p.body.featureId === pattern && p.body.outputRole === outputRole,
      )
      if (!part) throw new Error("Missing bracket instance.")
      const body = printingSuccess(
        localToolOutputs.model_body_measurements.parse(
          await call("model_body_measurements", {
            revision: final.revision,
            featureId: pattern,
            outputRole,
          }),
        ),
      ).data.bodies[0]
      if (!body) throw new Error("Missing bracket measurements.")
      expect(body.shape).toMatchObject({ valid: true, solidCount: 1 })
      expect(body.shape.volume).toBeCloseTo(volume(90), 6)
      const min = [x, 0, 0] as const,
        max = [x + 90, 40, 4] as const
      for (const [axis, value] of min.entries()) {
        expect(body.shape.bounds.min[axis]).toBeCloseTo(value, 5)
        expect(body.shape.bounds.max[axis]).toBeCloseTo(max[axis] ?? 0, 5)
      }
      if (index === 1) {
        const save = (format: "step" | "stl" | "3mf") =>
          saveModelExport(
            local,
            testInfo.outputPath(`bracket.${format}`),
            final.revision,
            format,
            part.id,
          )
        inspectStl(await save("stl"), volume(90), min, max)
        const archive = await save("3mf")
        inspectThreeMf(archive)
        await checkPrintedBracket(archive)
        expect((await save("step")).toString("utf8").match(/CYLINDRICAL_SURFACE/g)).toHaveLength(3)
      }
    }
  } finally {
    await local.close()
  }
})
