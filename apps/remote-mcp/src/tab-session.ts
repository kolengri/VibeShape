import { DurableObject } from "cloudflare:workers"
import { assemblyResultContextMatches } from "@vibeshape/automation-api/assembly-result-context"
import {
  binaryExportResultMatches,
  isLocalBinaryExport,
} from "@vibeshape/automation-api/binary-exports"
import { derivedReadResultContextMatches } from "@vibeshape/automation-api/derived-reads"
import { automationDraftInspectionViewSchema } from "@vibeshape/automation-api/draft-inspection"
import { draftInspectionMatches } from "@vibeshape/automation-api/draft-inspection-result"
import { historyMoveResultContextMatches } from "@vibeshape/automation-api/history-move-tools"
import { historyResultContextMatches } from "@vibeshape/automation-api/history-tools"
import { importResultMatches, isLocalImport } from "@vibeshape/automation-api/imports"
import { lightweightingResultContextMatches } from "@vibeshape/automation-api/lightweighting-tools"
import type { LocalOperation } from "@vibeshape/automation-api/local-tools"
import {
  designRecipeExportResultContextMatches,
  isLocalDraftInspection,
  isProjectOperation,
  localFailure,
  localToolOutputs,
  printReadinessResultContextMatches,
} from "@vibeshape/automation-api/local-tools"
import { measurementResultContextMatches } from "@vibeshape/automation-api/measurement-tools"
import { numericalJobResultContextMatches } from "@vibeshape/automation-api/numerical-jobs"
import {
  isLocalPlanarImport,
  planarImportResultMatches,
} from "@vibeshape/automation-api/planar-imports"
import { printOptimizationResultContextMatches } from "@vibeshape/automation-api/print-optimization-tools"
import { projectChatResultContextMatches } from "@vibeshape/automation-api/project-chat"
import { projectResultContextMatches } from "@vibeshape/automation-api/project-result-context"
import {
  dependenciesResultContextMatches,
  variableUsageResultContextMatches,
} from "@vibeshape/automation-api/queries"
import { quickLightweightingResultContextMatches } from "@vibeshape/automation-api/quick-lightweighting-tools"
import {
  REMOTE_MESSAGE_MAX_BYTES,
  REMOTE_SESSION_MAX_OPERATIONS,
  type RemoteClient,
  type RemoteGrant,
  remoteActorSchema,
  remoteBrowserMessageSchema,
  remoteClientSchema,
  remoteGrantSchema,
  remoteOperationSchema,
} from "@vibeshape/automation-api/remote-session"
import { renderPreviewResultContextMatches } from "@vibeshape/automation-api/render-preview"
import { surfaceTextureResultContextMatches } from "@vibeshape/automation-api/surface-texture-result-context"
import { z } from "zod"
import type { RemoteEnv } from "./environment"
import { digest, failure } from "./request-security"
import {
  type RuneRequest,
  runeRequestSchema,
  runeResultMessageSchema,
  validatedRuneResult,
} from "./rune-catalog"

const metadataSchema = z
  .object({
    id: z.string().uuid(),
    tokenHash: z.string().length(64),
    actor: remoteActorSchema,
    expiresAt: z.number().int().positive(),
    clientId: z.string().max(256).nullable(),
    revoked: z.boolean(),
    active: z.string().uuid().nullable(),
    activeKey: z.string().length(64).nullable().default(null),
    seen: z.array(z.string().length(64)).max(REMOTE_SESSION_MAX_OPERATIONS),
    window: z
      .object({ minute: z.number().int(), operations: z.number().int().nonnegative() })
      .strict(),
  })
  .strict()
type Metadata = z.infer<typeof metadataSchema>
type Work =
  | { edition: "legacy"; operation: LocalOperation }
  | { edition: "rune"; request: RuneRequest }
type Pending = {
  id: string
  work: Work
  resolve: (result: unknown) => void
}
type Consent = {
  id: string
  client: RemoteClient
  resolve: (approved: boolean) => void
  timer: ReturnType<typeof setTimeout>
}
const attachmentSchema = z
  .object({
    authenticated: z.boolean(),
    transitionReceiptAck: z.literal(true).optional(),
    runeCatalog: z.literal(true).optional(),
  })
  .strict()
type BrowserMessage = z.infer<typeof remoteBrowserMessageSchema>

