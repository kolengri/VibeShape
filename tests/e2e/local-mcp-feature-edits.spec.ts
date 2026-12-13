import type { Page } from "@playwright/test"
import { createMcpTestClient } from "../../apps/mcp-server/test/client"
import { type LocalToolName, localToolOutputs } from "../../packages/automation-api/src/local-tools"
import { numericalJobReceiptSchema } from "../../packages/automation-api/src/numerical-jobs"
import {
  sketchConstraintIdSchema,
  sketchEntityIdSchema,
  sketchIdSchema,
} from "../../packages/domain/src/identifiers"
import {
  createRectangleSketch,
  rectangleSketchProfileSelector,
} from "../../packages/domain/src/rectangle-sketch"
import { sketchRecordSchema } from "../../packages/domain/src/sketch"
import {
  createAngleQuantity as angle,
  createLengthQuantity as mm,
  createScalarQuantity as scalar,
} from "../../packages/domain/src/units"
import { enableLocalAi } from "./application-menu-support"
import { test as base, expect } from "./fixtures"

const id = (n: number) => `0195b5ac-b411-7a2c-8c33-${String(n).padStart(12, "0")}`
const targetBody = { schemaVersion: 0, featureId: id(1), outputRole: "result" }
type Local = Awaited<ReturnType<typeof createMcpTestClient>>
type Args = Record<string, unknown>
type Value<Name extends LocalToolName> = Extract<
  ReturnType<(typeof localToolOutputs)[Name]["parse"]>,
  { ok: true }
>["value"]

async function createStock(page: Page, local: Local) {
  async function call<Name extends LocalToolName>(name: Name, args?: Args): Promise<Value<Name>>
  async function call(name: LocalToolName, args: Args = {}): Promise<unknown> {
    const response = await local.callTool({ name, arguments: args })
    const result = localToolOutputs[name].parse(response.structuredContent?.result)
    if (!result.ok) throw new Error(`${name} failed: ${result.diagnostic.message}`)
    return result.value
  }
  await page.goto(local.origin)
  await enableLocalAi(page)
  let cmd = 500
  const draft = async (baseRevision: number) => {
    const created = await call("create_draft", { baseRevision })
    const { draftId } = created
    let revision = created.revision
    const stage = async (name: string, args: Args) => {
      const response = await local.callTool({
        name,
        arguments: { draftId, baseRevision: revision, commandId: id(cmd++), ...args },
      })
      const result = localToolOutputs.create_draft.parse(response.structuredContent?.result)
      if (!result.ok) throw new Error(`${name} failed: ${result.diagnostic.message}`)
      expect(result.value.draftId).toBe(draftId)
      expect(result.value.revision).toBe(revision + 1)
      revision = result.value.revision
    }
    const preview = async () => {
      const result = await call("preview_draft", { draftId })
      expect(result.geometry.status, JSON.stringify(result.geometry.diagnostics)).toBe("valid")
    }
    return { draftId, stage, preview, discard: () => call("discard_draft", { draftId }) }
  }
  const currentRevision = async () => (await call("model_info")).summary.revision
  const seed = await draft(await currentRevision())
  await seed.stage("create_box", {
    featureId: id(1),
    label: "Stock",
    widthMm: 20,
    depthMm: 20,
    heightMm: 20,
  })
  const commit = call("commit_draft", { draftId: seed.draftId })
  await page
    .getByRole("region", { name: "Review AI changes", exact: true })
    .getByRole("button", { name: "Apply", exact: true })
    .click()
  const { revision } = await commit
  const topology = await call("model_body_topology", {
    revision,
    featureId: id(1),
    outputRole: "result",
    topologyKind: "face",
    limit: 100,
  })
  const faces = topology.data.topology.map((x) => x.reference)
  expect(faces).toHaveLength(6)
  const side = faces.find((f) => Math.abs(f.signature.centroid[0] - 10) < 0.001)
  const top = faces.find((f) => Math.abs(f.signature.centroid[2] - 20) < 0.001)
  if (!side || !top) throw new Error("Missing box side or top face.")
  return {
    revision,
    currentRevision,
    call,
    top,
    side,
    sourceContentHash: topology.contentHash,
    draft: () => draft(revision),
  }
}

const test = base.extend<{ stock: Awaited<ReturnType<typeof createStock>> }>({
  stock: async ({ page }, use, info) => {
    const local = await createMcpTestClient(48400 + info.parallelIndex)
    try {
      await use(await createStock(page, local))
    } finally {
      await local.close()
    }
  },
})
test.describe.configure({ timeout: 240_000 })

