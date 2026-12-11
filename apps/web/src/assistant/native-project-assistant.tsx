import type { AssistantBridge, AssistantSnapshot } from "@vibeshape/automation-api/assistant"
import { useTranslations } from "@vibeshape/i18n"
import { useReportActivity } from "@vibeshape/ui/components/activity"
import { Button } from "@vibeshape/ui/components/button"
import { useEffect, useState, useSyncExternalStore } from "react"
import type { DocumentControllerState } from "../document/document-controller"
import { registerProjectActionGuard } from "../document/document-controller"
import { assistantCheckpointBusy } from "./assistant-checkpoints"
import type { AssistantComposerProps } from "./assistant-composer"
import { type AssistantDraftDisplay, useAssistantDraftDisplay } from "./assistant-draft-display"
import { AssistantPanel } from "./assistant-panel"
import { useAssistantToolHighlight } from "./assistant-tool-highlight"
import { agentPresets } from "./connection-presets"
import { NativeAgentConfiguration } from "./native-agent-configuration"
import type { createNativeChatController } from "./native-chat-controller"
import {
  getNativeProjectChatController,
  getNativeProjectChatRegistry,
} from "./native-project-chat-registry"
import { NativeSessionControls } from "./native-session-controls"

type NativeChat = ReturnType<typeof createNativeChatController>
type NativeChatState = ReturnType<NativeChat["getSnapshot"]>

export function NativeProjectAssistant({
  bridge,
  controller,
  open,
  onClose,
  onCaptureView,
}: {
  bridge: AssistantBridge
  controller: DocumentControllerState
  open: boolean
  onClose: () => void
} & Pick<AssistantComposerProps, "onCaptureView">) {
  const registry = getNativeProjectChatRegistry(bridge)
  const busy = useSyncExternalStore(registry.subscribe, registry.isBusy, registry.isBusy)
  useReportActivity(busy)
  const project = controller.report?.snapshot
  const draftDisplay = useAssistantDraftDisplay(controller)
  if (!project) return null
  return (
    <NativeProjectChat
      key={project.id}
      bridge={bridge}
      projectId={project.id}
      draftDisplay={draftDisplay}
      open={open}
      onClose={onClose}
      onCaptureView={onCaptureView}
    />
  )
}

function NativeProjectChat({
  bridge,
  projectId,
  draftDisplay,
  open,
  onClose,
  onCaptureView,
}: {
  bridge: AssistantBridge
  projectId: string
  draftDisplay?: AssistantDraftDisplay | undefined
  open: boolean
  onClose: () => void
} & Pick<AssistantComposerProps, "onCaptureView">) {
  const { chat, state, canSend, activeSteerTurn, historyBusy } = useNativeChat(projectId, bridge)
  const onToolHighlight = useAssistantToolHighlight(projectId)
  const error = useNativeChatError(state)
  const numericalBusy = numericalWorkPending(state)
  useReportActivity(numericalBusy)
  return (
    <AssistantPanel
      open={open}
      messages={state.messages}
      numericalJobs={state.numericalJobs}
      draftDisplay={draftDisplay}
      onToolHighlight={onToolHighlight}
      onApplyDraft={chat.applyDraft}
      busy={state.busy}
      canSend={canSend && !assistantCheckpointBusy(state)}
      connectionLabel={useConnectionLabel(state)}
      configurationRequired={
        !state.configured || (!state.snapshot && !state.connecting && !state.recovery)
      }
      canUndoAgentChanges={state.canUndoAgentChanges}
      undoingAgentChanges={state.undoingAgentChanges}
      viewingBefore={state.viewingBefore}
      preparingBefore={state.preparingBefore}
      onUndoAgentChanges={chat.undoAgentChanges}
      onViewBefore={chat.viewBefore}
      onClose={onClose}
      onCaptureView={onCaptureView}
      onSend={chat.send}
      onQueue={chat.enqueue}
      {...(state.snapshot ? { attachmentCapabilities: state.snapshot.attachmentCapabilities } : {})}
      question={state.question}
      onAnswer={chat.respondQuestion}
      queuedMessages={state.queuedMessages}
      queuePaused={state.queuePaused}
      onRemoveQueued={chat.removeQueued}
      supportsActiveSteer={state.supportsActiveSteer}
      activeSteerTurn={activeSteerTurn}
      steeringQueuedId={state.steeringQueuedId}
      onSteerQueued={chat.steerQueued}
      onResumeQueue={chat.resumeQueue}
      onCancel={chat.cancel}
      onReset={chat.reset}
      previousChats={state.previousChats}
      onOpenChat={chat.openChat}
      historyBusy={historyBusy}
      storageFailed={state.storageFailed}
      onRetryHistory={chat.retryHistory}
      error={error}
      configuration={<AgentConnection bridge={bridge} chat={chat} state={state} error={error} />}
      sessionControls={
        <>
          <NativeRecoveryControls chat={chat} state={state} />
          <AgentAuthentication chat={chat} snapshot={state.snapshot} />
          <NativeSessionControls
            chat={chat}
            snapshot={state.snapshot}
            busy={state.busy || numericalBusy || state.connecting}
          />
        </>
      }
      permission={<AgentPermission chat={chat} state={state} />}
    />
  )
}

