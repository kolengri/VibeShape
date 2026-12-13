import type { Page } from "@playwright/test"
import { createMcpTestClient } from "../../apps/mcp-server/test/client"
import { localToolOutputs } from "../../packages/automation-api/src/local-tools"
import {
  commandIdSchema,
  featureIdSchema,
  sketchConstraintIdSchema,
  sketchEntityIdSchema,
  sketchIdSchema,
} from "../../packages/domain/src/identifiers"
import {
  createRectangleSketch,
  rectangleSketchProfileSelector,
} from "../../packages/domain/src/rectangle-sketch"
import { sketchRecordSchema } from "../../packages/domain/src/sketch"
import { createAngleQuantity, createLengthQuantity } from "../../packages/domain/src/units"
import { enableLocalAi, expectLocalAiReconnected } from "./application-menu-support"
import { expect, test } from "./fixtures"
import {
  positiveRectangleProfile,
  reviewPrintingCommit,
  saveModelExport,
} from "./printing-journey-helpers"

const id = (n: number) => `0195b5ac-b250-7a2c-8c33-${String(n).padStart(12, "0")}`
const command = (n: number) => commandIdSchema.parse(id(n))

function success<Value>(
  result: { ok: true; value: Value } | { ok: false; diagnostic: { message?: string } },
): Value {
  if (!result.ok) throw new Error(result.diagnostic.message ?? "Local MCP operation failed.")
  return result.value
}

function rectangleSketch(sketchId: string, width: number, height: number, label: string) {
  return createRectangleSketch({
    id: sketchIdSchema.parse(sketchId),
    label,
    plane: "xy",
    width: createLengthQuantity(width),
    height: createLengthQuantity(height),
    createEntityId: (() => {
      let next = 1
      return () => sketchEntityIdSchema.parse(id(100 + next++))
    })(),
    createConstraintId: (() => {
      let next = 1
      return () => sketchConstraintIdSchema.parse(id(200 + next++))
    })(),
  })
}

function changedWidth(sketch: ReturnType<typeof rectangleSketch>, width: number) {
  return sketchRecordSchema.parse({
    ...sketch,
    constraints: sketch.constraints.map((constraint) =>
      constraint.type === "horizontal-distance"
        ? { ...constraint, value: createLengthQuantity(width) }
        : constraint,
    ),
  })
}

function featureVolume(
  value: {
    measurements: {
      data: {
        features: readonly { featureId: string; status: string; shape?: { volume: number } }[]
      }
    } | null
  },
  featureId: string,
) {
  if (!value.measurements) throw new Error("Exact model measurements are unavailable.")
  const entry = value.measurements.data.features.find(
    (candidate) => candidate.featureId === featureId,
  )
  if (entry?.status !== "succeeded" || !entry.shape)
    throw new Error(`No exact volume for ${featureId}.`)
  return entry.shape.volume
}

async function applyCommit(
  page: Page,
  committing: ReturnType<Awaited<ReturnType<typeof createMcpTestClient>>["callTool"]>,
) {
  const review = page.getByRole("region", { name: "Review AI changes", exact: true })
  await expect(review).toBeVisible({ timeout: 30_000 })
  await review.getByRole("button", { name: "Apply", exact: true }).click()
  return (await committing).structuredContent?.result
}

