import { expect, it } from "bun:test"
import { renderPreviewResultSchema } from "@vibeshape/automation-api/render-preview"
import { automaticPreview } from "./api-model-preview"

const projectId = "0195b5ac-b250-7a2c-8c33-000000000101"
const draftId = "0195b5ac-b250-7a2c-8c33-000000000102"
const png =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII="
const saved = {
  ok: true,
  value: {
    documentId: projectId,
    revision: 7,
    baseRevision: 6,
    commandCount: 2,
    schemaVersion: 1,
    draftId,
  },
}
const detail = renderPreviewResultSchema.parse({
  source: "model",
  documentId: projectId,
  revision: 7,
  generation: 1,
  geometryStatus: "valid",
  bodyCount: 1,
  quality: "detail",
  legend: [
    {
      label: 1,
      featureId: draftId,
      outputRole: "result",
      sizeMm: [2, 3, 4],
      centerMm: [1, 1.5, 2],
    },
  ],
  image: {
    mimeType: "image/png",
    base64: png,
    width: 1,
    height: 1,
    views: ["isometric", "front", "right", "top"],
  },
})
it("renders only the newly committed revision and omits unavailable or stale evidence", async () => {
  let revision = 7
  const requests: unknown[] = []
  const context = {
    projectId,
    signal: new AbortController().signal,
    tools: {
      isActive: () => true,
      dispose() {},
      execute: async (_tool: string, input: unknown) => {
        requests.push(input)
        return { ok: true, value: { ...detail, revision } }
      },
    },
  }
  expect(await automaticPreview(context, "commit_draft", saved)).toEqual(detail)
  expect(requests).toEqual([
    {
      name: "render_preview",
      arguments: { source: "model", quality: "detail", labels: true, revision: 7 },
    },
  ])
  revision = 6
  expect(await automaticPreview(context, "commit_draft", saved)).toBeUndefined()
  expect(await automaticPreview(context, "commit_draft", { ok: false })).toBeUndefined()
  expect(requests).toHaveLength(2)
})
