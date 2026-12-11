import { afterEach, describe, expect, it } from "bun:test"
import { access, mkdir, mkdtemp, rm, symlink, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { discoverAssistantAgents } from "./assistant-discovery"

const directories: string[] = []
afterEach(async () => {
  await Promise.all(directories.splice(0).map((path) => rm(path, { recursive: true, force: true })))
})

async function directory() {
  const root = await mkdtemp(join(tmpdir(), "vibeshape-agent-discovery-"))
  directories.push(root)
  return root
}

describe.skipIf(process.platform === "win32")("POSIX assistant availability", () => {
  it("checks explicit executables, symlinks and the selected script's Node runtime without running them", async () => {
    const root = await directory()
    const first = join(root, "first")
    const second = join(root, "second")
    await mkdir(first)
    await mkdir(second)
    await writeFile(join(first, "claude-agent-acp"), "not executable", { mode: 0o600 })
    await writeFile(join(first, "claude"), "#!/bin/sh\nexit 12\n", { mode: 0o700 })
    await writeFile(join(first, "codex"), "#!/bin/sh\nexit 12\n", { mode: 0o600 })
    await mkdir(join(first, "opencode"))
    const target = join(root, "entry.js")
    const receipt = join(root, "ran")
    await writeFile(
      target,
      `#!/usr/bin/env node\nrequire('node:fs').writeFileSync(${JSON.stringify(receipt)}, '')\n`,
      { mode: 0o700 },
    )
    await symlink(target, join(second, "opencode"))
    const env = { PATH: `${first}:${second}` }

    expect(await discoverAssistantAgents(root, env, "linux")).toEqual({
      claude: "adapter-required",
      codex: "missing",
      opencode: "node-required",
    })

    await symlink(process.execPath, join(second, "node"))
    await symlink(target, join(second, "claude-agent-acp"))
    expect(await discoverAssistantAgents(root, env, "linux")).toEqual({
      claude: "installed",
      codex: "missing",
      opencode: "installed",
    })

    await rm(join(first, "claude-agent-acp"))
    await writeFile(join(first, "claude-agent-acp"), `#!${root}/missing/node\n`, { mode: 0o700 })
    expect((await discoverAssistantAgents(root, env, "linux")).claude).toBe("node-required")
    await expect(access(receipt)).rejects.toMatchObject({ code: "ENOENT" })
  })
})

it("only claims native Windows PATH executables", async () => {
  const root = await directory()
  await writeFile(join(root, "claude.exe"), "fixture", { mode: 0o700 })
  await writeFile(join(root, "claude-agent-acp.cmd"), "fixture", { mode: 0o700 })
  await writeFile(join(root, "codex-acp.exe"), "fixture", { mode: 0o700 })
  expect(await discoverAssistantAgents(root, { Path: root }, "win32")).toEqual({
    claude: "adapter-required",
    codex: "installed",
    opencode: "missing",
  })
})