test("creates and updates a sketch-backed extrusion through real local MCP and browser Apply", async ({
  page,
}, testInfo) => {
  test.setTimeout(240_000)
  const local = await createMcpTestClient(43600 + testInfo.parallelIndex)
  const call = async (name: string, args: Record<string, unknown>) =>
    (await local.callTool({ name, arguments: args })).structuredContent?.result
  try {
    await page.goto(local.origin)
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await enableLocalAi(page)
    const info = localToolOutputs.model_info.parse(await call("model_info", {}))
    const base = success(info).summary.revision
    const sketchId = sketchIdSchema.parse(id(1))
    const featureId = featureIdSchema.parse(id(2))
    const sketch = rectangleSketch(sketchId, 20, 10, "MCP sketch")
    const profile = rectangleSketchProfileSelector(sketch)
    if (!profile) throw new Error("The rectangle fixture must expose one profile.")
    const [firstBoundaryEntityId] = profile.outerBoundaryEntityIds
    if (!firstBoundaryEntityId) throw new Error("The rectangle profile boundary is empty.")
    const badProfile = {
      ...profile,
      outerBoundaryEntityIds: [firstBoundaryEntityId],
    }
    const draft = success(
      localToolOutputs.create_draft.parse(await call("create_draft", { baseRevision: base })),
    )
    let revision = draft.revision
    const createdSketch = success(
      localToolOutputs.create_sketch.parse(
        await call("create_sketch", {
          draftId: draft.draftId,
          baseRevision: revision,
          commandId: command(3),
          sketch,
        }),
      ),
    )
    revision = createdSketch.revision
    const createdFeature = success(
      localToolOutputs.create_extrude.parse(
        await call("create_extrude", {
          draftId: draft.draftId,
          baseRevision: revision,
          commandId: command(4),
          featureId,
          label: "MCP extrusion",
          dependencies: [],
          references: [],
          suppressed: false,
          parameters: {
            profile: badProfile,
            distance: createLengthQuantity(5),
            symmetric: false,
            operation: "new",
          },
        }),
      ),
    )
    revision = createdFeature.revision
    const invalidPreview = success(
      localToolOutputs.preview_draft.parse(await call("preview_draft", { draftId: draft.draftId })),
    )
    expect(invalidPreview.geometry.status).toBe("invalid")
    const repaired = success(
      localToolOutputs.update_extrude.parse(
        await call("update_extrude", {
          draftId: draft.draftId,
          baseRevision: createdFeature.revision,
          commandId: command(50),
          featureId,
          label: "MCP extrusion",
          dependencies: [],
          references: [],
          suppressed: false,
          parameters: {
            profile,
            distance: createLengthQuantity(5),
            symmetric: false,
            operation: "new",
          },
        }),
      ),
    )
    const preview = success(
      localToolOutputs.preview_draft.parse(await call("preview_draft", { draftId: draft.draftId })),
    )
    expect(repaired.revision).toBe(createdFeature.revision + 1)
    expect(preview.geometry.status).toBe("valid")
    expect(featureVolume(preview.geometry, featureId)).toBeCloseTo(1_000, 6)
    const committing = local.callTool({
      name: "commit_draft",
      arguments: { draftId: draft.draftId },
    })
    const commit = success(localToolOutputs.commit_draft.parse(await applyCommit(page, committing)))
    const afterCreate = success(localToolOutputs.model_info.parse(await call("model_info", {})))
    expect(afterCreate.summary.revision).toBe(commit.revision)
    expect(featureVolume(afterCreate, featureId)).toBeCloseTo(1_000, 6)

    const tree = success(
      localToolOutputs.model_tree.parse(
        await call("model_tree", { revision: commit.revision, cursor: null, limit: 20 }),
      ),
    )
    expect(tree.revision).toBe(commit.revision)
    expect(tree.data.items).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ kind: "sketch", id: sketchId }),
        expect.objectContaining({ kind: "feature", id: featureId }),
      ]),
    )
    const entity = success(
      localToolOutputs.model_entity.parse(
        await call("model_entity", {
          revision: commit.revision,
          entity: { kind: "feature", id: featureId },
        }),
      ),
    )
    expect(entity.revision).toBe(commit.revision)
    expect(entity.data.entityKind).toBe("feature")
    if (entity.data.entityKind !== "feature")
      throw new Error("Expected a feature inspection record.")
    const sketchEntity = success(
      localToolOutputs.model_entity.parse(
        await call("model_entity", {
          revision: commit.revision,
          entity: { kind: "sketch", id: sketchId },
        }),
      ),
    )
    expect(sketchEntity.data.entityKind).toBe("sketch")
    if (sketchEntity.data.entityKind !== "sketch")
      throw new Error("Expected a sketch inspection record.")
    expect(sketchEntity.data.record.id).toBe(sketchId)
    expect(entity.data.record.id).toBe(featureId)
    expect(
      await call("model_tree", { revision: commit.revision - 1, cursor: null, limit: 20 }),
    ).toMatchObject({ ok: false, diagnostic: { code: "stale-query-revision" } })

    const nextDraft = success(
      localToolOutputs.create_draft.parse(
        await call("create_draft", { baseRevision: commit.revision }),
      ),
    )
    revision = nextDraft.revision
    const updatedSketch = changedWidth(sketchEntity.data.record, 30)
    const sketchUpdate = success(
      localToolOutputs.update_sketch.parse(
        await call("update_sketch", {
          draftId: nextDraft.draftId,
          baseRevision: revision,
          commandId: command(5),
          sketch: updatedSketch,
        }),
      ),
    )
    revision = sketchUpdate.revision
    const updatedProfile = rectangleSketchProfileSelector(updatedSketch)
    if (!updatedProfile) throw new Error("The updated rectangle fixture must expose one profile.")
    const existingParameters = entity.data.record.parameters
    const featureUpdate = success(
      localToolOutputs.update_extrude.parse(
        await call("update_extrude", {
          draftId: nextDraft.draftId,
          baseRevision: revision,
          commandId: command(6),
          featureId,
          label: "MCP extrusion",
          dependencies: [],
          references: [],
          suppressed: false,
          parameters: {
            ...existingParameters,
            profile: updatedProfile,
            distance: createLengthQuantity(7),
            symmetric: false,
            operation: "new",
          },
        }),
      ),
    )
    revision = featureUpdate.revision
    const updatedPreview = success(
      localToolOutputs.preview_draft.parse(
        await call("preview_draft", { draftId: nextDraft.draftId }),
      ),
    )
    expect(updatedPreview.geometry.status).toBe("valid")
    expect(featureVolume(updatedPreview.geometry, featureId)).toBeCloseTo(2_100, 6)
    const committingUpdate = local.callTool({
      name: "commit_draft",
      arguments: { draftId: nextDraft.draftId },
    })
    const updateCommit = success(
      localToolOutputs.commit_draft.parse(await applyCommit(page, committingUpdate)),
    )
    const afterUpdate = success(localToolOutputs.model_info.parse(await call("model_info", {})))
    expect(afterUpdate.summary.revision).toBe(updateCommit.revision)
    expect(featureVolume(afterUpdate, featureId)).toBeCloseTo(2_100, 6)
    await page
      .getByRole("toolbar", { name: "Model commands" })
      .getByRole("button", { name: "Undo", exact: true })
      .click()
    await expect
      .poll(
        async () => {
          const result = localToolOutputs.model_info.parse(await call("model_info", {}))
          return result.ok ? result.value.summary.revision : -1
        },
        { timeout: 30_000 },
      )
      .toBeGreaterThan(updateCommit.revision)
    await page.reload()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await expectLocalAiReconnected(page)
    await expect(page.getByRole("treeitem", { name: "MCP extrusion", exact: true })).toBeVisible()
    const afterUndo = success(localToolOutputs.model_info.parse(await call("model_info", {})))
    expect(featureVolume(afterUndo, featureId)).toBeCloseTo(1_000, 6)
  } finally {
    await local.close()
  }
})