function decodeMessage(data: string | ArrayBuffer, rune: boolean) {
  if (typeof data !== "string" || new TextEncoder().encode(data).length > REMOTE_MESSAGE_MAX_BYTES)
    throw new Error("Invalid browser message.")
  const raw: unknown = JSON.parse(data)
  return rune
    ? remoteBrowserMessageSchema.or(runeResultMessageSchema).parse(raw)
    : remoteBrowserMessageSchema.parse(raw)
}

function authoredResultContextMatches(
  operation: LocalOperation,
  result: { ok: boolean; value?: unknown },
  documentId?: string,
  actor?: unknown,
) {
  const matchers = [
    () => derivedReadResultContextMatches(operation, result, documentId, actor),
    () => numericalJobResultContextMatches(operation, result, documentId),
    () => renderPreviewResultContextMatches(operation, result),
    () => historyResultContextMatches(operation, result),
    () => historyMoveResultContextMatches(operation, result),
    () => measurementResultContextMatches(operation, result),
    () => printReadinessResultContextMatches(operation, result, documentId),
    () => designRecipeExportResultContextMatches(operation, result, documentId),
    () => assemblyResultContextMatches(operation, result),
    () => surfaceTextureResultContextMatches(operation, result),
    () => lightweightingResultContextMatches(operation, result),
    () => quickLightweightingResultContextMatches(operation, result),
    () => printOptimizationResultContextMatches(operation, result, documentId),
  ]
  for (const matches of matchers) {
    const matched = matches()
    if (matched !== null) return matched
  }
  return true
}

function draftInspectionResultMatches(
  operation: LocalOperation,
  result: { ok: boolean; value?: unknown },
) {
  if (!result.ok || !isLocalDraftInspection(operation)) return true
  const inspection = automationDraftInspectionViewSchema.parse(result.value)
  return draftInspectionMatches(operation, inspection, inspection.draft.documentId)
}

export class TabSession extends DurableObject<RemoteEnv> {
  private metadata: Metadata | null = null
  private pending: Pending | null = null
  private consent: Consent | null = null
  private handshakes = new Map<WebSocket, ReturnType<typeof setTimeout>>()

  constructor(ctx: DurableObjectState, env: RemoteEnv) {
    super(ctx, env)
    ctx.blockConcurrencyWhile(async () => {
      const saved = await ctx.storage.get<unknown>("session")
      this.metadata = saved === undefined ? null : metadataSchema.parse(saved)
      // Only the pending marker survives a restart. Its request is never reissued.
      if (this.metadata?.active || (this.metadata && this.metadata.expiresAt <= Date.now()))
        await this.revoke()
    })
  }

  // fallow-ignore-next-line unused-class-member -- Called through Cloudflare Durable Object RPC.
  async initialize(
    input: Omit<Metadata, "clientId" | "revoked" | "active" | "activeKey" | "seen" | "window">,
    editorOrigin = this.env.EDITOR_ORIGIN,
  ) {
    if (this.metadata) throw new Error("A tab session cannot be reinitialized.")
    this.metadata = metadataSchema.parse({
      ...input,
      clientId: null,
      revoked: false,
      active: null,
      activeKey: null,
      seen: [],
      window: { minute: Math.floor(Date.now() / 60_000), operations: 0 },
    })
    // Keep the existing session record readable by the preceding Worker version.
    await this.ctx.storage.put({ session: this.metadata, editorOrigin })
    await this.ctx.storage.setAlarm(input.expiresAt)
  }
  private save() {
    return this.ctx.storage.put("session", this.metadata)
  }
  private live() {
    return this.metadata !== null && !this.metadata.revoked && this.metadata.expiresAt > Date.now()
  }
  private async matchesEditor(origin: string | null) {
    const pairedOrigin = await this.ctx.storage.get<string>("editorOrigin")
    // Existing sessions were admitted exclusively by the original editor.
    return origin === (pairedOrigin ?? this.env.EDITOR_ORIGIN)
  }
  private browser() {
    return this.ctx
      .getWebSockets()
      .find(
        (socket) => attachmentSchema.safeParse(socket.deserializeAttachment()).data?.authenticated,
      )
  }
  private send(message: unknown) {
    const socket = this.browser()
    if (!socket) return false
    try {
      socket.send(JSON.stringify(message))
      return true
    } catch {
      return false
    }
  }

