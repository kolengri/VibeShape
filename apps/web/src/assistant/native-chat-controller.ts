import type {
  AssistantAgent,
  AssistantAttachment,
  AssistantBridge,
  AssistantConnectionTestResult,
  AssistantErrorCode,
  AssistantEvent,
  AssistantQuestion,
  AssistantResult,
  AssistantSnapshot,
} from "@vibeshape/automation-api/assistant"
import {
  assistantAgentSchema,
  assistantAttachmentsSupported,
  assistantConnectionTestResultSchema,
  assistantConnectionTestSchema,
  assistantPromptSchema,
  assistantQuestionAnswersMatch,
  assistantQuestionResponseSchema,
} from "@vibeshape/automation-api/assistant"
import type { AssistantJevCredentials } from "@vibeshape/automation-api/assistant-jev"
import type { NumericalJobStatus } from "@vibeshape/automation-api/numerical-jobs"
import type { TranscriptArchiveSummary } from "@vibeshape/persistence/transcript-store"
import {
  type AssistantCheckpointHost,
  type AssistantCheckpointState,
  assistantCheckpointBusy,
  createAssistantCheckpoints,
} from "./assistant-checkpoints"
import { type AgentChatSession, type ChatMessage, retainChatMessages } from "./chat-history"
import { createChatHistoryCoordinator } from "./chat-history-coordinator"
import type { ChatHistoryStore } from "./chat-history-storage"
import { agentPresetId } from "./connection-presets"
import { createNativeNumericalJobs, numericalCompletionPrompt } from "./native-numerical-jobs"

type Permission = Extract<AssistantEvent, { type: "permission" }>
type ToolMessageState = NonNullable<ChatMessage["tool"]> & { id: string; text?: string }

function mergeToolMessage(
  previous: ToolMessageState,
  event: Extract<AssistantEvent, { type: "tool" }>,
) {
  const merged = {
    ...previous,
    ...(event.title !== undefined ? { title: event.title } : {}),
    ...(event.status !== undefined ? { status: event.status } : {}),
    ...(event.text?.trim() ? { text: event.text } : {}),
    ...(event.hasFailureDetails !== undefined
      ? { hasFailureDetails: previous.hasFailureDetails || event.hasFailureDetails }
      : {}),
    ...(event.targets !== undefined ? { targets: event.targets } : {}),
  }
  if (merged.status === "failed" || merged.status === "cancelled") delete merged.targets
  return merged
}
type QueuedPrompt = {
  id: string
  text: string
  attachments: readonly AssistantAttachment[]
  started: boolean
}
type PromptTurn = {
  queuedPrompt: QueuedPrompt | undefined
  transcript: readonly ChatMessage[] | null
  continued: boolean
}
type QueuedSteer = {
  item: QueuedPrompt
  token: symbol
  generation: number
  historyTailId: string | null
  checkpoint: symbol | null
  prompt: PromptTurn | null
  settled: Promise<void>
  settle: () => void
}
type ChatState = Readonly<
  {
    messages: readonly ChatMessage[]
    snapshot: AssistantSnapshot | null
    permission: Permission | null
    question: AssistantQuestion | null
    queuedMessages: readonly {
      id: string
      text: string
      attachments: readonly { id: string; name: string }[]
    }[]
    queuePaused: boolean
    supportsActiveSteer: boolean
    steeringQueuedId: string | null
    steerStartedNewTurn: boolean
    error: AssistantErrorCode | null
    busy: boolean
    numericalJobs: readonly NumericalJobStatus[]
    controlBusy: boolean
    connecting: boolean
    storageFailed: boolean
    previousChats: readonly TranscriptArchiveSummary[]
    switchingChat: boolean
    configured: boolean
    agentId: ReturnType<typeof agentPresetId> | null
    projectAccessReady: boolean
    recovery: {
      attempt: number
      status: "retrying" | "failed"
      automation?: { attempt: number; failed: boolean }
    } | null
  } & AssistantCheckpointState
>