test("creates and updates a full revolve through real local MCP", async ({ page }, testInfo) => {
  test.setTimeout(240_000)
  const local = await createMcpTestClient(43700 + testInfo.parallelIndex)
  const call = async (name: string, args: Record<string, unknown>) =>
    (await local.callTool({ name, arguments: args })).structuredContent?.result
  try {
    await page.goto(local.origin)
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible()
    await enableLocalAi(page)
    const base = success(localToolOutputs.model_info.parse(await call("model_info", {}))).summary
      .revision
    const sketchId = sketchIdSchema.parse(id(11))
    const featureId = featureIdSchema.parse(id(12))
    const sketch = rectangleSketch(sketchId, 10, 4, "MCP revolve sketch")
    const profile = rectangleSketchProfileSelector(sketch)
    if (!profile) throw new Error("The revolve fixture must expose one profile.")
    const draft = success(
      localToolOutputs.create_draft.parse(await call("create_draft", { baseRevision: base })),
    )
    let revision = draft.revision
    revision = success(
      localToolOutputs.create_sketch.parse(
        await call("create_sketch", {
          draftId: draft.draftId,
          baseRevision: revision,
          commandId: command(13),
          sketch,
        }),
      ),
    ).revision
    revision = success(
      localToolOutputs.create_revolve.parse(
        await call("create_revolve", {
          draftId: draft.draftId,
          baseRevision: revision,
          commandId: command(14),
          featureId,
          label: "MCP revolve",
          dependencies: [],
          references: [],
          suppressed: false,
          parameters: {
            profile,
            axis: { kind: "origin-axis", axis: "y" },
            angle: createAngleQuantity(360, "deg"),
            operation: "new",
          },
        }),
      ),
    ).revision
    const preview = success(
      localToolOutputs.preview_draft.parse(await call("preview_draft", { draftId: draft.draftId })),
    )
    expect(preview.geometry.status).toBe("valid")
    expect(featureVolume(preview.geometry, featureId)).toBeCloseTo(400 * Math.PI, 6)
    const committing = local.callTool({
      name: "commit_draft",
      arguments: { draftId: draft.draftId },
    })
    const commit = success(localToolOutputs.commit_draft.parse(await applyCommit(page, committing)))
    const after = success(localToolOutputs.model_info.parse(await call("model_info", {})))
    expect(after.summary.revision).toBe(commit.revision)
    expect(featureVolume(after, featureId)).toBeCloseTo(400 * Math.PI, 6)

    const nextDraft = success(
      localToolOutputs.create_draft.parse(
        await call("create_draft", { baseRevision: commit.revision }),
      ),
    )
    const updated = success(
      localToolOutputs.update_revolve.parse(
        await call("update_revolve", {
          draftId: nextDraft.draftId,
          baseRevision: nextDraft.revision,
          commandId: command(15),
          featureId,
          label: "MCP revolve",
          dependencies: [],
          references: [],
          suppressed: false,
          parameters: {
            profile,
            axis: { kind: "origin-axis", axis: "y" },
            angle: createAngleQuantity(180, "deg"),
            operation: "new",
          },
        }),
      ),
    )
    const updatedPreview = success(
      localToolOutputs.preview_draft.parse(
        await call("preview_draft", { draftId: nextDraft.draftId }),
      ),
    )
    expect(updated.revision).toBe(nextDraft.revision + 1)
    expect(updatedPreview.geometry.status).toBe("valid")
    expect(featureVolume(updatedPreview.geometry, featureId)).toBeCloseTo(200 * Math.PI, 6)
    const committingUpdate = local.callTool({
      name: "commit_draft",
      arguments: { draftId: nextDraft.draftId },
    })
    const updateCommit = success(
      localToolOutputs.commit_draft.parse(await applyCommit(page, committingUpdate)),
    )
    const afterUpdate = success(localToolOutputs.model_info.parse(await call("model_info", {})))
    expect(afterUpdate.summary.revision).toBe(updateCommit.revision)
    expect(featureVolume(afterUpdate, featureId)).toBeCloseTo(200 * Math.PI, 6)
  } finally {
    await local.close()
  }
})