function useNativeChat(projectId: string, bridge: AssistantBridge) {
  const [chat] = useState(() => getNativeProjectChatController(bridge, projectId))
  const state = useSyncExternalStore(chat.subscribe, chat.getSnapshot, chat.getSnapshot)
  useEffect(() => {
    chat.start()
  }, [chat])
  useEffect(
    () =>
      registerProjectActionGuard(() =>
        nativeProjectActionBlocked(chat.getSnapshot()) ? "automation-busy" : null,
      ),
    [chat],
  )
  const status = state.snapshot?.status
  const interactionBusy = nativeInteractionBusy(state)
  return {
    chat,
    state,
    canSend: !interactionBusy && nativeCanSend(state),
    activeSteerTurn: state.busy && status === "prompting",
    historyBusy: interactionBusy || state.controlBusy,
  }
}
function nativeCanSend(state: NativeChatState) {
  return state.projectAccessReady && (state.snapshot?.status === "ready" || state.busy)
}
function nativeInteractionBusy(state: NativeChatState) {
  return state.switchingChat || state.connecting || assistantCheckpointBusy(state)
}

function NativeRecoveryControls({ chat, state }: { chat: NativeChat; state: NativeChatState }) {
  const t = useTranslations("app.assistant")
  if (!state.recovery) return null
  const retrying = state.recovery.status === "retrying"
  return (
    <div className="flex min-w-0 flex-col items-start gap-2 px-1 text-xs text-muted-foreground">
      <NativeRecoveryStatus recovery={state.recovery} />
      <Button size="sm" variant="outline" onClick={retrying ? chat.disconnect : chat.retryRecovery}>
        {t(retrying ? "cancelReconnect" : "retryConnection")}
      </Button>
    </div>
  )
}
function NativeRecoveryStatus({
  recovery,
}: {
  recovery: NonNullable<NativeChatState["recovery"]>
}) {
  const t = useTranslations("app.assistant")
  if (recovery.automation) return <NativeAutomationRecoveryStatus recovery={recovery.automation} />
  return (
    <span role="status">
      {recovery.status === "retrying"
        ? t("reconnecting", { attempt: recovery.attempt, limit: 5 })
        : t("reconnectFailed", { attempts: recovery.attempt })}
    </span>
  )
}

function NativeAutomationRecoveryStatus({
  recovery,
}: {
  recovery: { attempt: number; failed: boolean }
}) {
  const t = useTranslations("app.assistant")
  return (
    <span role="status">
      {recovery.failed
        ? t("modelReconnectFailed", { attempts: recovery.attempt })
        : t("modelReconnecting", { attempt: recovery.attempt, limit: 5 })}
    </span>
  )
}

function nativeProjectActionBlocked(state: NativeChatState) {
  return (
    state.busy ||
    numericalWorkPending(state) ||
    state.controlBusy ||
    nativeInteractionBusy(state) ||
    state.queuedMessages.length > 0
  )
}

function numericalWorkPending(state: NativeChatState) {
  return state.numericalJobs.some((job) => job.status !== "completed")
}

function useConnectionLabel(state: NativeChatState) {
  const t = useTranslations("app.assistant")
  const id = state.agentId
  const status = state.connecting
    ? "connecting"
    : (state.snapshot?.status ?? (state.recovery ? "error" : "disconnected"))
  const label =
    status === "ready" && !state.projectAccessReady ? t("accessOff") : t(`status.${status}`)
  return id && id !== "choose"
    ? t("connectionLabel", { agent: t(`agents.${id}`), status: label })
    : label
}

function useNativeChatError(state: NativeChatState) {
  const t = useTranslations("app.assistant")
  if (state.checkpointError) return t(state.checkpointError)
  const preset = agentPresets.find(({ id }) => id === state.agentId)
  if (state.error === "launch-failed" && preset)
    return t("adapterFailed", { command: preset.command })
  return state.error ? t(`errors.${state.error}`) : null
}

function AgentConnection({
  error,
  chat,
  state,
  bridge,
}: {
  error: string | null
  chat: NativeChat
  state: NativeChatState
  bridge: AssistantBridge
}) {
  const snapshot = state.snapshot
  return (
    <NativeAgentConfiguration
      discoverAgents={bridge.discoverAgents}
      connectionError={error}
      chat={chat}
      connecting={state.connecting}
      connected={
        snapshot !== null &&
        ["ready", "prompting", "cancelling", "authentication-required"].includes(snapshot.status)
      }
    />
  )
}

function AgentAuthentication({
  chat,
  snapshot,
}: {
  chat: NativeChat
  snapshot: AssistantSnapshot | null
}) {
  const t = useTranslations("app.assistant")
  if (snapshot?.status !== "authentication-required") return null
  return (
    <>
      {snapshot.authMethods.map((method) => (
        <Button key={method.id} variant="outline" onClick={() => chat.authenticate(method.id)}>
          {t("authenticate", { method: method.name })}
        </Button>
      ))}
    </>
  )
}

function AgentPermission({ chat, state }: { chat: NativeChat; state: NativeChatState }) {
  const t = useTranslations("app.assistant")
  return (
    <>
      {state.permission && (
        <fieldset className="space-y-2 rounded-md border p-2">
          <legend className="sr-only">{t("permission")}</legend>
          <p className="text-sm">{state.permission.title}</p>
          <div className="flex gap-2">
            <Button size="sm" variant="outline" onClick={() => chat.respondPermission(false)}>
              {t("deny")}
            </Button>
            <Button
              size="sm"
              disabled={!state.permission.canAllow}
              onClick={() => chat.respondPermission(true)}
            >
              {t("allowOnce")}
            </Button>
          </div>
        </fieldset>
      )}
      {state.steerStartedNewTurn && (
        <p role="status" className="text-xs text-muted-foreground">
          {t("steerStartedNewTurn")}
        </p>
      )}
    </>
  )
}