export function createNativeChatController({
  projectId,
  bridge,
  storage,
  historyStore,
  checkpointHost,
  automation,
}: {
  projectId: string
  bridge: AssistantBridge
  storage: Pick<Storage, "getItem" | "setItem" | "removeItem">
  historyStore?: ChatHistoryStore | undefined
  checkpointHost?: AssistantCheckpointHost
  automation?: {
    getSnapshot: () => {
      connected: boolean
      recovering: boolean
      error: boolean
      recoveryFailed?: boolean
      recoveryBlocked?: boolean
      recoveryAttempt?: number
    }
    subscribe: (listener: () => void) => () => void
    retryRecovery: (options?: { automatic?: boolean }) => Promise<boolean>
    ensureConnected: (options: { automatic: boolean; signal: AbortSignal }) => Promise<boolean>
    cancelNumericalJobs?: () => void
    getNumericalJobs?: () => readonly NumericalJobStatus[]
    subscribeNumericalJobs?: (listener: () => void) => () => void
  }
}) {
  let agentSession: AgentChatSession | undefined
  let agentSessionOwned = false
  let state: ChatState = {
    messages: [],
    snapshot: null,
    permission: null,
    question: null,
    queuedMessages: [],
    queuePaused: false,
    supportsActiveSteer: false,
    steeringQueuedId: null,
    steerStartedNewTurn: false,
    error: null,
    busy: false,
    numericalJobs: [],
    controlBusy: false,
    connecting: false,
    storageFailed: false,
    previousChats: [],
    switchingChat: false,
    configured: false,
    agentId: null,
    projectAccessReady: automationReady(),
    recovery: null,
    canUndoAgentChanges: false,
    undoingAgentChanges: false,
    viewingBefore: false,
    preparingBefore: false,
    settlingCheckpoint: false,
    checkpointError: null,
  }
  let resettingHistory = false
  let disposed = false
  let generation = 0
  let snapshotEpoch = 0
  let agent: AssistantAgent | null = null
  let connecting: number | null = null
  let unsubscribe: (() => void) | undefined
  let promptInFlight = false
  let activeControl: symbol | null = null
  let activePrompt: PromptTurn | null = null
  let terminalToolStatus: "cancelled" | "failed" | undefined
  let recoveryAttempt = 0
  let recoveryTimer: ReturnType<typeof setTimeout> | undefined
  let healthyIdleTimer: ReturnType<typeof setTimeout> | undefined
  let recovery: {
    at: number
    agent: AssistantAgent
    interrupted: boolean
    queuePaused: boolean
    resumeSessionId: string | undefined
    shutdown: Promise<unknown>
    failure: AssistantErrorCode | undefined
  } | null = null
  let automaticRecoveryAllowed = false
  let unsubscribeAutomation: (() => void) | undefined
  let unsubscribeNumericalJobs: (() => void) | undefined
  let automationWait: AbortController | undefined
  const queued: QueuedPrompt[] = []
  let steering: QueuedSteer | null = null
  const questions = new Map<string, AssistantQuestion>()
  const ignoredTokens = new Set<string>()
  const toolMessages = new Map<string, ToolMessageState>()
  const permissions = new Map<string, Permission>()
  const listeners = new Set<() => void>()
  const publish = (patch: Partial<ChatState>) => {
    if (disposed) return
    const next = { ...state, ...patch }
    state = {
      ...next,
      controlBusy: activeControl !== null,
      projectAccessReady: chatAccessReady(next),
    }
    for (const listener of listeners) listener()
  }
  const checkpoints = checkpointHost ? createAssistantCheckpoints(checkpointHost, publish) : null
  const numericalJobs = createNativeNumericalJobs(projectId, (jobs) => {
    publish({ numericalJobs: jobs })
    settleCheckpoints()
  })
  function numericalOwner() {
    const current = scope()
    return current ? `${generation}:${current.sessionToken}` : null
  }
  function refreshNumericalJobs() {
    numericalJobs.observe(
      automation?.getNumericalJobs?.() ?? [],
      numericalOwner(),
      automaticRecoveryAllowed && (promptInFlight || hostTurnActive()),
    )
  }
  function continueNumericalJob() {
    if (!automaticRecoveryAllowed) return
    numericalJobs.deliver(numericalOwner(), (job) => {
      const prompt = numericalCompletionPrompt(
        job,
        state.snapshot?.attachmentCapabilities.text === true,
      )
      return launchPrompt(prompt.text, prompt.attachments, undefined, true)
    })
  }
  function settleCheckpoints() {
    if (numericalJobs.pending() || checkpoints?.isApplyingDraft()) return
    if (!promptInFlight && !steering && !state.busy)
      void (checkpoints?.finish() ?? Promise.resolve()).then(drainQueue)
  }
  const history = createChatHistoryCoordinator({
    projectId,
    storage,
    store: historyStore,
    current: () => ({ messages: state.messages, agentSession }),
    restored: (saved) => {
      // History retries cannot replace an adopted session or undo a deliberate clear.
      if (saved.replace || !agentSessionOwned) agentSession = saved.agentSession
      if (saved.replace) agentSessionOwned = true
      if (agent && agentSession && !matchingResume(agent)) {
        agentSession = undefined
        agentSessionOwned = true
      }
      publish({ messages: saved.messages })
    },
    failed: (storageFailed) => {
      if (state.storageFailed !== storageFailed) publish({ storageFailed })
    },
    archived: (previousChats) => publish({ previousChats }),
  })
  const save = () => history.save()
  const queueSave = () => {
    void save()
  }
  const append = (role: ChatMessage["role"], text: string) => {
    const messages = [...state.messages]
    const last = messages.at(-1)
    if (
      (role === "assistant" || role === "thought") &&
      last?.role === role &&
      last.id !== steering?.historyTailId
    )
      messages[messages.length - 1] = { ...last, text: last.text + text }
    else messages.push({ id: crypto.randomUUID(), role, text })
    publish({ messages: retainChatMessages(messages) })
    queueSave()
  }
  const scope = () =>
    state.snapshot ? { projectId, sessionToken: state.snapshot.sessionToken } : null
  function snapshotToolStatus(
    status: AssistantSnapshot["status"],
  ): "cancelled" | "failed" | undefined {
    switch (status) {
      case "cancelling":
      case "disconnected":
        return "cancelled"
      case "error":
      case "authentication-required":
        return "failed"
      default:
        return terminalToolStatus
    }
  }
  function snapshotCurrent(snapshot: AssistantSnapshot, at: number, epoch: number) {
    return isCurrent(at) && snapshotEpoch === epoch && state.snapshot === snapshot
  }
  function acceptSnapshot(snapshot: AssistantSnapshot) {
    if (acceptRecoverySnapshot(snapshot)) return
    const at = generation
    const epoch = snapshotEpoch
    const cleanup =
      snapshot.status === "prompting" || hasPendingQuestion(snapshot)
        ? {}
        : clearTurnState(snapshotToolStatus(snapshot.status))
    publish({
      ...cleanup,
      snapshot,
      busy: hostTurnActive(snapshot),
      supportsActiveSteer: snapshot.canSteer === true && typeof bridge.steer === "function",
      ...(snapshot.questionStatus === "paused" ? { queuePaused: true } : {}),
    })
    if (!snapshotCurrent(snapshot, at, epoch)) return
    rememberSession(snapshot)
    if (snapshot.status === "ready" && snapshotCurrent(snapshot, at, epoch)) {
      settleCheckpoints()
      drainQueue()
    }
  }
  function canRecoverTerminalEvent() {
    // The connect request owns pre-ready failures; later loss also matters while pairing waits.
    return automaticRecoveryAllowed && (connecting === null || state.snapshot?.status === "ready")
  }
  function acceptRecoverySnapshot(snapshot: AssistantSnapshot) {
    if (recovery) {
      if (state.recovery?.status !== "failed") publish({ snapshot, busy: recovery.interrupted })
      if (["error", "disconnected"].includes(snapshot.status)) recordRecoveryFailure("agent-exited")
      return true
    }
    if (canRecoverTerminalEvent() && ["disconnected", "error"].includes(snapshot.status)) {
      beginRecovery(state.error ?? "agent-exited")
      return true
    }
    return false
  }
  function rememberSession(snapshot: AssistantSnapshot) {
    if (agent && snapshot.sessionId) {
      agentSession = snapshot.canResume ? { agent, sessionId: snapshot.sessionId } : undefined
      agentSessionOwned = true
      save()
    }
  }
  function updateTool(event: Extract<AssistantEvent, { type: "tool" }>) {
    const previous = toolMessages.get(event.toolCallId) ?? { id: crypto.randomUUID() }
    const merged = mergeToolMessage(previous, event)
    const { id, text: detail, ...tool } = merged
    toolMessages.set(event.toolCallId, merged)
    const text = detail ?? ""
    const messages = [...state.messages]
    const index = messages.findIndex((message) => message.id === id)
    const message: ChatMessage = {
      id,
      role: "tool",
      text,
      tool,
    }
    if (index >= 0) messages[index] = message
    else messages.push(message)
    publish({ messages: retainChatMessages(messages) })
    queueSave()
  }
  function permissionState() {
    return { permission: permissions.values().next().value ?? null }
  }
  function removePermission(requestId: string) {
    if (permissions.delete(requestId)) publish(permissionState())
  }
  function acceptsEvent(event: AssistantEvent) {
    if (disposed || event.projectId !== projectId || ignoredTokens.has(event.sessionToken))
      return false
    if (state.snapshot?.sessionToken === event.sessionToken) return true
    return state.connecting && event.type === "snapshot"
  }
  function finishToolState(status?: "cancelled" | "failed"): Partial<ChatState> {
    let messages = state.messages
    if (status) {
      const owned = new Set([...toolMessages.values()].map(({ id }) => id))
      messages = state.messages.map((message) =>
        owned.has(message.id) &&
        (message.tool?.status === "in_progress" || message.tool?.status === "pending")
          ? {
              ...message,
              tool: {
                ...message.tool,
                status,
                ...(status === "failed" ? { hasFailureDetails: false } : {}),
                targets: undefined,
              },
            }
          : message,
      )
    }
    toolMessages.clear()
    return messages.some((message, index) => message !== state.messages[index]) ? { messages } : {}
  }
  function finishToolMessages(status?: "cancelled" | "failed") {
    const patch = finishToolState(status)
    if (patch.messages) publish(patch)
  }
  function hostTurnActive(snapshot = state.snapshot) {
    return (
      snapshot?.status === "prompting" ||
      snapshot?.status === "cancelling" ||
      hasPendingQuestion(snapshot)
    )
  }
  function hasPendingQuestion(snapshot = state.snapshot) {
    const canWait = snapshot?.status === "ready" || snapshot?.status === "prompting"
    return canWait && (questions.size > 0 || snapshot.questionStatus === "pending")
  }
  function hasUnansweredQuestion() {
    return hasPendingQuestion() || state.snapshot?.questionStatus === "paused"
  }
  function questionAnswerValid(
    question: AssistantQuestion,
    answers: Record<string, string> | null,
  ) {
    return (
      assistantQuestionResponseSchema.shape.answers.safeParse(answers).success &&
      (answers === null || assistantQuestionAnswersMatch(question, answers))
    )
  }
  function interruptedWorkCanContinue() {
    return !hasUnansweredQuestion() && (state.busy || hostTurnActive() || promptInFlight)
  }
  function clearTurnState(status = terminalToolStatus): Partial<ChatState> {
    permissions.clear()
    questions.clear()
    const patch = finishToolState(status)
    terminalToolStatus = undefined
    return { ...patch, permission: null, question: null }
  }
  function completeTurn(stopReason: string) {
    resetRecoveryBudget()
    terminalToolStatus =
      stopReason === "cancelled" ? "cancelled" : stopReason === "error" ? "failed" : undefined
    // A predecessor RPC can complete while the same session still owns a continuation.
    const active = hostTurnActive()
    publish({
      ...(!active ? { ...clearTurnState(), busy: false } : {}),
      ...(stopReason === "cancelled" ? { queuePaused: true } : {}),
    })
    save()
  }
  function receiveQuestion(
    event: Extract<AssistantEvent, { type: "question" | "question-resolved" }>,
  ) {
    if (event.type === "question") questions.set(event.question.requestId, event.question)
    else questions.delete(event.requestId)
    publish({
      question: questions.values().next().value ?? null,
      ...(event.type === "question-resolved" && event.reason && event.reason !== "answered"
        ? { queuePaused: true }
        : {}),
    })
  }
  function receiveError(code: AssistantErrorCode) {
    if (recovery) {
      recordRecoveryFailure(code)
      return
    }
    if (canRecoverTerminalEvent() && ["agent-exited", "timeout", "stale-session"].includes(code)) {
      beginRecovery(code)
      return
    }
    if (!activePrompt?.continued) terminalToolStatus = "failed"
    publish({
      ...(!hostTurnActive() ? { ...clearTurnState(), busy: false } : {}),
      error: code,
      queuePaused: true,
    })
    save()
  }
  function recordRecoveryFailure(code: AssistantErrorCode) {
    if (!recovery || state.recovery?.status !== "retrying") return
    recovery.failure ??= code
    automationWait?.abort()
  }
  function dispatchEvent(event: AssistantEvent) {
    switch (event.type) {
      case "snapshot":
        acceptSnapshot(event.snapshot)
        break
      case "text":
        append("assistant", event.text)
        break
      case "thought":
        append("thought", event.text)
        break
      case "tool":
        updateTool(event)
        break
      case "permission":
        permissions.set(event.requestId, event)
        publish(permissionState())
        break
      case "permission-resolved":
        removePermission(event.requestId)
        break
      case "completed":
        completeTurn(event.stopReason)
        break
      case "error":
        receiveError(event.code)
        break
    }
  }
  function event(event: AssistantEvent) {
    if (!acceptsEvent(event)) return
    if (event.type === "snapshot") snapshotEpoch += 1
    if (event.type === "question" || event.type === "question-resolved") receiveQuestion(event)
    else dispatchEvent(event)
  }
  function isCurrent(at: number) {
    return !disposed && generation === at
  }
  function acceptResult(result: AssistantResult) {
    if (result.ok) acceptSnapshot(result.value)
    else publish({ error: result.code })
  }
  async function run(action: () => Promise<AssistantResult>) {
    const at = generation
    const snapshotAt = snapshotEpoch
    try {
      const result = await action()
      if (isCurrent(at) && (!result.ok || snapshotEpoch === snapshotAt)) acceptResult(result)
      return result
    } catch {
      if (generation === at) publish({ error: "request-failed" })
      return { ok: false, code: "request-failed" } as const
    }
  }
  function beginDisconnect() {
    cancelRecovery()
    automaticRecoveryAllowed = false
    checkpoints?.clearPreview()
    const current = scope()
    const at = ++generation
    numericalJobs.reset()
    activeControl = null
    connecting = null
    if (!activePrompt?.continued) restoreQueued(activePrompt?.queuedPrompt)
    steering?.settle()
    if (current) ignoredTokens.add(current.sessionToken)
    permissions.clear()
    questions.clear()
    finishToolMessages("cancelled")
    publish({
      snapshot: null,
      busy: false,
      connecting: false,
      permission: null,
      question: null,
      queuePaused: queued.length > 0,
      supportsActiveSteer: false,
      steerStartedNewTurn: false,
      recovery: null,
    })
    save()
    const done = (
      current ? bridge.disconnect(current).catch(() => undefined) : Promise.resolve()
    ).finally(() => {
      if (isCurrent(at) && !steering) return checkpoints?.finish()
    })
    return { at, done }
  }
  async function disconnect() {
    await beginDisconnect().done
  }
  function matchingResume(configuration: AssistantAgent) {
    if (!agentSession) return undefined
    return JSON.stringify(agentSession.agent) === JSON.stringify(configuration)
      ? agentSession.sessionId
      : undefined
  }
  async function discardConnection(result: AssistantResult) {
    if (result.ok) await bridge.disconnect({ projectId, sessionToken: result.value.sessionToken })
  }
  function automationReady() {
    if (!automation) return true
    const value = automation.getSnapshot()
    return value.connected && !value.recoveryBlocked
  }
  function chatAccessReady(value: ChatState) {
    return automationReady() && !value.connecting && !value.recovery
  }
  function stoppedStartup(automatic: boolean) {
    return automatic && automation?.getSnapshot().recoveryBlocked === true
  }
  function resumeAuthorizedRecovery(wasBlocked: boolean, blocked: boolean | undefined) {
    if (wasBlocked && !blocked && (connecting !== null || state.snapshot?.status === "ready"))
      automaticRecoveryAllowed = true
  }
  async function ensureAutomationConnection(at: number, automatic: boolean) {
    if (!automation) return isCurrent(at)
    if (!isCurrent(at)) return false
    const controller = new AbortController()
    automationWait?.abort()
    automationWait = controller
    try {
      return (
        (await automation.ensureConnected({ automatic, signal: controller.signal })) &&
        isCurrent(at) &&
        automationReady()
      )
    } catch {
      return false
    } finally {
      if (automationWait === controller) automationWait = undefined
    }
  }
  async function receiveConnection(
    at: number,
    result: AssistantResult,
    automatic: boolean,
    access?: Promise<boolean>,
  ) {
    if (!isCurrent(at)) {
      await discardConnection(result)
      return false
    }
    acceptResult(result)
    if (!result.ok || result.value.status !== "ready") {
      automationWait?.abort()
      return false
    }
    if (stoppedStartup(automatic)) {
      // Keep ACP metadata available for explicit Enable AI; Stop still withholds the grant.
      automaticRecoveryAllowed = false
      return false
    }
    if (
      (await (access ?? ensureAutomationConnection(at, automatic))) &&
      isCurrent(at) &&
      automationReady()
    )
      return true
    await rejectConnectionAccess(at)
    return false
  }
  async function rejectConnectionAccess(at: number) {
    if (!isCurrent(at)) return
    await disconnect()
    if (generation === at + 1) publish({ error: "request-failed" })
  }
  function finishConnecting(at: number) {
    if (connecting === at) connecting = null
    if (isCurrent(at)) publish({ connecting: false })
  }
  function connectionBlocked() {
    return disposed || resettingHistory || connecting !== null || state.busy
  }
  function discardMissingResume(at: number, automatic: boolean, result: AssistantResult) {
    if (automatic || result.ok || result.code !== "session-unavailable" || !isCurrent(at))
      return false
    // Only deliberate Connect may replace definitively missing context; never replay a prompt.
    agentSession = undefined
    agentSessionOwned = true
    save()
    const current = scope()
    if (current) ignoredTokens.add(current.sessionToken)
    publish({ snapshot: null, error: null })
    return true
  }
  async function openAgentConnection(
    at: number,
    configuration: AssistantAgent,
    jevCredentials: AssistantJevCredentials | undefined,
    automatic: boolean,
  ) {
    agent = configuration
    automaticRecoveryAllowed = !stoppedStartup(automatic)
    recoveryAttempt = 0
    publish({ configured: true, agentId: agentPresetId(configuration) })
    const resume = matchingResume(configuration)
    if (agentSession && !resume) {
      agentSession = undefined
      agentSessionOwned = true
      save()
    }
    // Clear an earlier Stop at explicit Connect, before ACP startup can publish discovery.
    let access = automatic ? undefined : ensureAutomationConnection(at, false)
    let result = await bridge.connect({
      projectId,
      agent: configuration,
      ...(jevCredentials ? { jevCredentials } : {}),
      ...(resume ? { resumeSessionId: resume } : {}),
    })
    if (resume && discardMissingResume(at, automatic, result)) {
      access = ensureAutomationConnection(at, false)
      result = await bridge.connect({
        projectId,
        agent: configuration,
        ...(jevCredentials ? { jevCredentials } : {}),
      })
    }
    const connected = await receiveConnection(at, result, automatic, access)
    recoverConnectFailure(at, result, automatic)
    return connected
  }
  async function connect(
    configuration: AssistantAgent,
    jevCredentials?: AssistantJevCredentials,
    options: { automatic?: boolean } = {},
  ): Promise<boolean> {
    if (connectionBlocked()) return false
    const { at, done } = beginDisconnect()
    if (!isCurrent(at)) return false
    connecting = at
    publish({ connecting: true, error: null })
    try {
      await Promise.all([done, history.ready])
      if (!isCurrent(at)) return false
      return await openAgentConnection(
        at,
        configuration,
        jevCredentials,
        options.automatic === true,
      )
    } catch {
      if (isCurrent(at)) beginRecovery("request-failed")
      return false
    } finally {
      finishConnecting(at)
    }
  }
  function recoverConnectFailure(at: number, result: AssistantResult, automatic: boolean) {
    if (!isCurrent(at) || result.ok) return
    // An explicit launch failure needs an editable executable, not a locked retry countdown.
    if (!automatic && result.code === "launch-failed") return
    beginRecovery(result.code)
  }
  function cancelRecovery() {
    clearHealthyIdleTimer()
    if (recoveryTimer) clearTimeout(recoveryTimer)
    recoveryTimer = undefined
    automationWait?.abort()
    automationWait = undefined
    recovery = null
  }
  function recoveryRetryable(code: AssistantErrorCode) {
    return [
      "agent-exited",
      "timeout",
      "stale-session",
      "request-failed",
      "launch-failed",
      "initialization-failed",
    ].includes(code)
  }
  function failRecovery(code: AssistantErrorCode) {
    if (!recovery) return
    if (recoveryTimer) clearTimeout(recoveryTimer)
    recoveryTimer = undefined
    automationWait?.abort()
    publish({
      ...clearTurnState("failed"),
      snapshot: state.snapshot && {
        ...state.snapshot,
        status:
          state.snapshot.status === "authentication-required" ? "authentication-required" : "error",
      },
      recovery: recoveryFeedback("failed", recoveryAttempt),
      connecting: false,
      busy: false,
      error: code,
      queuePaused: true,
    })
    save()
    settleCheckpoints()
  }
  function scheduleRecovery(code: AssistantErrorCode) {
    if (!recovery || disposed || !automaticRecoveryAllowed) return
    if (!recoveryRetryable(code) || recoveryAttempt >= 5) {
      failRecovery(code)
      return
    }
    const owner = recovery
    publish({
      recovery: recoveryFeedback("retrying", recoveryAttempt + 1),
      connecting: true,
      error: null,
    })
    if (recovery !== owner || !automaticRecoveryAllowed) return
    recoveryTimer = setTimeout(
      () => {
        recoveryTimer = undefined
        void attemptRecovery(owner).catch(() => {
          if (recovery === owner && canRecover(owner.at)) failRecovery("request-failed")
        })
      },
      Math.min(5000 * 2 ** recoveryAttempt, 60_000),
    )
  }
  function recoveryFeedback(
    status: "retrying" | "failed",
    attempt: number,
  ): NonNullable<ChatState["recovery"]> {
    const model = automation?.getSnapshot()
    const base = { status, attempt }
    return model && (model.recovering || model.recoveryFailed)
      ? {
          ...base,
          automation: {
            attempt: model.recoveryAttempt ?? 0,
            failed: model.recoveryFailed === true,
          },
        }
      : base
  }
  function refreshRecoveryFeedback() {
    if (state.recovery)
      publish({ recovery: recoveryFeedback(state.recovery.status, state.recovery.attempt) })
  }
  function beginRecovery(code: AssistantErrorCode) {
    if (recovery || !agent || !automaticRecoveryAllowed || disposed) return
    clearHealthyIdleTimer()
    automationWait?.abort()
    const previous = state.snapshot
    const owner = captureRecoveryOwner(agent)
    clearInterruptedTurn()
    if (!isCurrent(owner.at)) return
    recovery = owner
    publish({
      ...clearTurnState("failed"),
      busy: owner.interrupted,
      supportsActiveSteer: false,
      steeringQueuedId: null,
    })
    if (!recoveryRetryable(code)) failRecovery(code)
    else if (requiresUnsupportedResume(owner, previous)) failRecovery("unsupported")
    else scheduleRecovery(code)
  }
  function captureRecoveryOwner(configuration: AssistantAgent) {
    const previous = state.snapshot
    const current = scope()
    const unanswered = hasUnansweredQuestion()
    const interrupted = interruptedWorkCanContinue()
    const resumeSessionId = matchingResume(configuration) ?? previous?.sessionId ?? undefined
    const at = ++generation
    numericalJobs.reset()
    if (current) ignoredTokens.add(current.sessionToken)
    return {
      at,
      agent: assistantAgentSchema.parse(configuration),
      interrupted,
      queuePaused: state.queuePaused || unanswered,
      resumeSessionId,
      failure: undefined,
      shutdown: current ? bridge.disconnect(current).catch(() => undefined) : Promise.resolve(),
    }
  }
  function requiresUnsupportedResume(
    owner: NonNullable<typeof recovery>,
    previous: AssistantSnapshot | null,
  ) {
    return (
      (owner.interrupted || previous?.sessionId) && (!owner.resumeSessionId || !previous?.canResume)
    )
  }
  function clearInterruptedTurn() {
    // A sent prompt or steer has an unknown outcome. Never put it back in the send queue.
    if (steering) {
      removeQueuedPrompt(steering.item)
      settleSteerCheckpoint(steering, false)
      steering.settle()
      steering = null
    }
    activeControl = null
    activePrompt = null
    promptInFlight = false
    connecting = null
  }
  async function attemptRecovery(owner: NonNullable<typeof recovery>) {
    if (recovery !== owner || !canRecover(owner.at)) return
    recoveryAttempt += 1
    owner.failure = undefined
    connecting = owner.at
    let result: AssistantResult
    try {
      await owner.shutdown
      if (!isCurrent(owner.at)) return
      result = await bridge.connect({
        projectId,
        agent: owner.agent,
        ...(owner.resumeSessionId ? { resumeSessionId: owner.resumeSessionId } : {}),
      })
    } catch {
      result = { ok: false, code: "request-failed" }
    }
    if (!canRecover(owner.at) || recovery !== owner) {
      await discardConnection(result)
      return
    }
    connecting = null
    if (!result.ok) {
      scheduleRecovery(result.code)
      return
    }
    await restoreConnection(owner, result.value)
  }
  async function restoreConnection(
    owner: NonNullable<typeof recovery>,
    snapshot: AssistantSnapshot,
  ) {
    acceptSnapshot(snapshot)
    const error = recoveryConnectionError(owner, snapshot)
    if (error) {
      failRecovery(error)
      return
    }
    // Model retries can expire while ACP is still loading its session and MCP client.
    const reconciled =
      (await retryAutomationRecovery(true)) &&
      (await ensureAutomationConnection(owner.at, true)) &&
      (!owner.interrupted || (await reconcileRecovery(owner.at)))
    if (!canRecover(owner.at) || recovery !== owner) return
    if (owner.failure) {
      retryBrokenRecovery(owner, owner.failure)
      return
    }
    if (!reconciled) {
      failRecovery("request-failed")
      return
    }
    resumeRecoveredTurn(owner, snapshot)
  }
  function retryBrokenRecovery(owner: NonNullable<typeof recovery>, code: AssistantErrorCode) {
    if (recoveryRetryable(code)) {
      const current = scope()
      if (current) {
        ignoredTokens.add(current.sessionToken)
        owner.shutdown = bridge.disconnect(current).catch(() => undefined)
      }
    }
    scheduleRecovery(code)
  }
  function resumeRecoveredTurn(owner: NonNullable<typeof recovery>, snapshot: AssistantSnapshot) {
    rememberSession(snapshot)
    recovery = null
    publish({
      recovery: null,
      connecting: false,
      busy: owner.interrupted,
      error: null,
      queuePaused: owner.queuePaused,
      supportsActiveSteer: snapshot.canSteer === true && typeof bridge.steer === "function",
    })
    if (owner.interrupted) {
      if (!continueInterruptedTurn()) {
        recovery = owner
        failRecovery("request-failed")
      }
    } else {
      resetAfterHealthyIdle(owner.at)
      settleCheckpoints()
      drainQueue()
    }
  }
  function clearHealthyIdleTimer() {
    if (healthyIdleTimer) clearTimeout(healthyIdleTimer)
    healthyIdleTimer = undefined
  }
  function resetRecoveryBudget() {
    clearHealthyIdleTimer()
    recoveryAttempt = 0
  }
  function resetAfterHealthyIdle(at: number) {
    clearHealthyIdleTimer()
    healthyIdleTimer = setTimeout(() => {
      healthyIdleTimer = undefined
      if (isCurrent(at) && !recovery && state.snapshot?.status === "ready") recoveryAttempt = 0
    }, 30_000)
  }
  function recoveryConnectionError(
    owner: NonNullable<typeof recovery>,
    snapshot: AssistantSnapshot,
  ): AssistantErrorCode | null {
    if (snapshot.status !== "ready")
      return snapshot.status === "authentication-required"
        ? "authentication-required"
        : "protocol-error"
    if (owner.resumeSessionId && snapshot.sessionId !== owner.resumeSessionId)
      return "stale-session"
    return null
  }
  async function retryAutomationRecovery(automatic = false) {
    return automation?.getSnapshot().recoveryFailed ? automation.retryRecovery({ automatic }) : true
  }
  function failAutomationRecovery() {
    if (recovery && connecting === null && !recoveryTimer) failRecovery("request-failed")
  }
  function manualRecoveryCurrent(owner: NonNullable<typeof recovery>) {
    return recovery === owner && isCurrent(owner.at) && state.recovery?.status === "failed"
  }
  function canRecover(at: number) {
    return isCurrent(at) && automaticRecoveryAllowed && state.recovery?.status === "retrying"
  }
  async function reconcileRecovery(at: number) {
    if (!isCurrent(at)) return false
    if (!checkpointHost) return true
    const port = checkpointHost.open()
    if (!port) return false
    const revision = await port.settleAccepted()
    if (revision === null || !port.isSettled() || !isCurrent(at)) return false
    // A continuation is a new ACP turn with a baseline bound to the recovered actor.
    await checkpoints?.finish()
    return isCurrent(at)
  }
  function continueInterruptedTurn() {
    // This is a new normal ACP turn in the loaded session, never a replay of the interrupted RPC.
    return launchPrompt(
      "The connection interrupted the previous turn. Continue its remaining work in this resumed session. First read model_info and list_recoverable_drafts, then inspect the authoritative saved revision and any listed semantic intent. An earlier CAD request may have completed without a response: reconcile its outcome before doing anything else. Recoverable intent is unapplied work, not a saved change. Only when its committed base still matches, explicitly call restore_draft to adopt the needed intent as a new draft attributed to your current actor; preview and commit through the ordinary validated path. Never repeat an uncertain mutation or reapply an already completed change. If its outcome cannot be determined, stop and explain the uncertainty. Save small usable validated milestones before lengthy work. Respect the user's latest instructions and finish only the remaining work.",
      [],
      undefined,
      true,
    )
  }
  function validPrompt(text: string, attachments: readonly AssistantAttachment[]) {
    if (state.switchingChat) return null
    const current = scope()
    if (!current || disposed) return null
    const parsed = assistantPromptSchema.safeParse({ ...current, text, attachments })
    if (!parsed.success) {
      publish({ error: "invalid-request" })
      return null
    }
    const capabilities = state.snapshot?.attachmentCapabilities
    if (
      attachments.length &&
      (!capabilities || !assistantAttachmentsSupported(attachments, capabilities))
    ) {
      publish({ error: "unsupported" })
      return null
    }
    return parsed.data
  }
  function publishQueue() {
    publish({
      queuedMessages: queued.map(({ id, text, attachments }) => ({
        id,
        text,
        attachments: attachments.map(({ id, name }) => ({ id, name })),
      })),
    })
  }
  function enqueue(text: string, attachments: readonly AssistantAttachment[] = []) {
    const parsed = validPrompt(text, attachments)
    if (!parsed) return false
    if (queued.length >= 8) {
      publish({ error: "queue-full" })
      return false
    }
    const bytes = JSON.stringify(queued).length + JSON.stringify(parsed.attachments).length
    if (bytes > 32 * 1024 * 1024) {
      publish({ error: "queue-full" })
      return false
    }
    queued.push({
      id: crypto.randomUUID(),
      text: parsed.text,
      attachments: parsed.attachments,
      started: false,
    })
    publishQueue()
    return true
  }
  function controlLocked() {
    return activeControl !== null || steering !== null
  }
  function modelTurnReady() {
    return (
      !numericalJobs.pending() &&
      !promptInFlight &&
      !hasPendingQuestion() &&
      state.snapshot?.status === "ready"
    )
  }
  function promptReady() {
    return (
      !recovery &&
      (!automation || !state.connecting) &&
      automationReady() &&
      !controlLocked() &&
      modelTurnReady()
    )
  }
  function removeQueuedPrompt(item: QueuedPrompt) {
    const index = queued.indexOf(item)
    if (index >= 0) queued.splice(index, 1)
    publishQueue()
  }
  function drainQueue() {
    const next = queued[0]
    if (!promptReady()) return
    if (state.busy || state.settlingCheckpoint || state.queuePaused) return
    if (!next) {
      continueNumericalJob()
      return
    }
    if (!validPrompt(next.text, next.attachments)) {
      publish({ queuePaused: true })
      return
    }
    launchPrompt(next.text, next.attachments, next)
  }
  function restoreQueued(item: QueuedPrompt | undefined, transcript = activePrompt?.transcript) {
    if (!item || queued.includes(item)) return
    if (transcript) publish({ messages: transcript })
    queued.unshift(item)
    publishQueue()
  }
  function recordPrompt(
    text: string,
    attachments: readonly AssistantAttachment[],
    queuedPrompt?: QueuedPrompt,
    historyTailId?: string | null,
  ) {
    if (queuedPrompt?.started) return
    const message: ChatMessage = {
      id: crypto.randomUUID(),
      role: "user",
      text,
      ...(attachments.length
        ? { attachments: attachments.map(({ id, name }) => ({ id, name })) }
        : {}),
    }
    const messages = [...state.messages]
    const position =
      historyTailId === null ? 0 : messages.findIndex(({ id }) => id === historyTailId) + 1
    if (historyTailId !== undefined && (historyTailId === null || position > 0))
      messages.splice(position, 0, message)
    else messages.push(message)
    publish({ messages: retainChatMessages(messages) })
    save()
    if (queuedPrompt) queuedPrompt.started = true
    return message
  }
  async function awaitSteerReceipt(turn: PromptTurn) {
    const claim = steering
    if (claim?.prompt === turn) await claim.settled
  }
  function recoverFailedPrompt(turn: PromptTurn) {
    if (turn.continued) return
    restoreQueued(turn.queuedPrompt, turn.transcript)
    if (!hostTurnActive()) finishToolMessages("failed")
  }
  async function finishPrompt(turn: PromptTurn, at: number, result: AssistantResult) {
    if (!result.ok) await awaitSteerReceipt(turn)
    if (!isCurrent(at)) return
    if (
      !result.ok &&
      automaticRecoveryAllowed &&
      ["agent-exited", "timeout", "stale-session"].includes(result.code)
    ) {
      beginRecovery(result.code)
      return
    }
    if (result.ok) resetRecoveryBudget()
    if (!result.ok) recoverFailedPrompt(turn)
    publish({
      busy: hostTurnActive(),
      ...(!result.ok ? { queuePaused: true } : {}),
    })
    save()
  }
  function launchPrompt(
    text: string,
    attachments: readonly AssistantAttachment[],
    queuedPrompt?: QueuedPrompt,
    recoveryContinuation = false,
  ) {
    const current = scope()
    if (!current || !promptReady()) return false
    // Existing jobs belong to their initiating turn, never a newly attached conversation.
    refreshNumericalJobs()
    if (checkpoints && !checkpoints.begin(queuedPrompt?.id ?? crypto.randomUUID())) {
      publish({ queuePaused: true })
      return false
    }
    const at = generation
    const turn: PromptTurn = { queuedPrompt, transcript: null, continued: false }
    activePrompt = turn
    automaticRecoveryAllowed = true
    terminalToolStatus = undefined
    promptInFlight = true
    if (queuedPrompt) removeQueuedPrompt(queuedPrompt)
    publish({ busy: true, error: null })
    toolMessages.clear()
    recordTurnPrompt(text, attachments, queuedPrompt, recoveryContinuation)
    turn.transcript = state.messages
    const complete = async () => {
      const result = await run(() =>
        bridge.prompt({ ...current, text, attachments: [...attachments] }),
      )
      await finishPrompt(turn, at, result)
    }
    void complete()
      .catch(() => {
        if (isCurrent(at)) {
          if (!hostTurnActive()) finishToolMessages("failed")
          publish({ error: "request-failed", busy: hostTurnActive(), queuePaused: true })
          save()
        }
      })
      .finally(() => {
        if (activePrompt !== turn) return
        promptInFlight = false
        activePrompt = null
        settleCheckpoints()
        drainQueue()
      })
    return true
  }
  function recordTurnPrompt(
    text: string,
    attachments: readonly AssistantAttachment[],
    item: QueuedPrompt | undefined,
    internal: boolean,
  ) {
    if (!internal) recordPrompt(text, attachments, item)
  }
  function queuedSteeringReady() {
    return (
      !hasUnansweredQuestion() &&
      !controlLocked() &&
      state.busy &&
      state.snapshot?.status === "prompting"
    )
  }
  function prepareQueuedSteer(id: string) {
    if (!queuedSteeringReady()) return null
    const request = bridge.steer
    if (!state.supportsActiveSteer || !request) {
      publish({ error: "unsupported" })
      return null
    }
    const item = queued.find((candidate) => candidate.id === id)
    if (!item) return null
    const parsed = validPrompt(item.text, item.attachments)
    return parsed ? { item, parsed, request } : null
  }
  function failQueuedSteer(at: number, error: AssistantErrorCode) {
    if (isCurrent(at)) publish({ error, queuePaused: true })
    return false
  }
  function settleSteerCheckpoint(claim: QueuedSteer, accepted: boolean) {
    if (!checkpoints || !claim.checkpoint) return
    if (accepted) checkpoints.acceptSteer(claim.checkpoint)
    else checkpoints.discardSteer(claim.checkpoint)
  }
  function confirmContinuation(claim: QueuedSteer) {
    const prompt = claim.prompt
    if (!prompt) return
    prompt.continued = true
    // Disconnect may have provisionally restored this exact original before the receipt arrived.
    if (prompt.queuedPrompt) removeQueuedPrompt(prompt.queuedPrompt)
  }
  function recordSteerDelivery(claim: QueuedSteer, outcome: "injected" | "startedNewTurn") {
    if (outcome === "startedNewTurn") confirmContinuation(claim)
    settleSteerCheckpoint(claim, true)
    const { item } = claim
    const message = recordPrompt(item.text, item.attachments, item, claim.historyTailId)
    if (message && claim.prompt?.transcript)
      claim.prompt.transcript = retainChatMessages([...claim.prompt.transcript, message])
    removeQueuedPrompt(item)
    if (isCurrent(claim.generation)) publish({ steerStartedNewTurn: outcome === "startedNewTurn" })
    save()
  }
  function receiveQueuedSteer(claim: QueuedSteer, result: AssistantResult) {
    if (disposed || steering !== claim) return false
    if (!result.ok || !result.steerOutcome) {
      settleSteerCheckpoint(claim, false)
      return failQueuedSteer(claim.generation, result.ok ? "protocol-error" : result.code)
    }
    recordSteerDelivery(claim, result.steerOutcome)
    return true
  }
  function releaseQueuedSteer(claim: QueuedSteer) {
    claim.settle()
    if (steering !== claim) return
    steering = null
    if (activeControl === claim.token) activeControl = null
    publish({ steeringQueuedId: null })
    settleCheckpoints()
    drainQueue()
  }
  async function steerQueued(id: string) {
    const prepared = prepareQueuedSteer(id)
    if (!prepared) return false
    const { item, parsed, request } = prepared
    const checkpoint = checkpoints?.begin(item.id, "steer") ?? null
    if (checkpoints && !checkpoint) return false
    let settle = () => {}
    const settled = new Promise<void>((resolve) => {
      settle = resolve
    })
    const claim = {
      item,
      token: Symbol("queued-steering"),
      generation,
      historyTailId: state.messages.at(-1)?.id ?? null,
      checkpoint,
      prompt: activePrompt,
      settled,
      settle,
    }
    steering = claim
    activeControl = claim.token
    publish({ steeringQueuedId: id, steerStartedNewTurn: false, error: null })
    try {
      const result = await request({ ...parsed, requestId: item.id })
      return receiveQueuedSteer(claim, result)
    } catch {
      if (checkpoint) checkpoints?.discardSteer(checkpoint)
      return failQueuedSteer(claim.generation, "request-failed")
    } finally {
      releaseQueuedSteer(claim)
    }
  }
  function releaseControl(token: symbol, resumeQueueAt?: number) {
    if (activeControl !== token) return
    activeControl = null
    publish({})
    if (resumeQueueAt !== undefined && isCurrent(resumeQueueAt)) drainQueue()
  }
  async function configure(action: () => Promise<AssistantResult>) {
    if (activeControl || state.busy || state.switchingChat || promptInFlight || disposed) return
    const token = Symbol("assistant-configuration")
    const at = generation
    activeControl = token
    publish({})
    try {
      const result = await run(action)
      if (isCurrent(at) && !result.ok) publish({ queuePaused: true })
    } finally {
      releaseControl(token, at)
    }
  }
  function canSwitchChat() {
    return (
      !numericalJobs.pending() &&
      !disposed &&
      !state.switchingChat &&
      !activeControl &&
      !queued.length &&
      !state.busy &&
      !promptInFlight &&
      !assistantCheckpointBusy(state)
    )
  }
  async function switchChat(targetId: string | null) {
    if (!canSwitchChat()) return false
    publish({ switchingChat: true })
    try {
      const { at, done } = beginDisconnect()
      await done
      if (!isCurrent(at)) return false
      resettingHistory = true
      const changed = await history.switchConversation(targetId, () => isCurrent(at))
      if (!isCurrent(at)) return false
      if (changed) {
        checkpoints?.clear()
        publish({ error: null })
      }
      resettingHistory = false
      if (agent) await connect(agent, undefined, { automatic: true })
      return changed
    } finally {
      resettingHistory = false
      publish({ switchingChat: false })
    }
  }
  return {
    getSnapshot: () => state,
    start() {
      if (unsubscribe) return
      disposed = false
      unsubscribe = bridge.onEvent(event)
      unsubscribeNumericalJobs = automation?.subscribeNumericalJobs?.(refreshNumericalJobs)
      refreshNumericalJobs()
      let wasRecoveryBlocked = automation?.getSnapshot().recoveryBlocked === true
      unsubscribeAutomation = automation?.subscribe(() => {
        const value = automation.getSnapshot()
        resumeAuthorizedRecovery(wasRecoveryBlocked, value.recoveryBlocked)
        wasRecoveryBlocked = value.recoveryBlocked === true
        publish({})
        if (value.recoveryBlocked && automaticRecoveryAllowed) void disconnect()
        else if (value.recoveryFailed) failAutomationRecovery()
        else if (value.recovering && !recovery && hostTurnActive() && automaticRecoveryAllowed)
          beginRecovery("request-failed")
        refreshRecoveryFeedback()
      })
    },
    subscribe(listener: () => void) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    connect,
    async testConnection(
      agent: AssistantAgent,
      credentials?: AssistantJevCredentials,
    ): Promise<AssistantConnectionTestResult> {
      const input = assistantConnectionTestSchema.safeParse({
        projectId,
        agent,
        jevCredentials: credentials,
      })
      if (!input.success) return { ok: false, code: "invalid-request", stage: "agent" }
      if (disposed) return { ok: false, code: "stale-session", stage: "agent" }
      if (!bridge.testConnection) return { ok: false, code: "unsupported", stage: "agent" }
      try {
        const result = assistantConnectionTestResultSchema.safeParse(
          await bridge.testConnection(input.data),
        )
        return result.success ? result.data : { ok: false, code: "protocol-error", stage: "agent" }
      } catch {
        return { ok: false, code: "request-failed", stage: "agent" }
      }
    },
    disconnect,
    async retryRecovery() {
      if (!recovery || state.recovery?.status !== "failed" || disposed) return false
      const owner = recovery
      if (!(await retryAutomationRecovery()) || !manualRecoveryCurrent(owner)) return false
      recoveryAttempt = 0
      automaticRecoveryAllowed = true
      publish({ busy: recovery.interrupted })
      scheduleRecovery("request-failed")
      return true
    },
    async send(text: string, attachments: readonly AssistantAttachment[] = []) {
      if (
        state.busy ||
        state.settlingCheckpoint ||
        promptInFlight ||
        activeControl ||
        queued.length
      )
        return enqueue(text, attachments)
      const parsed = validPrompt(text, attachments)
      return parsed ? launchPrompt(parsed.text, parsed.attachments) : false
    },
    async enqueue(text: string, attachments: readonly AssistantAttachment[] = []) {
      return enqueue(text, attachments)
    },
    steerQueued,
    async undoAgentChanges() {
      if (state.busy || state.switchingChat || promptInFlight || steering || activeControl)
        return false
      return checkpoints?.undo() ?? false
    },
    async applyDraft(operation: () => Promise<boolean>) {
      if (
        disposed ||
        state.busy ||
        state.switchingChat ||
        promptInFlight ||
        steering ||
        activeControl ||
        queued.length ||
        !checkpoints
      )
        return false
      try {
        return await checkpoints.applyDraft(operation, { retainActive: numericalJobs.pending() })
      } finally {
        settleCheckpoints()
      }
    },
    async viewBefore() {
      if (state.busy || state.switchingChat || promptInFlight || steering || activeControl)
        return false
      return checkpoints?.viewBefore() ?? false
    },
    removeQueued(id: string) {
      if (steering?.item.id === id) return
      const index = queued.findIndex((item) => item.id === id)
      if (index >= 0) queued.splice(index, 1)
      publishQueue()
    },
    async resumeQueue() {
      if (
        state.snapshot?.status !== "ready" ||
        promptInFlight ||
        activeControl ||
        hasPendingQuestion()
      )
        return false
      publish({ queuePaused: false })
      drainQueue()
      return true
    },
    async cancel() {
      numericalJobs.suppress()
      automation?.cancelNumericalJobs?.()
      automaticRecoveryAllowed = false
      if (recovery || connecting !== null) {
        await beginDisconnect().done
        return
      }
      checkpoints?.clearPreview()
      const current = scope()
      permissions.clear()
      questions.clear()
      finishToolMessages("cancelled")
      publish({ permission: null, question: null, queuePaused: true })
      save()
      if (current) await run(() => bridge.cancel(current))
    },
    async reset() {
      return switchChat(null)
    },
    openChat: (id: string) => switchChat(id),
    async respondPermission(allow: boolean) {
      const current = scope(),
        permission = state.permission
      if (current && permission) {
        const at = generation
        const result = await run(() =>
          bridge.respondPermission({ ...current, requestId: permission.requestId, allow }),
        )
        if (result.ok && generation === at) removePermission(permission.requestId)
      }
    },
    async respondQuestion(answers: Record<string, string> | null) {
      const current = scope(),
        question = state.question
      if (!current || !question) return false
      if (!questionAnswerValid(question, answers)) return false
      const at = generation
      const snapshotAt = snapshotEpoch
      try {
        const result = await bridge.respondQuestion({
          ...current,
          requestId: question.requestId,
          answers,
        })
        if (!isCurrent(at) || !result.ok) return false
        if (snapshotEpoch === snapshotAt) acceptSnapshot(result.value)
        receiveQuestion({
          ...current,
          type: "question-resolved",
          requestId: question.requestId,
          reason: answers === null ? "cancelled" : "answered",
        })
        return true
      } catch {
        return false
      }
    },
    async setMode(modeId: string) {
      const current = scope()
      if (current) await configure(() => bridge.setMode({ ...current, modeId }))
    },
    async setModel(modelId: string) {
      const current = scope()
      if (current) await configure(() => bridge.setModel({ ...current, modelId }))
    },
    async setConfigOption(configId: string, value: string) {
      const current = scope()
      if (current) await configure(() => bridge.setConfigOption({ ...current, configId, value }))
    },
    async authenticate(methodId: string) {
      const current = scope()
      if (!current || activeControl || state.switchingChat) return
      const owner = recovery
      const token = Symbol("assistant-authentication")
      const at = generation
      activeControl = token
      publish({})
      try {
        const result = await run(() => bridge.authenticate({ ...current, methodId }))
        if (
          owner &&
          recovery === owner &&
          isCurrent(at) &&
          result.ok &&
          result.value.status === "ready"
        ) {
          activeControl = null
          publish({ recovery: { attempt: recoveryAttempt, status: "retrying" }, connecting: true })
          await restoreConnection(owner, result.value)
        }
      } finally {
        releaseControl(token)
      }
    },
    async retryHistory() {
      if (state.busy || promptInFlight || steering || activeControl) return
      await history.retry()
    },
    flushHistory: () => history.flush(),
    dispose() {
      if (disposed) return
      const current = scope()
      cancelRecovery()
      automaticRecoveryAllowed = false
      unsubscribeNumericalJobs?.()
      unsubscribeNumericalJobs = undefined
      numericalJobs.reset()
      unsubscribeAutomation?.()
      unsubscribeAutomation = undefined
      steering?.settle()
      finishToolMessages("cancelled")
      save()
      checkpoints?.clear()
      disposed = true
      generation += 1
      connecting = null
      unsubscribe?.()
      unsubscribe = undefined
      permissions.clear()
      questions.clear()
      toolMessages.clear()
      state = {
        ...state,
        snapshot: null,
        projectAccessReady: false,
        busy: false,
        connecting: false,
        recovery: null,
        permission: null,
        question: null,
        queuePaused: queued.length > 0,
        supportsActiveSteer: false,
      }
      if (current) void bridge.disconnect(current).catch(() => undefined)
    },
  }
}
