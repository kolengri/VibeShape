import { describe, expect, it } from "bun:test"
import { type Tool, ToolSchema } from "@modelcontextprotocol/sdk/types.js"
import { agentSkillTool, readAgentSkillResource } from "@vibeshape/automation-api/agent-skills"
import { mcpToolInputJsonSchema } from "@vibeshape/automation-api/local-tools"
import {
  renderPreviewMcpResult,
  renderPreviewResultSchema,
} from "@vibeshape/automation-api/render-preview"
import type { Decide, Decision, Photo } from "./contracts"
import { createController, type ToolPort, type ToolResult } from "./controller"

const documentId = "0195b5ac-b213-7f2c-9c33-67a36a7f21ac"
const draftId = "0195b5ac-b216-7a2c-bc33-67a36a7f21ac"
const render = ToolSchema.parse({
  name: "render_preview",
  inputSchema: mcpToolInputJsonSchema("render_preview"),
})
const tree: Tool = { name: "model_tree", inputSchema: { type: "object" } }
const history: Tool = { name: "model_history_state", inputSchema: { type: "object" } }
const png =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII="
const reference: Photo = { mimeType: "image/jpeg", data: "ABCD" }
const modelSummary = (revision: number) => ({
  kind: "org.vibeshape.document.summary",
  schemaVersion: 1,
  documentId,
  revision,
  classification: "semantic",
  truncated: false,
  data: {
    name: "Part",
    createdAt: "2026-10-20T12:00:00.000Z",
    updatedAt: "2026-10-20T12:00:00.000Z",
  },
})
const measurements = (revision: number) => ({
  kind: "org.vibeshape.model.measurements",
  schemaVersion: 1,
  documentId,
  revision,
  generation: 1,
  classification: "derived",
  nextCursor: null,
  units: { length: "mm", area: "mm2", volume: "mm3" },
  data: { features: [], total: 1 },
})
const success = (value: unknown = {}): ToolResult => ({
  value: { result: { ok: true, value } },
  photos: [],
  failed: false,
})
const done: Decision = { kind: "done", confidence: 1 }
const action = (tool: Tool, args: Record<string, unknown>): Decision => ({
  kind: "tool",
  tool,
  arguments: args,
  needsArguments: false,
  confidence: 1,
})

function visualResult(args: Record<string, unknown>, revision: number): ToolResult {
  const detail = args.quality === "detail"
  const shared = {
    documentId,
    revision,
    generation: 9,
    geometryStatus: "valid",
    quality: detail ? "detail" : "overview",
    bodyCount: 1,
    ...(args.labels === true
      ? {
          legend: [
            {
              label: 1,
              featureId: documentId,
              outputRole: "result",
              sizeMm: [10, 10, 10],
              centerMm: [0, 0, 0],
            },
          ],
        }
      : {}),
    image: {
      mimeType: "image/png",
      base64: png,
      views: detail ? ["isometric", "front", "right", "top"] : ["isometric"],
      width: 1,
      height: 1,
    },
  }
  const result = renderPreviewResultSchema.parse(
    args.source === "draft"
      ? { source: "draft", baseRevision: 0, draftId, ...shared }
      : { source: "model", ...shared },
  )
  const { structuredContent } = renderPreviewMcpResult(result)
  return { value: structuredContent, photos: [{ mimeType: "image/png", data: png }], failed: false }
}

function setup(decide: Decide, tools: Tool[], images = false) {
  let revision = 0
  const calls: { name: string; args: Record<string, unknown> }[] = []
  const port: ToolPort = {
    tools,
    close: async () => {},
    async call(name, args) {
      calls.push({ name, args })
      if (name === "model_info")
        return success({
          summary: modelSummary(revision),
          measurements: measurements(revision),
          measurementDiagnostic: null,
        })
      if (name === "read_agent_skill") {
        return success(readAgentSkillResource(String(args.uri))?.contents[0])
      }
      if (name === "render_preview") return visualResult(args, Number(args.revision))
      if (name === "commit_draft")
        return success({
          schemaVersion: 1,
          draftId,
          documentId,
          baseRevision: revision,
          revision: ++revision,
          commandCount: 2,
        })
      return success()
    },
  }
  const controller = createController({ port, decide, minConfidence: 0.5, timeoutMs: 1000, images })
  return {
    port,
    calls,
    setRevision: (updated: number) => {
      revision = updated
    },
    run: (goal: string, photos: Photo[] = []) =>
      controller.run(goal, photos, new AbortController().signal, async () => {}),
  }
}

