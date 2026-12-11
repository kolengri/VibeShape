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

// Finder does not inherit local executable directories from an interactive shell.
export function macosAssistantPath(
  home: string,
  env: Readonly<Record<string, string | undefined>>,
) {
  const fnmDirectories = [
    env.FNM_DIR,
    env.XDG_DATA_HOME && `${env.XDG_DATA_HOME}/fnm`,
    `${home}/.local/share/fnm`,
    `${home}/Library/Application Support/fnm`,
  ]
  return [
    ...new Set([
      ...(env.PATH ?? "/usr/bin:/bin:/usr/sbin:/sbin").split(":"),
      `${home}/.local/bin`,
      `${home}/.bun/bin`,
      "/opt/homebrew/bin",
      "/usr/local/bin",
      ...fnmDirectories
        .filter((path) => path?.startsWith("/"))
        .map((path) => `${path}/aliases/default/bin`),
    ]),
  ].join(":")
}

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
