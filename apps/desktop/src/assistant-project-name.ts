import { Readable, Writable } from "node:stream"
import * as acp from "@agentclientprotocol/sdk"
import {
  type ProjectNameContext,
  projectNamePrompt,
  suggestedNameSchema,
} from "@vibeshape/automation-api/assistant"
import type { AssistantServiceOptions } from "./assistant-service"
import {
  type AssistantProcessLaunch,
  killAssistantProcess,
  spawnAssistantProcess,
  waitForAssistantSpawn,
} from "./assistant-transport"

// Codex receives the project MCP descriptor at process startup. A second session on
// the chat transport would inherit that access, even with an empty server list.
export async function requestProjectName(
  options: AssistantServiceOptions,
  launch: AssistantProcessLaunch,
  modelId: string | null,
  context: ProjectNameContext,
  signal: AbortSignal,
) {
  signal.throwIfAborted()
  const failed = new AbortController()
  const stop = AbortSignal.any([
    signal,
    failed.signal,
    AbortSignal.timeout(options.promptTimeoutMs ?? 60_000),
  ])
  const child = spawnAssistantProcess({ ...options, ...launch }, () => failed.abort())
  let connection: acp.ClientConnection | undefined
  let sessionId: string | undefined
  let title = ""
  let messageId: string | null | undefined
  let textLength = 0
  const abort = () => connection?.close()
  stop.addEventListener("abort", abort, { once: true })
  try {
    await waitForAssistantSpawn(child)
    stop.throwIfAborted()
    connection = acp
      .client({ name: "vibeshape-project-name" })
      .onRequest(acp.methods.client.session.requestPermission, () => {
        failed.abort()
        return { outcome: { outcome: "cancelled" } }
      })
      .onNotification(acp.methods.client.session.update, ({ params }) => {
        if (!sessionId || params.sessionId !== sessionId) return
        const update = params.update
        if (update.sessionUpdate === "tool_call" || update.sessionUpdate === "tool_call_update")
          failed.abort()
        if (update.sessionUpdate !== "agent_message_chunk") return
        if (update.content.type !== "text" || textLength + update.content.text.length > 4096) {
          failed.abort()
          return
        }
        // Some adapters precede the answer with a separate diagnostic message.
        textLength += update.content.text.length
        if (update.messageId !== messageId) title = ""
        messageId = update.messageId
        title += update.content.text
      })
      .connect(
        acp.ndJsonStream(Writable.toWeb(child.stdin), Readable.toWeb(child.stdout), {
          maxMessageBytes: 512 * 1024,
        }),
      )
    const { agent } = connection
    const init = await agent.request(acp.methods.agent.initialize, {
      protocolVersion: acp.PROTOCOL_VERSION,
      clientInfo: { name: "vibeshape", version: options.applicationVersion },
      clientCapabilities: {},
    })
    if (init.protocolVersion !== acp.PROTOCOL_VERSION) throw new Error("Unsupported ACP version.")
    const session = await agent.request(acp.methods.agent.session.new, {
      cwd: options.cwd,
      mcpServers: [],
    })
    sessionId = session.sessionId
    if (!session.modes?.availableModes.some((mode) => mode.id === "read-only"))
      throw new Error("The agent does not offer read-only naming.")
    const model = session.configOptions?.find((option) => option.category === "model")
    if (modelId && model?.currentValue !== modelId) {
      if (!model) throw new Error("The connected model is unavailable.")
      const selected = await agent.request(acp.methods.agent.session.setConfigOption, {
        sessionId,
        configId: model.id,
        value: modelId,
      })
      if (
        !selected.configOptions.some(
          (option) => option.id === model.id && option.currentValue === modelId,
        )
      )
        throw new Error("The connected model changed.")
    }
    await agent.request(acp.methods.agent.session.setMode, { sessionId, modeId: "read-only" })
    stop.throwIfAborted()
    const result = await agent.request(acp.methods.agent.session.prompt, {
      sessionId,
      prompt: [{ type: "text", text: projectNamePrompt(context) }],
    })
    stop.throwIfAborted()
    if (result.stopReason !== "end_turn") throw new Error("Incomplete project name.")
    return suggestedNameSchema.parse(title)
  } finally {
    stop.removeEventListener("abort", abort)
    connection?.close()
    await killAssistantProcess(child)
  }
}