  // fallow-ignore-next-line unused-class-member -- Cloudflare dispatches the browser WebSocket upgrade.
  async fetch(request: Request) {
    if (!this.live()) return failure(410, "session_expired")
    if (!(await this.matchesEditor(request.headers.get("Origin"))))
      return failure(403, "untrusted_editor_origin")
    if (request.headers.get("Upgrade") !== "websocket") return failure(400, "websocket_required")
    if (this.ctx.getWebSockets().length >= 2 || this.browser())
      return failure(409, "browser_already_connected")
    const pair = new WebSocketPair()
    const server = pair[1]
    this.ctx.acceptWebSocket(server)
    server.serializeAttachment({ authenticated: false })
    // A bounded handshake deadline prevents unauthenticated sockets from occupying a tab.
    const handshake = setTimeout(() => {
      this.handshakes.delete(server)
      if (!attachmentSchema.safeParse(server.deserializeAttachment()).data?.authenticated)
        server.close(1008, "Authentication required.")
    }, 10_000)
    this.handshakes.set(server, handshake)
    return new Response(null, { status: 101, webSocket: pair[0] })
  }

  // fallow-ignore-next-line unused-class-member -- Called through Cloudflare Durable Object RPC.
  async authorize(input: RemoteClient) {
    const client = remoteClientSchema.parse(input)
    if (!this.live() || !this.metadata || this.metadata.clientId || this.consent || !this.browser())
      return false
    const id = crypto.randomUUID()
    return new Promise<boolean>((resolve) => {
      const timer = setTimeout(() => {
        if (this.consent?.id === id) {
          this.consent = null
          resolve(false)
          void this.revoke()
        }
      }, 90_000)
      this.consent = { id, client, resolve, timer }
      this.send({ type: "consent", requestId: id, client })
    })
  }

  isAuthorized(input: RemoteGrant) {
    return this.edition(input) !== null
  }

  edition(input: RemoteGrant) {
    const grant = remoteGrantSchema.parse(input)
    if (
      !this.live() ||
      this.metadata?.id !== grant.sessionId ||
      this.metadata.clientId !== grant.clientId
    )
      return null
    const socket = this.browser()
    if (!socket) return null
    return attachmentSchema.parse(socket.deserializeAttachment()).runeCatalog ? "rune" : "legacy"
  }

  // fallow-ignore-next-line unused-class-member -- mcpRequest calls this method through a Durable Object RPC stub.
  async invoke(input: RemoteGrant, requestKey: string, operationInput: unknown) {
    return this.dispatch(input, requestKey, {
      edition: "legacy",
      operation: remoteOperationSchema.parse(operationInput),
    })
  }

  // fallow-ignore-next-line unused-class-member -- Rune discovery and calls use this Durable Object RPC.
  async invokeRune(input: RemoteGrant, requestKey: string, request: RuneRequest) {
    return this.dispatch(input, requestKey, {
      edition: "rune",
      request: runeRequestSchema.parse(request),
    })
  }

  private async dispatch(input: RemoteGrant, requestKey: string, work: Work) {
    z.string().length(64).parse(requestKey)
    if (this.edition(input) !== work.edition || !this.metadata)
      return localFailure("session-revoked", "The paired browser session is unavailable.")
    const budgetError = this.operationBudget(this.metadata, requestKey)
    if (budgetError) return budgetError
    const id = crypto.randomUUID()
    const frame =
      work.edition === "rune"
        ? { type: "rune_work", requestId: id, request: work.request }
        : { type: "work", requestId: id, operation: work.operation }
    if (new TextEncoder().encode(JSON.stringify(frame)).byteLength > REMOTE_MESSAGE_MAX_BYTES)
      return localFailure("request-too-large", "The operation exceeds the remote message budget.")
    this.metadata.seen.push(requestKey)
    this.metadata.window.operations += 1
    this.metadata.active = id
    this.metadata.activeKey = requestKey
    await this.save()
    if (!this.live() || !this.browser()) {
      await this.revoke()
      return localFailure("session-revoked", "The browser session closed.")
    }
    const result = new Promise<unknown>((resolve) => {
      this.pending = { id, work, resolve }
    })
    if (!this.send(frame)) await this.revoke()
    return result
  }
  private operationBudget(metadata: Metadata, requestKey: string) {
    if (metadata.active || this.pending)
      return localFailure("session-busy", "Another browser operation is in progress.", true)
    if (metadata.seen.includes(requestKey))
      return localFailure(
        "request-already-dispatched",
        "This request was already dispatched. Inspect the current revision; it will not be replayed.",
      )
    if (metadata.seen.length >= REMOTE_SESSION_MAX_OPERATIONS)
      return localFailure("session-limit", "The session operation budget is exhausted. Pair again.")
    const minute = Math.floor(Date.now() / 60_000)
    if (metadata.window.minute !== minute) metadata.window = { minute, operations: 0 }
    if (metadata.window.operations >= 30)
      return localFailure(
        "session-rate-limit",
        "The session operation rate limit was reached.",
        true,
      )
    return null
  }