test("previews created and edited features and discards private revisions", async ({ stock }) => {
  const { top, side, sourceContentHash } = stock
  const features: [string, (step: number) => Args, boolean?][] = [
    [
      "scale",
      (i) => ({ targetBody, center: { kind: "bounding-box-center" }, factor: scalar(1 + i / 10) }),
    ],
    ["mirror", (i) => ({ targetBody, plane: i === 1 ? "XZ" : "YZ" })],
    ["split", (i) => ({ targetBody, plane: "XY", offset: mm(10 + i) })],
    [
      "body_pattern",
      (i) => ({ targetBody, kind: "linear", axis: "X", spacing: mm(30), count: scalar(i + 1) }),
    ],
    [
      "thicken",
      (i) => ({ targetBody, faces: [top], thickness: mm(i), operation: "new", side: "outward" }),
    ],
    ["press_pull", (i) => ({ targetBody, face: top, distance: mm(i), sourceContentHash })],
    [
      "face_draft",
      (i) => ({
        targetBody,
        faces: [side],
        angle: angle(i * 0.02),
        neutralPlane: { kind: "origin-plane", plane: "XY" },
        flip: true,
      }),
    ],
    [
      "fdm",
      (i) => ({
        targetBody,
        kind: "teardrop-hole",
        axis: "X",
        flatTop: true,
        origin: { x: mm(-10), y: mm(0), z: mm(10) },
        diameter: mm(4 + i),
        depth: mm(20),
        roofAngle: angle(Math.PI / 4),
      }),
    ],
    [
      "datum_point",
      (i) => ({ mode: "coordinates", position: { x: mm(i), y: mm(0), z: mm(0) } }),
      false,
    ],
    [
      "coil",
      (i) => ({
        axis: { kind: "origin-axis", axis: "Z" },
        handedness: "left",
        radius: mm(10),
        pitch: mm(5),
        extent: { kind: "turns", turns: scalar(i + 1) },
        startAngle: angle(0),
        section: { kind: "rectangular", width: mm(2), height: mm(1) },
        operation: "new",
        targetBody: null,
      }),
      false,
    ],
  ]
  let featureIndex = 10
  for (const [kind, parameters, usesBody = true] of features) {
    await test.step(kind, async () => {
      const feature = {
        featureId: id(featureIndex++),
        label: kind,
        suppressed: false,
        references: [],
        dependencies: usesBody ? [id(1)] : [],
      }
      const draft = await stock.draft()
      await draft.stage(`create_${kind}`, { ...feature, parameters: parameters(1) })
      await draft.preview()
      await draft.stage(`update_${kind}`, { ...feature, parameters: parameters(2) })
      await draft.preview()
      await draft.discard()
    })
  }
  expect(await stock.currentRevision()).toBe(stock.revision)
})

test("previews edited sweep profiles and loft sections on the exact stock face", async ({
  stock,
}) => {
  let entity = 210,
    constraint = 260
  const rectangle = (n: number, size: number) =>
    createRectangleSketch({
      id: sketchIdSchema.parse(id(n)),
      label: `Section ${n}`,
      plane: "xy",
      width: mm(size),
      height: mm(size),
      createEntityId: () => sketchEntityIdSchema.parse(id(entity++)),
      createConstraintId: () => sketchConstraintIdSchema.parse(id(constraint++)),
    })
  const lower = rectangle(200, 4)
  const { outputRole: _outputRole, ...remaining } = stock.top
  const upper = sketchRecordSchema.parse({
    ...rectangle(201, 6),
    support: { kind: "feature-face", reference: { ...remaining, schemaVersion: 0 } },
  })
  const path = {
    schemaVersion: 0,
    id: id(300),
    label: "Path",
    plane: "xz",
    entities: [
      { schemaVersion: 0, id: id(301), type: "point", x: 0, y: 0, construction: false },
      { schemaVersion: 0, id: id(302), type: "point", x: 0, y: 10, construction: false },
      {
        schemaVersion: 0,
        id: id(303),
        type: "line",
        startPointId: id(301),
        endPointId: id(302),
        construction: false,
      },
    ],
    constraints: [
      { schemaVersion: 0, id: id(304), type: "fixed", pointId: id(301) },
      { schemaVersion: 0, id: id(305), type: "fixed", pointId: id(302) },
    ],
  }
  const smaller = rectangle(202, 3)
  const profile = rectangleSketchProfileSelector(lower)
  const sections = [profile, rectangleSketchProfileSelector(upper)]
  for (const kind of ["sweep", "loft"]) {
    const draft = await stock.draft()
    await draft.stage("create_sketch", { sketch: lower })
    await draft.stage("create_sketch", { sketch: kind === "sweep" ? path : upper })
    if (kind === "sweep") await draft.stage("create_sketch", { sketch: smaller })
    const feature = {
      featureId: id(333),
      label: kind,
      suppressed: false,
      dependencies: kind === "sweep" ? [] : [id(1)],
      references: [],
    }
    const sweepPath = {
      schemaVersion: 0,
      sketchId: id(300),
      entityIds: [id(303)],
      startPointId: id(301),
    }
    await draft.stage(`create_${kind}`, {
      ...feature,
      parameters: kind === "sweep" ? { profile, path: sweepPath } : { sections, ruled: true },
    })
    await draft.preview()
    await draft.stage(`update_${kind}`, {
      ...feature,
      parameters:
        kind === "sweep"
          ? { profile: rectangleSketchProfileSelector(smaller), path: sweepPath }
          : { sections, ruled: false },
    })
    await draft.preview()
    await draft.discard()
  }
  expect(await stock.currentRevision()).toBe(stock.revision)
})

