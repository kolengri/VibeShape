import { describe, expect, it } from "bun:test"
import {
  ASSISTANT_CONNECTION_TEST_CHANNEL,
  ASSISTANT_DISCOVER_AGENTS_CHANNEL,
  ASSISTANT_EVENT_CHANNEL,
  ASSISTANT_REQUEST_CHANNEL,
  type AssistantAgentAvailability,
  type AssistantBridge,
  type AssistantEvent,
} from "@vibeshape/automation-api/assistant"
import type { IpcMain, IpcMainInvokeEvent, IpcRendererEvent } from "electron"
import { registerAssistantIpc } from "./assistant-ipc"
import { exposeAssistantBridge } from "./assistant-preload"

const availability: AssistantAgentAvailability = {
  claude: "node-required",
  codex: "installed",
  opencode: "missing",
}

describe("native assistant IPC boundary", () => {
  it("checks the exact owned sender and strict request schema before calling the service", async () => {
    const owned = {} as IpcMainInvokeEvent
    const foreign = {} as IpcMainInvokeEvent
    let handler: Parameters<IpcMain["handle"]>[1] | undefined
    const removed: string[] = []
    let calls = 0
    const unregister = registerAssistantIpc({
      ipcMain: {
        handle(channel, listener) {
          if (channel === ASSISTANT_REQUEST_CHANNEL) handler = listener
        },
        removeHandler(channel) {
          removed.push(channel)
        },
      },
      isOwnedSender: (event) => event === owned,
      discoverAgents: async () => availability,
      service: {
        async testConnection() {
          return { ok: true, checks: ["agent"] }
        },
        async handle() {
          calls += 1
          return { ok: false, code: "stale-session" }
        },
        async close() {},
      },
    })
    if (!handler) throw new Error("Missing registered handler.")
    const request = {
      operation: "disconnect",
      input: { projectId: "project", sessionToken: "token" },
    }
    expect(await handler(foreign, request)).toEqual({ ok: false, code: "forbidden" })
    expect(await handler(owned, { ...request, unexpected: true })).toEqual({
      ok: false,
      code: "invalid-request",
    })
    expect(calls).toBe(0)
    expect(await handler(owned, request)).toEqual({ ok: false, code: "stale-session" })
    expect(calls).toBe(1)
    expect(
      await handler(foreign, {
        operation: "steer",
        input: {
          projectId: "project",
          sessionToken: "token",
          requestId: "queued",
          text: "Direction",
        },
      }),
    ).toEqual({ ok: false, code: "forbidden" })
    expect(calls).toBe(1)
    unregister()
    expect(removed).toEqual([
      ASSISTANT_REQUEST_CHANNEL,
      ASSISTANT_CONNECTION_TEST_CHANNEL,
      ASSISTANT_DISCOVER_AGENTS_CHANNEL,
    ])
  })

  it("only allows owned, argument-free discovery and returns exact preset statuses", async () => {
    const owned = {} as IpcMainInvokeEvent
    let handler: Parameters<IpcMain["handle"]>[1] | undefined
    let calls = 0
    let response: AssistantAgentAvailability = availability
    registerAssistantIpc({
      ipcMain: {
        handle(channel, listener) {
          if (channel === ASSISTANT_DISCOVER_AGENTS_CHANNEL) handler = listener
        },
        removeHandler() {},
      },
      isOwnedSender: (event) => event === owned,
      discoverAgents: async () => {
        calls += 1
        return response
      },
      service: {
        handle: async () => ({ ok: false, code: "request-failed" }),
        testConnection: async () => ({ ok: true, checks: ["agent"] }),
        close: async () => {},
      },
    })
    if (!handler) throw new Error("Missing discovery handler.")
    expect(await handler({} as IpcMainInvokeEvent)).toBeNull()
    expect(await handler(owned, { command: "/private/custom" })).toBeNull()
    expect(calls).toBe(0)
    expect(await handler(owned)).toEqual(availability)
    const extra = { ...availability, path: "/private/custom" }
    response = extra
    expect(await handler(owned)).toBeNull()
  })

  it("validates discovery replies and contains transport errors", async () => {
    let bridge: AssistantBridge | undefined
    let response: unknown = availability
    exposeAssistantBridge(
      { exposeInMainWorld: (_name, value) => (bridge = value) },
      {
        async invoke(channel, ...args) {
          expect(channel).toBe(ASSISTANT_DISCOVER_AGENTS_CHANNEL)
          expect(args).toEqual([])
          if (response instanceof Error) throw response
          return response
        },
        on() {},
        removeListener() {},
      },
    )
    if (!bridge?.discoverAgents) throw new Error("Missing exposed discovery.")
    expect(await bridge.discoverAgents()).toEqual(availability)
    response = { claude: "installed", codex: "missing" }
    expect(await bridge.discoverAgents()).toBeNull()
    response = new Error("private transport error")
    expect(await bridge.discoverAgents()).toBeNull()
  })

  it("exposes a narrow bridge and validates requests, responses and streamed events", async () => {
    let bridge: AssistantBridge | undefined
    let listener: ((event: IpcRendererEvent, payload: unknown) => void) | undefined
    let invoked = 0
    let removed = false
    let response: unknown = { secret: "malformed native response" }
    let forwarded: unknown
    exposeAssistantBridge(
      {
        exposeInMainWorld(name, value) {
          expect(name).toBe("vibeshapeAssistant")
          bridge = value
        },
      },
      {
        async invoke(channel, payload) {
          expect(channel).toBe(ASSISTANT_REQUEST_CHANNEL)
          invoked += 1
          forwarded = payload
          return response
        },
        on(channel, callback) {
          expect(channel).toBe(ASSISTANT_EVENT_CHANNEL)
          listener = callback
        },
        removeListener(channel, callback) {
          removed = channel === ASSISTANT_EVENT_CHANNEL && callback === listener
        },
      },
    )
    if (!bridge) throw new Error("Missing exposed bridge.")
    expect(Object.isFrozen(bridge)).toBe(true)
    expect(
      await bridge.connect({ projectId: "project", agent: { command: "", args: [] } }),
    ).toEqual({ ok: false, code: "invalid-request" })
    expect(invoked).toBe(0)
    expect(await bridge.cancel({ projectId: "project", sessionToken: "token" })).toEqual({
      ok: false,
      code: "protocol-error",
    })
    response = { ok: false, code: "agent-busy" }
    expect(await bridge.cancel({ projectId: "project", sessionToken: "token" })).toEqual({
      ok: false,
      code: "agent-busy",
    })
    if (!bridge.steer) throw new Error("Missing steering bridge.")
    const input = {
      projectId: "project",
      sessionToken: "token",
      requestId: "queued",
      text: "  Direction\n",
      attachments: [],
    }
    const value = {
      projectId: "project",
      sessionToken: "token",
      status: "prompting",
      canResume: false,
      canSteer: true,
      attachmentCapabilities: { text: true, images: true },
      authMethods: [],
      modes: [],
      models: [],
      configOptions: [],
      sessionId: "session",
      currentModeId: null,
      currentModelId: null,
    }
    const beforeInvalid = invoked
    expect(await bridge.steer({ ...input, requestId: "" })).toEqual({
      ok: false,
      code: "invalid-request",
    })
    expect(invoked).toBe(beforeInvalid)
    response = { ok: true, value }
    expect(await bridge.steer(input)).toEqual({ ok: false, code: "protocol-error" })
    response = { ok: true, value, steerOutcome: "startedNewTurn" }
    expect(await bridge.steer(input)).toMatchObject({
      ok: true,
      value,
      steerOutcome: "startedNewTurn",
    })
    expect(forwarded).toEqual({ operation: "steer", input })
    const events: AssistantEvent[] = []
    const unsubscribe = bridge.onEvent((event) => events.push(event))
    if (!listener) throw new Error("Missing registered listener.")
    const ipcEvent = {} as IpcRendererEvent
    listener(ipcEvent, { type: "text", text: "missing scope" })
    listener(ipcEvent, { projectId: "project", sessionToken: "token", type: "text", text: "Hello" })
    expect(events).toEqual([
      { projectId: "project", sessionToken: "token", type: "text", text: "Hello" },
    ])
    unsubscribe()
    expect(removed).toBe(true)
  })
})