describe("Jev contextual tool selection", () => {
  it.each([
    { kind: "expand_catalog", confidence: 1 },
    { kind: "blocked", confidence: 1 },
    { kind: "blocked", confidence: 0.1 },
  ] as const)(
    "reaches a tool outside the shortlist without an argument helper after %o",
    async ({ kind, confidence }) => {
      const modes: unknown[] = []
      const f = setup(
        async (state, tools) => {
          modes.push(state.catalogMode)
          if (modes.length === 3) {
            expect(state.modelInfo).toMatchObject({ documentId, revision: 0 })
            expect(state.history.map(({ tool }) => tool)).toEqual([history.name])
            return done
          }
          if (state.catalogMode === "compact") {
            expect(tools).toEqual([tree])
            return { kind, confidence }
          }
          expect(tools).toEqual([tree, history])
          return action(history, { documentId, revision: 0 })
        },
        [tree, history],
      )
      await f.run("Inspect the project")
      expect(modes).toEqual(["compact", "full", "full"])
      expect(f.calls.map(({ name }) => name)).toEqual([
        "read_agent_skill",
        "model_info",
        "model_info",
        history.name,
        "model_info",
      ])
    },
  )

  it("retains targeted passages near the end of the actual oversized modeling reference", async () => {
    const uri = "vibeshape://agent-skills/vibeshape-modeling/references/modeling.md"
    const text = readAgentSkillResource(uri)?.contents[0]?.text ?? ""
    expect(text.length).toBeGreaterThan(48_000)
    const skill = ToolSchema.parse(agentSkillTool)
    let decisions = 0
    const f = setup(
      async (state) => {
        if (decisions++ === 0) return action(skill, { uri })
        const excerpt = JSON.stringify(state.history)
        expect(excerpt).toContain("Task-relevant excerpts")
        expect(excerpt).toContain("## Sketch corner treatment")
        expect(excerpt).toContain("treat_sketch_corner")
        expect(excerpt.length).toBeLessThan(12_000)
        expect(state.session?.readSkills).toContain(uri)
        return done
      },
      [skill],
    )
    await f.run("Apply a chamfer to the sketch corner instead of the solid")
  })
})

describe("Jev visual model evidence", () => {
  it("labels reference and current overview separately, refreshes after a revision change and never keeps stale pixels", async () => {
    let decisions = 0
    const f = setup(
      async (state) => {
        const stage = decisions++
        expect(state.photos[0]).toEqual(reference)
        expect(state.imageContext?.referenceCount).toBe(1)
        if (stage === 1) {
          expect(state.photos).toEqual([reference])
          expect(state.imageContext?.preview).toBeUndefined()
          return done
        }
        expect(state.photos).toHaveLength(2)
        expect(state.imageContext?.preview).toMatchObject({
          source: "model",
          imageIndex: 1,
          revision: stage === 0 ? 0 : 1,
          legend: [{ label: 1, featureId: documentId, outputRole: "result" }],
        })
        return stage === 0 ? action(tree, { revision: 0 }) : done
      },
      [tree, render],
      true,
    )
    const call = f.port.call
    f.port.call = async (name, args, signal) => {
      const result = await call(name, args, signal)
      if (name === tree.name) f.setRevision(1)
      if (name === render.name && args.revision === 1 && decisions === 1)
        return visualResult(args, 0)
      return result
    }
    await f.run("Сделай корпус с отверстиями и скруглениями", [reference])
    await f.run("продолжай")
    expect(f.calls.filter(({ name }) => name === render.name).map(({ args }) => args)).toEqual([
      { source: "model", revision: 0, quality: "overview", labels: true },
      { source: "model", revision: 1, quality: "overview", labels: true },
      { source: "model", revision: 1, quality: "overview", labels: true },
    ])
  })

  it("passes one draft overview after validation and a saved detail sheet after commit", async () => {
    const preview: Tool = { name: "preview_draft", inputSchema: { type: "object" } }
    const commit: Tool = { name: "commit_draft", inputSchema: { type: "object" } }
    const stages: unknown[] = []
    const f = setup(
      async (state) => {
        stages.push(state.imageContext?.preview)
        if (stages.length === 1) return action(preview, { draftId })
        if (stages.length === 2) return action(commit, { draftId })
        return done
      },
      [preview, commit, render],
      true,
    )
    const call = f.port.call
    f.port.call = async (name, args, signal) => {
      if (name !== preview.name) return call(name, args, signal)
      return success({
        schemaVersion: 2,
        draft: {
          schemaVersion: 1,
          documentId,
          draftId,
          baseRevision: 0,
          revision: 2,
          commandCount: 2,
          expiresAt: "2026-10-23T20:00:00.000Z",
        },
        summary: modelSummary(2),
        geometry: { status: "valid", measurements: measurements(2) },
      })
    }
    await f.run("Create a box")
    expect(stages).toMatchObject([
      { source: "model", revision: 0 },
      { source: "draft", draftId, revision: 2, baseRevision: 0 },
      { source: "model", revision: 1, quality: "detail" },
    ])
  })
})
