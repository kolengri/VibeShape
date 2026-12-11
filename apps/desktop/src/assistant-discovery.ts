import { constants } from "node:fs"
import { access, open, stat } from "node:fs/promises"
import { homedir } from "node:os"
import { resolve } from "node:path"
import { assistantAgentAvailabilitySchema } from "@vibeshape/automation-api/assistant"
import {
  assistantAgentPresets,
  macosAssistantPath,
} from "@vibeshape/automation-api/assistant-agents"

async function executableFile(path: string) {
  try {
    if (!(await stat(path)).isFile()) return false
    await access(path, constants.X_OK)
    return true
  } catch {
    return false
  }
}

async function shebang(path: string) {
  try {
    const file = await open(path, constants.O_RDONLY | constants.O_NONBLOCK)
    try {
      if (!(await file.stat()).isFile()) return ""
      const buffer = Buffer.alloc(256)
      const { bytesRead } = await file.read(buffer, 0, buffer.length, 0)
      return buffer.toString("utf8", 0, bytesRead).split("\n", 1)[0] ?? ""
    } finally {
      await file.close()
    }
  } catch {
    return ""
  }
}

async function missingNode(
  path: string,
  searchPath: (command: string) => Promise<string | undefined>,
) {
  const header = await shebang(path)
  const envNode = /^#![ \t]*\/usr\/bin\/env[ \t]+(?:node[ \t]*$|-S[ \t]+node(?:[ \t]|$))/
  if (envNode.test(header)) return !(await searchPath("node"))
  const interpreter = /^#![ \t]*((?:\/[^ \t\r]*)?\/node)(?:[ \t]|$)/.exec(header)?.[1]
  return interpreter !== undefined && !(await executableFile(interpreter))
}

export async function discoverAssistantAgents(
  cwd: string,
  env = process.env,
  platform = process.platform,
) {
  const windows = platform === "win32"
  const pathKey = windows
    ? (Object.keys(env)
        .sort()
        .find((key) => key.toUpperCase() === "PATH") ?? "PATH")
    : "PATH"
  const searchPath =
    platform === "darwin"
      ? macosAssistantPath(env.HOME || homedir(), env)
      : (env[pathKey] ?? (windows ? "" : "/usr/bin:/bin"))
  const directories = searchPath.split(windows ? ";" : ":")
  async function find(command: string) {
    // The desktop process can launch native Windows executables without a shell.
    const name = windows ? `${command}.exe` : command
    for (const directory of directories) {
      if (windows && !directory) continue
      const path = resolve(cwd, directory, name)
      if (await executableFile(path)) return path
    }
    return undefined
  }

  const statuses = await Promise.all(
    assistantAgentPresets.map(async ({ id, command }) => {
      const path = await find(command)
      if (!path) return [id, id !== "opencode" && (await find(id)) ? "adapter-required" : "missing"]
      return [id, !windows && (await missingNode(path, find)) ? "node-required" : "installed"]
    }),
  )
  return assistantAgentAvailabilitySchema.parse(Object.fromEntries(statuses))
}
