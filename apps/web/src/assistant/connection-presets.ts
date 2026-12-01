import type { AssistantAgent } from "@vibeshape/automation-api/assistant"
import { apiPresets, assistantAgentPresets } from "@vibeshape/automation-api/assistant-agents"

export { apiPresets }

export const agentPresets = assistantAgentPresets

export function agentPresetId(agent: AssistantAgent) {
  if ("kind" in agent) return "jev"
  return (
    agentPresets.find(
      (preset) =>
        preset.command === agent.command &&
        JSON.stringify(preset.args) === JSON.stringify(agent.args),
    )?.id ?? (agent.command ? "custom" : "choose")
  )
}

export function apiPresetId(endpoint: string) {
  return (
    apiPresets.find((preset) => preset.endpoint === endpoint)?.id ??
    (endpoint ? "custom" : "choose")
  )
}
