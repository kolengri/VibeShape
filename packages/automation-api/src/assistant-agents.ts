import { z } from "zod"

export const assistantExternalAgentSchema = z.strictObject({
  command: z
    .string()
    .trim()
    .min(1)
    .max(4096)
    .refine((value) => !value.includes("\0")),
  args: z
    .array(
      z
        .string()
        .max(4096)
        .refine((value) => !value.includes("\0")),
    )
    .max(64),
})

export const assistantAgentPresets = [
  { id: "claude", command: "claude-agent-acp", args: [] },
  { id: "codex", command: "codex-acp", args: [] },
  { id: "opencode", command: "opencode", args: ["acp"] },
] as const

export const apiPresets = [
  { id: "ollama", endpoint: "http://localhost:11434/v1/chat/completions" },
  { id: "lmstudio", endpoint: "http://localhost:1234/v1/chat/completions" },
  { id: "openai", endpoint: "https://api.openai.com/v1/chat/completions" },
] as const

/** Only the editor document may contact the exact built-in Chat Completions endpoints. */
export function editorApiConnectionPolicy(policy: string) {
  return policy.replace(
    /connect-src ([^;]+)/,
    (_, sources: string) =>
      `connect-src ${sources} ${apiPresets.map(({ endpoint }) => endpoint).join(" ")}`,
  )
}