  // fallow-ignore-next-line unused-class-member -- Called through Cloudflare Durable Object RPC.
  async cancel() {
    await this.revoke()
  }
  // fallow-ignore-next-line unused-class-member -- Called through Cloudflare Durable Object RPC.
  async cancelRequest(input: RemoteGrant, requestKey: string) {
    z.string().length(64).parse(requestKey)
    if (!(await this.isAuthorized(input)) || !this.metadata?.active) return false
    if (this.metadata.activeKey !== requestKey) return false
    await this.revoke()
    return true
  }
  // fallow-ignore-next-line unused-class-member -- Called through Cloudflare Durable Object RPC.
  async revokeBrowser(token: string, origin: string | null = this.env.EDITOR_ORIGIN) {
    if (
      !this.metadata ||
      !(await this.matchesEditor(origin)) ||
      (await digest(token)) !== this.metadata.tokenHash
    )
      return false
    await this.revoke()
    return true
  }
  private async revoke() {
    if (!this.metadata) return
    this.metadata.revoked = true
    this.metadata.active = null
    this.metadata.activeKey = null
    if (this.pending) {
      this.pending.resolve(
        localFailure(
          "outcome-unknown",
          "The connection ended. Inspect the current document revision before making another change.",
        ),
      )
      this.pending = null
    }
    if (this.consent) {
      clearTimeout(this.consent.timer)
      this.consent.resolve(false)
      this.consent = null
    }
    for (const socket of this.ctx.getWebSockets()) {
      try {
        socket.send(JSON.stringify({ type: "revoked" }))
        socket.close(1000, "Session revoked.")
      } catch {
        /* Socket closure has no remaining authority. */
      }
    }
    await this.save()
    await this.env.ADMISSION.getByName("global").release(this.metadata.id)
  }

  // fallow-ignore-next-line unused-class-member -- Cloudflare dispatches hibernating WebSocket messages.
  async webSocketMessage(socket: WebSocket, data: string | ArrayBuffer) {
    if (!this.live()) {
      socket.close(1008, "Session expired.")
      return
    }
    const attachment = attachmentSchema.parse(socket.deserializeAttachment())
    try {
      const message = decodeMessage(
        data,
        attachment.authenticated && attachment.runeCatalog === true,
      )
      if (message.type === "rune_result") return await this.resolveRune(message)
      if (!attachment.authenticated) return await this.authenticate(socket, message)
      if (message.type === "consent") return await this.resolveConsent(message)
      if (message.type === "result") return await this.resolveResult(message)
      return await this.revoke()
    } catch {
      if (attachment.authenticated) await this.revoke()
      else socket.close(1008, "Invalid message.")
    }
  }
  private async authenticate(socket: WebSocket, message: BrowserMessage) {
    if (
      message.type !== "authenticate" ||
      !this.metadata ||
      (await digest(message.token)) !== this.metadata.tokenHash ||
      this.browser()
    ) {
      socket.close(1008, "Invalid authentication.")
      return
    }
    const handshake = this.handshakes.get(socket)
    if (handshake) clearTimeout(handshake)
    this.handshakes.delete(socket)
    socket.serializeAttachment({
      authenticated: true,
      ...(message.runeCatalog ? { runeCatalog: true } : {}),
      ...(message.transitionReceiptAck ? { transitionReceiptAck: true } : {}),
    })
    socket.send(
      JSON.stringify({
        type: "paired",
        sessionId: this.metadata.id,
        expiresAt: this.metadata.expiresAt,
      }),
    )
  }
  private async resolveConsent(message: Extract<BrowserMessage, { type: "consent" }>) {
    if (this.consent?.id !== message.requestId || !this.metadata) return this.revoke()
    const consent = this.consent
    this.consent = null
    clearTimeout(consent.timer)
    if (!message.approved) {
      consent.resolve(false)
      return this.revoke()
    }
    this.metadata.clientId = consent.client.clientId
    await this.save()
    if (!this.live() || !this.browser()) {
      consent.resolve(false)
      return this.revoke()
    }
    this.send({ type: "ready", actor: this.metadata.actor, expiresAt: this.metadata.expiresAt })
    consent.resolve(true)
  }
  private async resolveResult(message: Extract<BrowserMessage, { type: "result" }>) {
    if (
      this.pending?.id !== message.requestId ||
      this.pending.work.edition !== "legacy" ||
      this.pending.work.operation.tool !== message.tool ||
      !this.metadata
    )
      return this.revoke()
    const result = localToolOutputs[message.tool].parse(message.result)
    if (!this.operationResultMatches(this.pending.work.operation, result)) return this.revoke()
    return this.settle(this.pending, result, message.tool)
  }