test("preserves a manual first depth when MCP changes the independent second depth", async ({
  page,
}, info) => {
  test.setTimeout(240_000)
  const entry = process.env.VIBESHAPE_TEST_MCP_ENTRY
  const local = await createMcpTestClient(
    44740 + info.parallelIndex,
    entry ? { command: "bun", args: [entry] } : undefined,
  )
  const call = async (name: string, args: Record<string, unknown>) =>
    (await local.callTool({ name, arguments: args })).structuredContent?.result
  try {
    await page.goto(local.origin)
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible({
      timeout: 30_000,
    })
    await enableLocalAi(page)
    const initial = success(localToolOutputs.model_info.parse(await call("model_info", {})))
    const draft = success(
      localToolOutputs.create_draft.parse(
        await call("create_draft", { baseRevision: initial.summary.revision }),
      ),
    )
    const sketch = rectangleSketch(id(501), 20, 10, "Extent sketch")
    const profile = rectangleSketchProfileSelector(sketch)
    if (!profile) throw new Error("Missing rectangle profile")
    const addedSketch = success(
      localToolOutputs.create_sketch.parse(
        await call("create_sketch", {
          draftId: draft.draftId,
          baseRevision: draft.revision,
          commandId: command(503),
          sketch,
        }),
      ),
    )
    const parameters = {
      profiles: { schemaVersion: 0, profiles: [profile] },
      distance: createLengthQuantity(10),
      secondDistance: createLengthQuantity(3),
      symmetric: false,
      reversed: true,
      operation: "new",
    }
    success(
      localToolOutputs.create_extrude.parse(
        await call("create_extrude", {
          draftId: draft.draftId,
          baseRevision: addedSketch.revision,
          commandId: command(504),
          featureId: id(502),
          label: "Independent extents",
          dependencies: [],
          references: [],
          suppressed: false,
          parameters,
        }),
      ),
    )
    const preview = success(
      localToolOutputs.preview_draft.parse(await call("preview_draft", { draftId: draft.draftId })),
    )
    expect(preview.geometry.status).toBe("valid")
    expect(featureVolume(preview.geometry, id(502))).toBeCloseTo(2600, 5)
    success(
      localToolOutputs.commit_draft.parse(
        await applyCommit(
          page,
          local.callTool({ name: "commit_draft", arguments: { draftId: draft.draftId } }),
        ),
      ),
    )
    await page.getByRole("treeitem", { name: "Independent extents", exact: true }).click()
    const form = page.getByRole("form", { name: "Edit extrusion", exact: true })
    await expect(form.getByRole("combobox", { name: "Second distance", exact: true })).toHaveValue(
      "3 mm",
    )
    await form.getByRole("combobox", { name: "Distance", exact: true }).fill("13 mm")
    await form.getByRole("button", { name: "Update extrusion", exact: true }).click()
    await expect(form).toHaveCount(0, { timeout: 30_000 })
    const manual = success(localToolOutputs.model_info.parse(await call("model_info", {})))
    expect(featureVolume(manual, id(502))).toBeCloseTo(3200, 5)
    const entity = success(
      localToolOutputs.model_entity.parse(
        await call("model_entity", {
          revision: manual.summary.revision,
          entity: { kind: "feature", id: id(502) },
        }),
      ),
    )
    const feature = entity.data
    if (feature.entityKind !== "feature") throw new Error("Expected the current extrusion feature")
    const next = success(
      localToolOutputs.create_draft.parse(
        await call("create_draft", { baseRevision: manual.summary.revision }),
      ),
    )
    success(
      localToolOutputs.update_extrude.parse(
        await call("update_extrude", {
          draftId: next.draftId,
          baseRevision: next.revision,
          commandId: command(505),
          featureId: id(502),
          label: "Independent extents",
          dependencies: [],
          references: [],
          suppressed: false,
          parameters: { ...feature.record.parameters, secondDistance: createLengthQuantity(7) },
        }),
      ),
    )
    success(
      localToolOutputs.commit_draft.parse(
        await applyCommit(
          page,
          local.callTool({ name: "commit_draft", arguments: { draftId: next.draftId } }),
        ),
      ),
    )
    const final = success(localToolOutputs.model_info.parse(await call("model_info", {})))
    expect(featureVolume(final, id(502))).toBeCloseTo(4000, 5)
    await page.reload()
    await expect(
      page
        .getByRole("status", { name: "Project save status", exact: true })
        .filter({ hasText: /^Saved$/ }),
    ).toBeVisible({
      timeout: 30_000,
    })
    await page.getByRole("treeitem", { name: "Independent extents", exact: true }).click()
    await expect(form.getByRole("combobox", { name: "Distance", exact: true })).toHaveValue("13 mm")
    await expect(form.getByRole("combobox", { name: "Second distance", exact: true })).toHaveValue(
      "7 mm",
    )
    await expect(
      form.getByRole("checkbox", { name: "Reverse first direction", exact: true }),
    ).toBeChecked()
  } finally {
    await local.close()
  }
})

