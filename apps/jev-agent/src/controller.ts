import type { Tool } from "@modelcontextprotocol/sdk/types.js"
import {
  assistantQuestionAnswersMatch,
  assistantQuestionInputSchema,
  assistantQuestionTool,
} from "@vibeshape/automation-api/assistant"
import { assistantToolResultFailed } from "@vibeshape/automation-api/assistant-tool-targets"
import {
  automationDraftCommitViewSchema,
  automationDraftPreviewSchema,
} from "@vibeshape/automation-api/drafts"
import { localFailureSchema, localModelInfoSchema } from "@vibeshape/automation-api/local-tools"
import type { RenderPreviewArguments } from "@vibeshape/automation-api/render-preview"
import { z } from "zod"
import { selectTools, wantsShapeEvidence } from "./catalog"
import { boundContext, boundedObservation, retainRequest } from "./context-budget"
import type {
  CompleteArguments,
  Decide,
  DecisionState,
  NextAction,
  Observation,
  Photo,
  ResolveDecision,
} from "./contracts"
import { JevFailure, jevOperation } from "./failure"
import {
  operatorInstructions,
  operatorSkillArguments,
  skillEnvelope,
  skillObservation,
} from "./operator-context"
import { createSessionContext } from "./session-context"
import { readOnlyTool, validateToolInput } from "./tool-contract"
import { automaticRenderArguments, createVisualContext, previewEvidence } from "./visual-context"

export type ToolResult = { value: unknown; photos: Photo[]; failed: boolean }
export type ToolPort = {
  tools: Tool[]
  call: (name: string, args: Record<string, unknown>, signal: AbortSignal) => Promise<ToolResult>
  close: () => Promise<void>
}
export type ToolEvent = {
  id: string
  name: string
  arguments: Record<string, unknown>
  status: "in_progress" | "completed" | "failed"
  result?: unknown
}
type ControllerOptions = {
  port: ToolPort
  decide: Decide
  completeArguments?: CompleteArguments | undefined
  resolveDecision?: ResolveDecision | undefined
  minConfidence: number
  timeoutMs: number
  images: boolean
}
const modelEnvelope = z.object({
  result: z.object({ ok: z.literal(true), value: localModelInfoSchema }),
})
const draftPreviewEnvelope = z.object({
  result: z.object({ ok: z.literal(true), value: automationDraftPreviewSchema }),
})
const draftCommitEnvelope = z.object({
  result: z.object({ ok: z.literal(true), value: automationDraftCommitViewSchema }),
})
const toolFailure = z.union([
  localFailureSchema,
  z.object({ result: localFailureSchema }).transform(({ result }) => result),
])
const acceptedQuestionReply = z.strictObject({
  action: z.literal("accept"),
  content: z.record(z.string(), z.string().max(16_384)),
})
type TurnContext = {
  state: DecisionState
  visuals: ReturnType<typeof createVisualContext>
  previewTool: Tool | undefined
  savedStageRevision?: number
}

function questionReplyFailed(name: string, args: unknown, value: unknown) {
  if (name !== assistantQuestionTool.name) return false
  const input = assistantQuestionInputSchema.safeParse(args)
  const reply = acceptedQuestionReply.safeParse(value)
  return (
    !input.success ||
    !reply.success ||
    !assistantQuestionAnswersMatch(input.data, reply.data.content)
  )
}

function appendHistory(state: DecisionState, observation: Observation) {
  state.history.push(boundedObservation(observation))
  while (state.history.length > 12 || Buffer.byteLength(JSON.stringify(state.history)) > 72_000)
    state.history.shift()
}

function stopMessage(decision: NextAction) {
  if (decision.kind === "blocked")
    return "Jev could not choose a supported next step. Supply the missing design details or continue with a planning agent."
  if (decision.kind === "done")
    return "Jev ended the turn. Saved changes are those confirmed by the CAD tool results; this stopping decision is not an independent geometry check."
  return null
}
function rejectedToolMessage(name: string, value: unknown) {
  const failure = toolFailure.safeParse(value)
  if (name === assistantQuestionTool.name || !failure.success)
    return "The tool rejected the step. Execution stopped without replaying the action; inspect its diagnostic before continuing."
  if (failure.data.diagnostic.code === "command-no-op") return null
  return `The tool rejected ${name} (${failure.data.diagnostic.code}): ${failure.data.diagnostic.message} Execution stopped without replaying the action.`
}

