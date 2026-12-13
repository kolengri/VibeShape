import {
  ASSISTANT_CONNECTION_TEST_CHANNEL,
  ASSISTANT_DISCOVER_AGENTS_CHANNEL,
  ASSISTANT_EVENT_CHANNEL,
  ASSISTANT_REQUEST_CHANNEL,
  type AssistantBridge,
  type AssistantResult,
  assistantAgentAvailabilitySchema,
  assistantConnectionTestResultSchema,
  assistantConnectionTestSchema,
  assistantEventSchema,
  assistantRequestSchema,
  assistantResultSchema,
} from "@vibeshape/automation-api/assistant"
import type { ContextBridge, IpcRenderer, IpcRendererEvent } from "electron"

export function exposeAssistantBridge(
  contextBridge: Pick<ContextBridge, "exposeInMainWorld">,
  ipcRenderer: Pick<IpcRenderer, "invoke"> & {
    on(channel: string, listener: (event: IpcRendererEvent, payload: unknown) => void): unknown
    removeListener(
      channel: string,
      listener: (event: IpcRendererEvent, payload: unknown) => void,
    ): unknown
  },
) {
  async function invoke(request: unknown): Promise<AssistantResult> {
    const parsed = assistantRequestSchema.safeParse(request)
    if (!parsed.success) return { ok: false, code: "invalid-request" }
    try {
      const result = assistantResultSchema.safeParse(
        await ipcRenderer.invoke(ASSISTANT_REQUEST_CHANNEL, parsed.data),
      )
      if (!result.success) return { ok: false, code: "protocol-error" }
      if (parsed.data.operation === "steer" && result.data.ok && !result.data.steerOutcome)
        return { ok: false, code: "protocol-error" }
      return result.data
    } catch {
      return { ok: false, code: "request-failed" }
    }
  }
  const bridge: AssistantBridge = Object.freeze({
    protocolVersion: 1,
    async discoverAgents() {
      try {
        const result = assistantAgentAvailabilitySchema.safeParse(
          await ipcRenderer.invoke(ASSISTANT_DISCOVER_AGENTS_CHANNEL),
        )
        return result.success ? result.data : null
      } catch {
        return null
      }
    },
    connect: (input) => invoke({ operation: "connect", input }),
    async testConnection(input) {
      const parsed = assistantConnectionTestSchema.safeParse(input)
      if (!parsed.success) return { ok: false, code: "invalid-request", stage: "agent" }
      try {
        const result = assistantConnectionTestResultSchema.safeParse(
          await ipcRenderer.invoke(ASSISTANT_CONNECTION_TEST_CHANNEL, parsed.data),
        )
        return result.success ? result.data : { ok: false, code: "protocol-error", stage: "agent" }
      } catch {
        return { ok: false, code: "request-failed", stage: "agent" }
      }
    },
    suggestProjectName: (input) => invoke({ operation: "suggestProjectName", input }),
    cancelProjectName: (input) => invoke({ operation: "cancelProjectName", input }),
    prompt: (input) => invoke({ operation: "prompt", input }),
    steer: (input) => invoke({ operation: "steer", input }),
    cancel: (input) => invoke({ operation: "cancel", input }),
    disconnect: (input) => invoke({ operation: "disconnect", input }),
    respondPermission: (input) => invoke({ operation: "respondPermission", input }),
    setMode: (input) => invoke({ operation: "setMode", input }),
    setModel: (input) => invoke({ operation: "setModel", input }),
    setConfigOption: (input) => invoke({ operation: "setConfigOption", input }),
    respondQuestion: (input) => invoke({ operation: "respondQuestion", input }),
    authenticate: (input) => invoke({ operation: "authenticate", input }),
    onEvent(callback) {
      const listener = (_event: IpcRendererEvent, payload: unknown) => {
        const event = assistantEventSchema.safeParse(payload)
        if (event.success) callback(event.data)
      }
      ipcRenderer.on(ASSISTANT_EVENT_CHANNEL, listener)
      return () => ipcRenderer.removeListener(ASSISTANT_EVENT_CHANNEL, listener)
    },
  })
  contextBridge.exposeInMainWorld("vibeshapeAssistant", bridge)
}