test("regenerates a bored and chamfered bushing from a constrained radial section and exports the reopened solid", async ({
  page,
}, testInfo) => {
  test.setTimeout(240_000)
  const local = await createMcpTestClient(44890 + testInfo.parallelIndex)
  const call = async (name: string, args: Record<string, unknown>) =>
    (await local.callTool({ name, arguments: args })).structuredContent?.result
  const inspect = async () =>
    success(localToolOutputs.model_info.parse(await call("model_info", {})))
  const draftAt = async (baseRevision: number) =>
    success(localToolOutputs.create_draft.parse(await call("create_draft", { baseRevision })))
  const bore = 5
  const length = 12
  const bevel = 1
  const turn = featureIdSchema.parse(id(32))
  const finish = featureIdSchema.parse(id(33))
  const profileSketch = rectangleSketch(id(31), 5, length, "Bushing section")
  // The fixed lower corner is one bore radius from the Y axis. The width drives wall thickness.
  const { outline: sketch, profile } = positiveRectangleProfile({
    ...profileSketch,
    entities: profileSketch.entities.map((entity) =>
      entity.type === "point" ? { ...entity, x: entity.x + bore } : entity,
    ),
  })
  const checkGeometry = (model: Parameters<typeof featureVolume>[0], outer: number) => {
    const blank = Math.PI * length * (outer ** 2 - bore ** 2)
    // The inside and outside 45-degree chamfers cancel the cubic terms on each end.
    const removed = 2 * Math.PI * bevel ** 2 * (outer + bore)
    expect(featureVolume(model, finish)).toBeCloseTo(blank - removed, 6)
  }

  try {
    await page.goto(local.origin)
    await enableLocalAi(page)
    const draft = await draftAt((await inspect()).summary.revision)
    const section = success(
      localToolOutputs.create_sketch.parse(
        await call("create_sketch", {
          draftId: draft.draftId,
          baseRevision: draft.revision,
          commandId: command(34),
          sketch,
        }),
      ),
    )
    const revolved = success(
      localToolOutputs.create_revolve.parse(
        await call("create_revolve", {
          draftId: draft.draftId,
          baseRevision: section.revision,
          commandId: command(35),
          featureId: turn,
          label: "Turn bushing",
          dependencies: [],
          references: [],
          suppressed: false,
          parameters: {
            profile,
            axis: { kind: "origin-axis", axis: "y" },
            angle: createAngleQuantity(360, "deg"),
            operation: "new",
          },
        }),
      ),
    )
    const preview = async (draftId: string) =>
      success(localToolOutputs.preview_draft.parse(await call("preview_draft", { draftId })))
        .geometry
    expect(featureVolume(await preview(draft.draftId), turn)).toBeCloseTo(900 * Math.PI, 6)
    success(
      localToolOutputs.create_chamfer.parse(
        await call("create_chamfer", {
          draftId: draft.draftId,
          baseRevision: revolved.revision,
          commandId: command(36),
          featureId: finish,
          targetFeatureId: turn,
          distanceMm: bevel,
        }),
      ),
    )
    checkGeometry(await preview(draft.draftId), 10)
    const first = await reviewPrintingCommit(page, local, draft.draftId)
    const edit = await draftAt(first.revision)
    success(
      localToolOutputs.update_sketch.parse(
        await call("update_sketch", {
          draftId: edit.draftId,
          baseRevision: edit.revision,
          commandId: command(37),
          sketch: changedWidth(sketch, 7),
        }),
      ),
    )
    checkGeometry(await preview(edit.draftId), 12)
    const final = await reviewPrintingCommit(page, local, edit.draftId)
    await page.reload()
    await expectLocalAiReconnected(page)
    const reopened = await inspect()
    expect(reopened.summary.revision).toBe(final.revision)
    checkGeometry(reopened, 12)
    const result = reopened.measurements?.data.features.find(
      ({ featureId }) => featureId === finish,
    )
    if (result?.status !== "succeeded") throw new Error("Missing bushing measurements.")
    expect(result.shape).toMatchObject({ valid: true, solidCount: 1, faceCount: 8 })
    for (const [index, min] of [-12, 0, -12].entries()) {
      expect(result.shape.bounds.min[index]).toBeCloseTo(min, 5)
      expect(result.shape.bounds.max[index]).toBeCloseTo(12, 5)
    }
    const step = await saveModelExport(
      local,
      testInfo.outputPath("bushing.step"),
      final.revision,
      "step",
    )
    expect(step.toString("utf8").match(/CYLINDRICAL_SURFACE/g)).toHaveLength(2)
    expect(step.toString("utf8").match(/CONICAL_SURFACE/g)).toHaveLength(4)
  } finally {
    await local.close()
  }
})