  private async resolveRune(message: z.infer<typeof runeResultMessageSchema>) {
    const pending = this.pending
    if (!pending || pending.id !== message.requestId || pending.work.edition !== "rune")
      return this.revoke()
    const { request } = pending.work
    const result = validatedRuneResult(request, message.result)
    return this.settle(
      pending,
      result,
      request.kind === "call" ? request.operation.tool : undefined,
    )
  }

  private async settle(pending: Pending, result: { ok: boolean }, tool: string | undefined) {
    if (this.metadata?.active !== pending.id) return this.revoke()
    this.metadata.active = null
    this.metadata.activeKey = null
    return this.confirmResult(pending, result, tool)
  }
  private operationResultMatches(
    operation: LocalOperation,
    result: { ok: boolean; value?: unknown },
  ) {
    const { projectId: _projectId, ...command } = operation
    return (
      projectChatResultContextMatches(command, result, operation.projectId) &&
      dependenciesResultContextMatches(command, result, operation.projectId) !== false &&
      variableUsageResultContextMatches(command, result, operation.projectId) !== false &&
      (!isProjectOperation(command) || projectResultContextMatches(command, result)) &&
      authoredResultContextMatches(command, result, operation.projectId, this.metadata?.actor) &&
      this.transferResultMatches(result) &&
      draftInspectionResultMatches(command, result)
    )
  }
  private transferResultMatches(result: { ok: boolean; value?: unknown }) {
    const work = this.pending?.work
    const operation = work?.edition === "legacy" ? work.operation : undefined
    if (!operation || !result.ok) return true
    if (isLocalImport(operation)) return importResultMatches(operation, result.value)
    if (isLocalPlanarImport(operation)) return planarImportResultMatches(operation, result.value)
    return (
      !isLocalBinaryExport(operation) ||
      binaryExportResultMatches(operation, result.value, operation.projectId)
    )
  }
  private async confirmResult(pending: Pending, result: { ok: boolean }, tool: string | undefined) {
    // Keep ownership of the request until its completed ledger entry is durable.
    try {
      await this.save()
    } catch {
      return this.revoke()
    }
    if (this.pending !== pending || !this.live() || !this.browser()) return this.revoke()
    this.pending = null
    pending.resolve(result)
    if (result.ok && (tool === "create_project" || tool === "open_project"))
      await this.endProjectSession(pending.id)
  }
  private async endProjectSession(requestId: string) {
    if (attachmentSchema.parse(this.browser()?.deserializeAttachment()).transitionReceiptAck) {
      this.send({ type: "result_confirmed", requestId })
      await this.revoke()
    }
  }
  async webSocketClose(socket: WebSocket) {
    const handshake = this.handshakes.get(socket)
    if (handshake) clearTimeout(handshake)
    this.handshakes.delete(socket)
    if (attachmentSchema.safeParse(socket.deserializeAttachment()).data?.authenticated)
      await this.revoke()
  }
  // fallow-ignore-next-line unused-class-member -- Cloudflare dispatches hibernating WebSocket errors.
  async webSocketError(socket: WebSocket) {
    await this.webSocketClose(socket)
  }
  // fallow-ignore-next-line unused-class-member -- Cloudflare dispatches the persisted expiry alarm.
  async alarm() {
    await this.revoke()
    await this.ctx.storage.deleteAll()
  }
}
