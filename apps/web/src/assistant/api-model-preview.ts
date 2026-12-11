import { localToolNameSchema, localToolOutputs } from "@vibeshape/automation-api/local-tools"
import {
  type RenderPreviewResult,
  renderPreviewMcpResult,
  renderPreviewResultContextMatches,
} from "@vibeshape/automation-api/render-preview"
import { localToolAnnotations } from "@vibeshape/automation-api/tool-metadata"
import { z } from "zod"
import { ApiAssistantError, assertApiActive } from "./api-errors"
import type { BrowserToolSession } from "./browser-tool-session"

type Context = { projectId: string; tools: BrowserToolSession; signal: AbortSignal }
const toolInput = z.object({
  arguments: z
    .record(z.string(), z.unknown())
    .transform(({ projectId: _project, ...rest }) => rest),
})

// Only carry a pending observation across reads in the same batch.
export function preservesPreview(name: string) {
  if (name === "discover_cad_tools" || name === "read_agent_skill") return true
  const tool = localToolNameSchema.safeParse(name)
  return tool.success && localToolAnnotations(tool.data).readOnlyHint
}

export function checkedPreview(input: unknown, output: unknown, projectId: string) {
  const request = toolInput.parse(input)
  const result = localToolOutputs.render_preview.safeParse(output)
  if (
    !result.success ||
    !renderPreviewResultContextMatches(
      { tool: "render_preview", arguments: request.arguments },
      result.data,
      projectId,
    )
  )
    throw new ApiAssistantError("tool-failed")
  return result.data.ok ? result.data.value : undefined
}

export function previewMetadata(preview: RenderPreviewResult) {
  return renderPreviewMcpResult(preview).structuredContent.result
}

async function capture(context: Context, args: unknown) {
  const input = { name: "render_preview", arguments: args }
  const result = await context.tools.execute("call_cad_tool", input, context.signal)
  return checkedPreview(input, result, context.projectId)
}

// Automatic inspection is advisory. Never report a successful edit as failed because the
// optional renderer was unavailable, or allow an old session to deliver an image.
export async function automaticPreview(context: Context, name: string, output?: unknown) {
  try {
    if (name === "start") {
      const result = localToolOutputs.model_info.parse(
        await context.tools.execute(
          "call_cad_tool",
          { name: "model_info", arguments: {} },
          context.signal,
        ),
      )
      if (
        !result.ok ||
        result.value.summary.documentId !== context.projectId ||
        result.value.measurements?.data.total === 0
      )
        return
      return await capture(context, {
        source: "model",
        revision: result.value.summary.revision,
        labels: true,
      })
    }
    if (name === "preview_draft") {
      const result = localToolOutputs.preview_draft.parse(output)
      if (
        !result.ok ||
        result.value.geometry.status !== "valid" ||
        result.value.draft.documentId !== context.projectId
      )
        return
      const { draftId, revision } = result.value.draft
      return await capture(context, { source: "draft", draftId, revision, labels: true })
    }
    if (name === "commit_draft") {
      const result = localToolOutputs.commit_draft.parse(output)
      if (!result.ok || result.value.documentId !== context.projectId) return
      return await capture(context, {
        source: "model",
        revision: result.value.revision,
        quality: "detail",
        labels: true,
      })
    }
  } catch {
    assertApiActive(context.signal)
    if (!context.tools.isActive()) throw new ApiAssistantError("stale-project")
  }
}
