import type { Tool } from "@modelcontextprotocol/sdk/types.js"
import type { renderPreviewMetadataSchema } from "@vibeshape/automation-api/render-preview"
import type { z } from "zod"

export type Photo = { mimeType: "image/png" | "image/jpeg"; data: string }
export type Observation = { tool: string; arguments: Record<string, unknown>; result: unknown }
export type DecisionState = {
  goal: string
  instructions: string
  history: Observation[]
  photos: Photo[]
  modelInfo?: { documentId: string; revision: number; result: unknown }
  imageContext?: {
    referenceCount: number
    preview?: { imageIndex: number } & z.infer<typeof renderPreviewMetadataSchema>
  }
  catalogMode?: "compact" | "full"
  session?: {
    requests: string[]
    omittedRequests?: number
    answeredQuestions: Observation[]
    omittedAnsweredQuestions?: number
    activeDraft?: Observation
    readSkills: string[]
  }
  uncertainOutcome?: Observation
}
export type NextAction =
  | { kind: "done" }
  | { kind: "blocked" }
  | { kind: "expand_catalog" }
  | {
      kind: "tool"
      tool: Tool
      arguments: Record<string, unknown>
      omitted?: string[]
      needsArguments: boolean
    }
export type Decision = NextAction & { confidence: number }
export type Decide = (state: DecisionState, tools: Tool[], signal: AbortSignal) => Promise<Decision>
export type ResolveDecision = (
  state: DecisionState,
  tools: Tool[],
  signal: AbortSignal,
) => Promise<NextAction>
export type CompleteArguments = (
  tool: Tool,
  state: DecisionState,
  selected: Record<string, unknown>,
  signal: AbortSignal,
) => Promise<Record<string, unknown>>
