import type { Tool } from "@modelcontextprotocol/sdk/types.js"
import { JEV_IMAGE_CONSTRAINTS } from "@vibeshape/automation-api/assistant-jev"
import {
  type RenderPreviewArguments,
  renderPreviewMetadataSchema,
  renderPreviewResultContextMatches,
} from "@vibeshape/automation-api/render-preview"
import { z } from "zod"
import type { DecisionState, Photo } from "./contracts"

const previewEnvelope = z.object({
  result: z.object({ ok: z.literal(true), value: renderPreviewMetadataSchema }),
})
const labelSchema = z.object({
  properties: z.object({ labels: z.unknown() }).refine((value) => Object.hasOwn(value, "labels")),
})
const schemaBranches = z.object({
  anyOf: z.array(z.unknown()).optional(),
  oneOf: z.array(z.unknown()).optional(),
})

function hasLabelOption(schema: unknown): boolean {
  if (labelSchema.safeParse(schema).success) return true
  const branches = schemaBranches.safeParse(schema)
  return (
    branches.success &&
    [...(branches.data.anyOf ?? []), ...(branches.data.oneOf ?? [])].some(hasLabelOption)
  )
}

export function automaticRenderArguments(
  tool: Tool,
  source: RenderPreviewArguments,
): RenderPreviewArguments {
  return {
    ...source,
    ...(hasLabelOption(tool.inputSchema) ? { labels: true } : {}),
  }
}

export function previewEvidence(
  args: Record<string, unknown>,
  value: unknown,
  photo: Photo | undefined,
  projectId: string | undefined,
  savedRevision: number,
) {
  const parsed = previewEnvelope.safeParse(value)
  if (!parsed.success || photo?.mimeType !== "image/png") return undefined
  const metadata = parsed.data.result.value
  const input = { tool: "render_preview", arguments: args }
  const result = {
    ok: true,
    value: { ...metadata, image: { ...metadata.image, base64: photo.data } },
  }
  if (!renderPreviewResultContextMatches(input, result, projectId)) return undefined
  const base = metadata.source === "draft" ? metadata.baseRevision : metadata.revision
  if (base !== savedRevision) return undefined
  return { photo, metadata }
}

type Preview = NonNullable<ReturnType<typeof previewEvidence>>

export function createVisualContext(references: Photo[]) {
  let preview: Preview | undefined
  let modelAttempt: number | undefined
  let draftAttempt: string | undefined
  const remaining =
    JEV_IMAGE_CONSTRAINTS.maxTotalBase64Bytes -
    references.reduce((bytes, photo) => bytes + photo.data.length, 0)
  const hasRoom = references.length < JEV_IMAGE_CONSTRAINTS.maxCount && remaining > 0
  function publish(state: DecisionState) {
    state.photos = preview ? [...references, preview.photo] : references
    if (references.length || preview) {
      state.imageContext = {
        referenceCount: references.length,
        ...(preview ? { preview: { imageIndex: references.length, ...preview.metadata } } : {}),
      }
    } else delete state.imageContext
  }
  return {
    publish,
    refresh(savedRevision: number) {
      if (!preview) return
      const { metadata } = preview
      const base = metadata.source === "draft" ? metadata.baseRevision : metadata.revision
      if (base !== savedRevision) preview = undefined
    },
    clearDraft() {
      if (preview?.metadata.source === "draft") preview = undefined
    },
    remember(value: Preview | undefined) {
      if (hasRoom && value && value.photo.data.length <= remaining) preview = value
    },
    tryModel(revision: number) {
      if (!hasRoom || modelAttempt === revision || preview?.metadata.source === "model")
        return false
      modelAttempt = revision
      return true
    },
    tryDraft(draftId: string, revision: number) {
      const key = `${draftId}:${revision}`
      if (
        !hasRoom ||
        draftAttempt === key ||
        (preview?.metadata.source === "draft" &&
          preview.metadata.draftId === draftId &&
          preview.metadata.revision === revision)
      )
        return false
      draftAttempt = key
      return true
    },
  }
}