export function createController(options: ControllerOptions) {
  let projectId: string | undefined
  let active = false
  let uncertainWrite: Observation | undefined
  const history: Observation[] = []
  const session = createSessionContext()
  let referencePhotos: Photo[] = []
  const timed = (signal: AbortSignal) =>
    AbortSignal.any([signal, AbortSignal.timeout(options.timeoutMs)])
  const call = (name: string, args: Record<string, unknown>, signal: AbortSignal) =>
    jevOperation(
      `The VibeShape MCP request ${name} failed`,
      () => options.port.call(name, args, signal),
      signal,
    )
  async function failedRead(
    name: string,
    args: Record<string, unknown>,
    result: unknown,
    onTool: (event: ToolEvent) => Promise<void>,
  ): Promise<never> {
    const id = crypto.randomUUID()
    await onTool({ id, name, arguments: args, status: "in_progress" })
    await onTool({ id, name, arguments: args, status: "failed", result })
    throw new JevFailure(`VibeShape ${name} failed. Inspect its tool result before continuing.`)
  }
  async function model(signal: AbortSignal, onTool: (event: ToolEvent) => Promise<void>) {
    const result = await call("model_info", {}, signal)
    const parsed = modelEnvelope.safeParse(result.value)
    if (result.failed || !parsed.success) return failedRead("model_info", {}, result.value, onTool)
    const { summary, measurements } = parsed.data.result.value
    if (projectId !== undefined && summary.documentId !== projectId)
      throw new JevFailure("The connected project changed. Reconnect before continuing.")
    projectId = summary.documentId
    return { result: result.value, summary, measurements }
  }
  async function instructions(signal: AbortSignal, onTool: (event: ToolEvent) => Promise<void>) {
    const result = await call("read_agent_skill", operatorSkillArguments, signal)
    const parsed = skillEnvelope.safeParse(result.value)
    if (result.failed || !parsed.success || parsed.data.result.value.text.length > 48_000)
      return failedRead("read_agent_skill", operatorSkillArguments, result.value, onTool)
    return operatorInstructions(parsed.data.result.value.text)
  }
  function recalledQuestion(name: string, args: Record<string, unknown>, state: DecisionState) {
    if (name !== assistantQuestionTool.name) return null
    const answer = session.answer(args)
    if (answer === undefined) return null
    appendHistory(state, { tool: name, arguments: args, result: answer })
    return { value: answer, photos: [], failed: false }
  }
  function recordToolResult(
    state: DecisionState,
    name: string,
    args: Record<string, unknown>,
    value: unknown,
    failed: boolean,
  ) {
    const observation = {
      tool: name,
      arguments: args,
      result: name === "read_agent_skill" && !failed ? skillObservation(value, args, state) : value,
    }
    if (!failed) session.remember(observation)
    if (name !== "model_info" || failed) appendHistory(state, observation)
  }
  async function dispatch(
    name: string,
    args: Record<string, unknown>,
    signal: AbortSignal,
    onTool: (event: ToolEvent) => Promise<void>,
    state: DecisionState,
  ) {
    const recalled = recalledQuestion(name, args, state)
    if (recalled) return recalled
    const id = crypto.randomUUID()
    await onTool({ id, name, arguments: args, status: "in_progress" })
    signal.throwIfAborted()
    let result: ToolResult
    try {
      result = await call(name, args, signal)
    } catch (error) {
      const readOnly = readOnlyTool(name)
      const observation: Observation = {
        tool: name,
        arguments: args,
        result: {
          outcome: "unknown",
          message: readOnly
            ? "The read response was unavailable."
            : "The dispatch response was lost; inspect saved state and reconnect before further writes.",
        },
      }
      if (!readOnly) uncertainWrite = observation
      appendHistory(state, observation)
      await onTool({ id, name, arguments: args, status: "failed", result: observation.result })
      throw error
    }
    const failed =
      result.failed ||
      assistantToolResultFailed(result.value) ||
      questionReplyFailed(name, args, result.value)
    recordToolResult(state, name, args, result.value, failed)
    await onTool({
      id,
      name,
      arguments: args,
      status: failed ? "failed" : "completed",
      result: result.value,
    })
    return { ...result, failed }
  }
  async function resolveArguments(
    decision: Extract<NextAction, { kind: "tool" }>,
    tool: Tool,
    state: DecisionState,
    signal: AbortSignal,
  ) {
    if (decision.needsArguments && !options.completeArguments) return null
    const completed =
      decision.needsArguments && options.completeArguments
        ? await jevOperation(
            `Argument completion for ${tool.name} failed`,
            () => options.completeArguments?.(tool, state, decision.arguments, timed(signal)),
            signal,
          )
        : {}
    const args = { ...completed, ...decision.arguments }
    for (const omitted of decision.omitted ?? []) delete args[omitted]
    return args
  }

  async function automaticPreview(
    turn: TurnContext,
    target: RenderPreviewArguments,
    savedRevision: number,
    signal: AbortSignal,
    onTool: (event: ToolEvent) => Promise<void>,
  ) {
    if (!turn.previewTool) return
    const args = automaticRenderArguments(turn.previewTool, target)
    let result: ToolResult
    try {
      result = await dispatch("render_preview", args, timed(signal), onTool, turn.state)
    } catch (error) {
      if (signal.aborted) throw error
      return
    }
    if (!result.failed)
      turn.visuals.remember(
        previewEvidence(args, result.value, result.photos[0], projectId, savedRevision),
      )
  }
  async function stagePreview(
    turn: TurnContext,
    value: unknown,
    savedRevision: number,
    signal: AbortSignal,
    onTool: (event: ToolEvent) => Promise<void>,
  ) {
    if (!turn.previewTool || uncertainWrite) return
    const parsed = draftPreviewEnvelope.safeParse(value)
    if (!parsed.success) return
    const { draft, geometry } = parsed.data.result.value
    if (draft.documentId !== projectId || draft.baseRevision !== savedRevision) return
    if (geometry.status !== "valid") {
      turn.visuals.clearDraft()
      return
    }
    if (!turn.visuals.tryDraft(draft.draftId, draft.revision)) return
    await automaticPreview(
      turn,
      { source: "draft", draftId: draft.draftId, revision: draft.revision, quality: "overview" },
      savedRevision,
      signal,
      onTool,
    )
  }
  function recordVisualResult(
    turn: TurnContext,
    name: string,
    args: Record<string, unknown>,
    result: ToolResult,
    revision: number,
  ) {
    if (name === "preview_draft" || name === "preview_assembly_draft") return
    if (!readOnlyTool(name)) turn.visuals.clearDraft()
    if (options.images && name === "render_preview")
      turn.visuals.remember(
        previewEvidence(args, result.value, result.photos[0], projectId, revision),
      )
    if (name === "commit_draft") {
      const commit = draftCommitEnvelope.safeParse(result.value)
      if (commit.success && commit.data.result.value.documentId === projectId)
        turn.savedStageRevision = commit.data.result.value.revision
    }
  }
  async function validatedArguments(
    decision: Extract<NextAction, { kind: "tool" }>,
    tool: Tool,
    state: DecisionState,
    signal: AbortSignal,
  ) {
    const args = await resolveArguments(decision, tool, state, signal)
    if (!args) return null
    await jevOperation(`Arguments for ${tool.name} did not match its tool contract`, () =>
      validateToolInput(tool.name, args),
    )
    signal.throwIfAborted()
    if (args.projectId !== undefined && args.projectId !== projectId)
      throw new JevFailure(
        "The selected arguments target a different project. Check the project references before continuing.",
      )
    return args
  }
  async function act(
    decision: Extract<NextAction, { kind: "tool" }>,
    turn: TurnContext,
    revision: number,
    signal: AbortSignal,
    onTool: (event: ToolEvent) => Promise<void>,
  ) {
    const tool = options.port.tools.find((tool) => tool.name === decision.tool.name)
    if (!tool)
      throw new JevFailure(
        "Jev selected a tool outside the current catalog. Reconnect to refresh available tools before continuing.",
      )
    if (uncertainWrite && !readOnlyTool(tool.name))
      return "An earlier write has an unknown outcome. Only read-only inspection is available; inspect saved state and reconnect before authoring again."
    const args = await validatedArguments(decision, tool, turn.state, signal)
    if (!args)
      return "This step needs dimensions or references. Open AI settings and configure the Argument model, or use a planning agent."
    if ((await model(signal, onTool)).summary.revision !== revision) return null
    const result = await dispatch(tool.name, args, signal, onTool, turn.state)
    if (result.failed) return rejectedToolMessage(tool.name, result.value)
    recordVisualResult(turn, tool.name, args, result, revision)
    if (tool.name === "preview_draft")
      await stagePreview(turn, result.value, revision, signal, onTool)
    return null
  }
  async function selectAction(state: DecisionState, tools: Tool[], signal: AbortSignal) {
    const decision = await jevOperation(
      "The Jev decision request to TypeSafe failed",
      () => options.decide(state, tools, timed(signal)),
      signal,
    )
    signal.throwIfAborted()
    if (
      decision.kind === "expand_catalog" ||
      (state.catalogMode === "compact" && decision.kind === "blocked") ||
      decision.confidence >= options.minConfidence
    )
      return decision
    const resolveDecision = options.resolveDecision
    if (!resolveDecision) return null
    const next = await jevOperation(
      "The argument model could not resolve the next modeling step",
      () => resolveDecision(state, tools, timed(signal)),
      signal,
    )
    signal.throwIfAborted()
    return next
  }
  async function decide(state: DecisionState, signal: AbortSignal) {
    const eligible = uncertainWrite
      ? options.port.tools.filter((tool) => readOnlyTool(tool.name))
      : options.port.tools
    const compact = selectTools(eligible, state, options.images)
    state.catalogMode = compact.length === eligible.length ? "full" : "compact"
    boundContext(state)
    const next = await selectAction(state, compact, signal)
    if (
      state.catalogMode === "compact" &&
      (next?.kind === "expand_catalog" || next?.kind === "blocked")
    ) {
      state.catalogMode = "full"
      return selectAction(state, eligible, signal)
    }
    return next
  }
  async function refreshEvidence(
    turn: TurnContext,
    signal: AbortSignal,
    onTool: (event: ToolEvent) => Promise<void>,
  ) {
    const { state, visuals } = turn
    signal.throwIfAborted()
    const before = await model(signal, onTool)
    const { documentId, revision } = before.summary
    state.modelInfo = {
      documentId,
      revision,
      result: boundedObservation({ tool: "model_info", arguments: {}, result: before.result })
        .result,
    }
    const measurements = before.measurements
    visuals.refresh(revision)
    if (
      turn.previewTool &&
      !uncertainWrite &&
      !state.session?.activeDraft &&
      measurements?.data.total &&
      visuals.tryModel(revision)
    )
      await automaticPreview(
        turn,
        {
          source: "model",
          revision,
          quality: turn.savedStageRevision === revision ? "detail" : "overview",
        },
        revision,
        signal,
        onTool,
      )
    visuals.publish(state)
    if (uncertainWrite) state.uncertainOutcome = boundedObservation(uncertainWrite)
    return revision
  }
  async function step(
    turn: TurnContext,
    signal: AbortSignal,
    onTool: (event: ToolEvent) => Promise<void>,
  ) {
    const revision = await refreshEvidence(turn, signal, onTool)
    const next = await decide(turn.state, signal)
    if (!next)
      return "I need help choosing the next modeling step. Configure the Argument model in AI settings so I can continue or ask for the missing design details."
    if (next.kind === "expand_catalog")
      throw new JevFailure(
        "Jev requested catalog expansion when the full eligible catalog was already available.",
      )
    const stop = stopMessage(next)
    if (stop) return stop
    return next.kind === "tool" ? act(next, turn, revision, signal, onTool) : null
  }
  function turnContext(state: DecisionState): TurnContext {
    return {
      state,
      visuals: createVisualContext(referencePhotos),
      previewTool:
        options.images && wantsShapeEvidence(state)
          ? options.port.tools.find(({ name }) => name === "render_preview")
          : undefined,
    }
  }
  return {
    async run(
      goal: string,
      photos: Photo[],
      signal: AbortSignal,
      onTool: (event: ToolEvent) => Promise<void>,
    ) {
      if (active)
        throw new JevFailure("A Jev turn is already running. Wait for it to finish or stop it.")
      if (photos.length && !options.images)
        throw new JevFailure("Enable JEV_ENABLE_IMAGES=1 to send images to Jev.")
      active = true
      let accepted = false
      try {
        if (photos.length) referencePhotos = [...photos]
        session.begin()
        const state: DecisionState = {
          session: session.state,
          goal,
          photos: referencePhotos,
          history,
          instructions: await instructions(signal, onTool),
        }
        const turn = turnContext(state)
        boundContext(state)
        accepted = true
        while (true) {
          const stop = await step(turn, signal, onTool)
          if (stop) return stop
        }
      } finally {
        if (accepted) retainRequest(session.state, goal)
        active = false
      }
    },
  }
}