test("reads print and recipe evidence and abandons an upload without modifying the model", async ({
  stock,
}) => {
  const { revision, call } = stock
  await call("analyze_print_readiness", { revision, rotationX: 0, rotationY: 0, rotationZ: 0 })
  await call("export_design_recipe", { revision })
  const upload = await call("begin_planar_import_upload", {
    revision,
    filename: "outline.svg",
    byteLength: 112,
    unit: "mm",
    plane: "xz",
    label: "Sketch file",
  })
  await call("discard_planar_import_upload", { uploadId: upload.uploadId })
  expect(await stock.currentRevision()).toBe(revision)
})

test("cancels a numerical request and applies only reviewed lightweighting snapshots", async ({
  page,
  stock,
}) => {
  const { call, revision, sourceContentHash } = stock
  await call("list_lightweighting_materials")
  const [part] = (await call("model_parts", { revision })).parts
  if (!part) throw new Error("Missing source part.")
  const source = {
    partId: part.id,
    featureId: id(1),
    outputRole: "result",
    contentHash: sourceContentHash,
  }
  const result = async (jobId: string) => {
    const read = () => call("get_numerical_job", { jobId })
    await expect.poll(async () => (await read()).status, { timeout: 90_000 }).toBe("completed")
    const job = await read()
    if (job.status !== "completed") throw new Error("Expected terminal job.")
    return job.result
  }
  const structural = {
    material: {
      youngModulusMpa: 1000,
      poissonRatio: 0.3,
      yieldStrengthMpa: 100,
      densityKgM3: 1000,
    },
    safetyFactor: 2,
    maxDisplacementMm: 1,
    cellSizeMm: 2,
    supports: [{ min: [-10, -10, 0], max: [-8, 10, 20] }],
    loadCases: [
      { name: "Tip load", region: { min: [8, -10, 0], max: [10, 10, 20] }, forceN: [0, 0, -1] },
    ],
    preserveRegions: [],
    maxIterations: 4,
  }
  const quick = { mode: "preserve-exterior", removalPercent: 35, cellSizeMm: 1, skinThicknessMm: 2 }
  const cancelled = numericalJobReceiptSchema.parse(
    await call("request_lightweighting", {
      baseRevision: revision,
      source,
      settings: structural,
      label: "Cancel snapshot",
    }),
  )
  await call("cancel_numerical_job", { jobId: cancelled.jobId })
  expect(await result(cancelled.jobId)).toMatchObject({
    ok: false,
    diagnostic: { code: "request-cancelled" },
  })
  for (const [name, settings] of [
    ["analyze_lightweighting", structural],
    ["analyze_quick_lightweighting", quick],
  ] as const) {
    const receipt = numericalJobReceiptSchema.parse(
      await call(name, { baseRevision: revision, source, settings }),
    )
    expect(await result(receipt.jobId)).toMatchObject({ ok: true, value: { source } })
    expect(await stock.currentRevision()).toBe(revision)
  }
  for (const [name, settings] of [
    ["request_lightweighting", structural],
    ["request_quick_lightweighting", quick],
  ] as const) {
    const baseRevision = await stock.currentRevision()
    const receipt = numericalJobReceiptSchema.parse(
      await call(name, { baseRevision, source, settings, label: name }),
    )
    const review = page.getByRole("region", { name: "Review AI import", exact: true })
    await expect(review).toBeVisible({ timeout: 90_000 })
    await review.getByRole("button", { name: "Apply", exact: true }).click()
    const applied = await result(receipt.jobId)
    const saved = await stock.currentRevision()
    expect(saved).toBeGreaterThan(baseRevision)
    expect(applied).toMatchObject({ ok: true, value: { source, snapshot: { revision: saved } } })
  }
})
