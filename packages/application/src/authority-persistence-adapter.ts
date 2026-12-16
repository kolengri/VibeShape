import { applyVersionedDocumentCommand, reduceDocumentEvent } from "@vibeshape/domain"
import { canonicalJson } from "@vibeshape/domain/canonical-json"
import {
  authoredDocumentSnapshotSchema,
  type DocumentAuthoritySnapshot,
  documentAuthoritySnapshotSchema,
} from "@vibeshape/domain/document-v2"
import type { DocumentAuthorityEvent } from "@vibeshape/domain/document-v2-command-schemas"
import { promoteDocumentSnapshotV4 } from "@vibeshape/domain/document-v4"
import type { SourceAssetBlob } from "@vibeshape/domain/source-assets"
import { z } from "zod"
import {
  type AuthoredAuthoritySnapshot,
  authorityFailure,
  capturePartAllocations,
  documentAuthoredCommandRequestSchema,
  matchRuntimeProjection,
  modelProjection,
  type PartAllocationFactory,
  prepareAuthorityMetadataCommand,
  prepareAuthorityModelEvent,
  prepareAuthorityRestore,
  runtimeProjection,
} from "./authority-persistence-operations"
import { prepareAuthorityTransaction } from "./authority-transaction"
import { type DocumentHistoryCheckpoint, DocumentUndoHistory } from "./document-undo-history"
import { draftCommandFailure } from "./draft-validation-diagnostics"
import { matchesHistoryOperation } from "./history-mutation"
import {
  type DocumentAuthoredMetadataPort,
  type DocumentHistoryPort,
  type DocumentSemanticHistoryPort,
  documentHistoryRequestSchema,
  type PersistenceDraftValidationInput,
  type PersistentDocumentRepositoryPort,
  type SessionPortResult,
} from "./persistent-document-session"
import {
  createVersionedPersistenceAdapter,
  translateLegacyDocumentEvent,
  type VersionedCloseInput,
  type VersionedCommitInput,
  type VersionedDocumentRepositoryPort,
  type VersionedDraftInput,
  type VersionedRecoveryReport,
} from "./versioned-persistence-adapter"

export type AuthorityCommitInput = Readonly<
  Omit<VersionedCommitInput, "baseSnapshot" | "snapshot" | "event"> & {
    baseSnapshot: DocumentAuthoritySnapshot
    snapshot: DocumentAuthoritySnapshot
    event: DocumentAuthorityEvent
    assetBlobs?: readonly SourceAssetBlob[]
  }
>
export type AuthorityDraftInput = Readonly<
  Omit<VersionedDraftInput, "baseSnapshot" | "snapshot" | "events"> & {
    baseSnapshot: DocumentAuthoritySnapshot
    snapshot: DocumentAuthoritySnapshot
    events: readonly DocumentAuthorityEvent[]
    assetBlobs?: readonly SourceAssetBlob[]
  }
>
export type AuthorityRecoveryReport = Readonly<
  Omit<VersionedRecoveryReport, "snapshot"> & {
    snapshot: DocumentAuthoritySnapshot
  }
>
export type AuthorityDocumentRepositoryPort = VersionedDocumentRepositoryPort &
  Readonly<{
    commitAuthority: (input: AuthorityCommitInput) => Promise<SessionPortResult<unknown>>
    commitAuthorityDraft: (input: AuthorityDraftInput) => Promise<SessionPortResult<unknown>>
    recoverAuthority: (
      documentId: VersionedCloseInput["documentId"],
    ) => Promise<SessionPortResult<AuthorityRecoveryReport>>
    closeAuthorityCleanly: (input: VersionedCloseInput) => Promise<SessionPortResult<unknown>>
  }>

function checkpointContent(snapshot: AuthoredAuthoritySnapshot) {
  const {
    revision: _revision,
    updatedAt: _updatedAt,
    schemaVersion: _schema,
    ...content
  } = promoteDocumentSnapshotV4(snapshot)
  return canonicalJson({
    ...content,
    repairIntents: "repairIntents" in snapshot ? snapshot.repairIntents : [],
    suspendedParts: "repairIntents" in snapshot ? snapshot.suspendedParts : [],
    partAppearances: snapshot.schemaVersion === 6 ? snapshot.partAppearances : [],
    printPlates: snapshot.schemaVersion === 6 ? (snapshot.printPlates ?? []) : [],
  })
}

/** V0 remains disposable runtime data; all authored writes retain full authored authority. */
export function createAuthorityPersistenceAdapter(
  repository: AuthorityDocumentRepositoryPort,
  createPart: PartAllocationFactory,
  initialSnapshot: DocumentAuthoritySnapshot | null = null,
): PersistentDocumentRepositoryPort &
  Readonly<{
    readonly currentAuthoritySnapshot: DocumentAuthoritySnapshot | null
    authoredTransaction: DocumentAuthoredMetadataPort
    authoredMetadata: DocumentAuthoredMetadataPort
    history: DocumentHistoryPort
    semanticHistory: DocumentSemanticHistoryPort
    validateDraft: NonNullable<PersistentDocumentRepositoryPort["validateDraft"]>
  }> {
  let authority = initialSnapshot && initialSnapshot.schemaVersion !== 1 ? initialSnapshot : null
  let legacy = createVersionedPersistenceAdapter(
    repository,
    initialSnapshot?.schemaVersion === 1 ? initialSnapshot : null,
  )
  const history = new DocumentUndoHistory<AuthoredAuthoritySnapshot>(checkpointContent)
  const current = () => authority ?? legacy.currentV1Snapshot
  function historyPreview(target: AuthoredAuthoritySnapshot | null) {
    if (!target) return null
    const ownedTarget = documentAuthoritySnapshotSchema.parse(JSON.parse(canonicalJson(target)))
    const projected = runtimeProjection(ownedTarget)
    return projected.ok
      ? { targetRevision: target.revision, snapshot: projected.snapshot, authority: ownedTarget }
      : null
  }

  async function loadTarget(direction: "undo" | "redo", targetRevision?: number) {
    const documentId = authority?.id
    if (!documentId) return null
    try {
      return await history.loadTarget(direction, targetRevision, async (revision) => {
        const result = await repository.loadHistoryTarget?.(documentId, revision)
        if (!result?.ok) return null
        const parsed = authoredDocumentSnapshotSchema.safeParse(result.value)
        return parsed.success && parsed.data.id === documentId ? parsed.data : null
      })
    } catch {
      return null
    }
  }

  function prepareDraft(base: AuthoredAuthoritySnapshot, input: PersistenceDraftValidationInput) {
    const match = matchRuntimeProjection(base, input.baseSnapshot)
    if (match) return match
    let next = base
    const events: DocumentAuthorityEvent[] = []
    for (const [index, event] of input.events.entries()) {
      const translated = translateLegacyDocumentEvent(modelProjection(next), event)
      if ("ok" in translated)
        return {
          ok: false as const,
          diagnostic: draftCommandFailure(index, event, translated.diagnostic),
        }
      const result = prepareAuthorityModelEvent(next, translated, createPart)
      if (!result.ok)
        return {
          ok: false as const,
          diagnostic: draftCommandFailure(index, event, result.diagnostic),
        }
      next = result.snapshot
      events.push(result.event)
    }
    const resultMatch =
      base.schemaVersion === 5 || base.schemaVersion === 6
        ? matchLegacyCommitResult(input.baseSnapshot, input.events, input.snapshot)
        : matchRuntimeProjection(next, input.snapshot)
    if (resultMatch) return resultMatch
    return { ok: true as const, events, snapshot: next }
  }

  function acceptSavedAuthority(
    base: AuthoredAuthoritySnapshot | null,
    next: AuthoredAuthoritySnapshot,
    acceptHistory: () => void,
  ) {
    if (
      base?.schemaVersion !== next.schemaVersion &&
      next.schemaVersion !== 5 &&
      next.schemaVersion !== 6
    )
      history.clearUndoRedo()
    acceptHistory()
    authority = next
    if (!base) legacy = createVersionedPersistenceAdapter(repository)
    const projected = runtimeProjection(next)
    return projected.ok
      ? { ok: true as const, value: projected.snapshot }
      : authorityFailure("invalid-event", projected.diagnostic.message)
  }

  async function persist(
    input: AuthorityCommitInput,
    next: AuthoredAuthoritySnapshot,
    record = true,
    checkpoint?: DocumentHistoryCheckpoint,
  ) {
    if (authority && !history.permitsPublication(authority, next, [input.event.actor]))
      return authorityFailure(
        "checkpoint-budget-exceeded",
        "The model change exceeds the assistant checkpoint limit and was not saved.",
      )
    let result: SessionPortResult<unknown>
    try {
      result = await repository.commitAuthority({
        sessionId: input.sessionId,
        lease: input.lease,
        storedAt: input.storedAt,
        baseSnapshot: input.baseSnapshot,
        event: input.event,
        snapshot: input.snapshot,
        ...(checkpoint ? { checkpointRestore: true as const } : {}),
      })
    } catch {
      return authorityFailure("persistence-failed", "The authored document change was not saved.")
    }
    if (!result.ok) return result
    return acceptSavedAuthority(authority, next, () => {
      if (!authority) return
      if (checkpoint) history.acceptCheckpoint(checkpoint, authority)
      else if (record) history.record(authority, next, [input.event.actor])
      else history.observe(authority, next, [input.event.actor])
    })
  }

  async function mutateHistory(
    input: Parameters<DocumentSemanticHistoryPort["move"]>[0],
    operation: "move" | "insert",
  ) {
    if (!authority) {
      const apply = legacy.semanticHistory?.[operation]
      return apply
        ? apply(input)
        : authorityFailure("history-unavailable", "History mutation is unavailable.")
    }
    const base = authority
    const match = matchRuntimeProjection(base, input.baseSnapshot)
    if (match) return match
    const moved = applyVersionedDocumentCommand(modelProjection(base), input.command)
    if (!moved.ok || !matchesHistoryOperation(moved.event.type, operation))
      return authorityFailure("invalid-command", "The command is not a valid History move.")
    const result = prepareAuthorityModelEvent(base, moved.event, createPart)
    if (!result.ok) return authorityFailure(result.diagnostic.code, result.diagnostic.message)
    return persist(
      {
        ...input,
        storedAt: result.event.issuedAt,
        baseSnapshot: base,
        event: result.event,
        snapshot: result.snapshot,
      },
      result.snapshot,
    )
  }

  return {
    get currentAuthoritySnapshot() {
      return current()
    },
    authoredTransaction: {
      get snapshot() {
        return current()
      },
      async apply(input) {
        if (!authority)
          return authorityFailure(
            "invalid-command",
            "An authored transaction requires authored authority.",
          )
        const base = authority
        const match = matchRuntimeProjection(base, input.baseSnapshot)
        if (match) return match
        const prepared = prepareAuthorityTransaction(base, input.command, createPart)
        if (!prepared.ok) return prepared
        if (
          !history.permitsPublication(
            base,
            prepared.snapshot,
            prepared.events.map(({ actor }) => actor),
          )
        )
          return authorityFailure(
            "checkpoint-budget-exceeded",
            "The model change exceeds the assistant checkpoint limit and was not saved.",
          )
        let saved: SessionPortResult<unknown>
        try {
          saved = await repository.commitAuthorityDraft({
            sessionId: input.sessionId,
            lease: input.lease,
            baseSnapshot: base,
            snapshot: prepared.snapshot,
            events: prepared.events,
            assetBlobs: prepared.assetBlobs,
            transactionId: prepared.transactionId,
            storedAt: prepared.snapshot.updatedAt,
          })
        } catch (error) {
          const cause = z.object({ name: z.string(), message: z.string() }).safeParse(error)
          const message = "The authored transaction was not saved."
          return authorityFailure(
            "persistence-failed",
            cause.success
              ? `${message} ${cause.data.name}: ${cause.data.message}`.slice(0, 512)
              : message,
          )
        }
        if (!saved.ok) return saved
        return acceptSavedAuthority(base, prepared.snapshot, () => {
          history.record(
            prepared.historyBase,
            prepared.snapshot,
            prepared.events.map(({ actor }) => actor),
            base,
          )
        })
      },
    },
    authoredMetadata: {
      get snapshot() {
        return current()
      },
      async apply(input) {
        const base = current()
        if (!base) return authorityFailure("document-not-found", "The document does not exist.")
        const match = matchRuntimeProjection(base, input.baseSnapshot)
        if (match) return match
        const parsed = documentAuthoredCommandRequestSchema.safeParse(input.command)
        if (!parsed.success)
          return authorityFailure("invalid-command", "The authored metadata command is invalid.")
        const command =
          parsed.data.kind === "org.vibeshape.document.upgrade-v2"
            ? {
                ...parsed.data,
                payload: {
                  partAllocations: capturePartAllocations(modelProjection(base), [], createPart),
                },
              }
            : parsed.data
        const result = prepareAuthorityMetadataCommand(base, command, {}, createPart)
        if (!result.ok) return authorityFailure(result.diagnostic.code, result.diagnostic.message)
        return persist(
          {
            ...input,
            storedAt: result.event.issuedAt,
            baseSnapshot: base,
            event: result.event,
            snapshot: result.snapshot,
          },
          result.snapshot,
        )
      },
    },
    history: {
      get availability() {
        return authority
          ? history.availability
          : (legacy.history?.availability ?? { canUndo: false, canRedo: false })
      },
      async preview(direction, targetRevision) {
        if (!authority) return legacy.history?.preview?.(direction, targetRevision) ?? null
        return historyPreview(await loadTarget(direction, targetRevision))
      },
      async navigate(input) {
        if (!authority)
          return legacy.history
            ? legacy.history.navigate(input)
            : authorityFailure("history-unavailable", "History is unavailable.")
        const base = authority
        const match = matchRuntimeProjection(base, input.baseSnapshot)
        if (match) return match
        const parsed = documentHistoryRequestSchema.safeParse(input.request)
        if (!parsed.success)
          return authorityFailure("invalid-input", "The authored history request is invalid.")
        const result = prepareAuthorityRestore(
          base,
          parsed.data,
          await loadTarget(parsed.data.direction, parsed.data.targetRevision),
        )
        if (!result.ok) return result
        const saved = await persist(
          {
            ...input,
            storedAt: result.event.issuedAt,
            baseSnapshot: base,
            event: result.event,
            snapshot: result.snapshot,
          },
          result.snapshot,
          false,
        )
        if (saved.ok) history.accept(parsed.data.direction, parsed.data.targetRevision)
        return saved
      },
      checkpoints: {
        capture(acceptsActor) {
          return authority
            ? history.captureCheckpoint(
                authoredDocumentSnapshotSchema.parse(JSON.parse(canonicalJson(authority))),
                acceptsActor,
              )
            : (legacy.history?.checkpoints?.capture(acceptsActor) ?? null)
        },
        read(handle) {
          return authority
            ? history.checkpointState(handle, authority)
            : (legacy.history?.checkpoints?.read(handle) ?? null)
        },
        preview(handle) {
          return authority
            ? historyPreview(history.checkpointTarget(handle, authority))
            : (legacy.history?.checkpoints?.preview(handle) ?? null)
        },
        release(handle) {
          history.releaseCheckpoint(handle)
          legacy.history?.checkpoints?.release(handle)
        },
        seal(handle, revision) {
          return authority
            ? history.sealCheckpoint(handle, authority, revision)
            : (legacy.history?.checkpoints?.seal(handle, revision) ?? false)
        },
        async restore(input) {
          if (!authority)
            return (
              legacy.history?.checkpoints?.restore(input) ??
              authorityFailure("history-unavailable", "The internal checkpoint is unavailable.")
            )
          const base = authority
          const match = matchRuntimeProjection(base, input.baseSnapshot)
          if (match) return match
          const parsed = documentHistoryRequestSchema.safeParse(input.request)
          if (!parsed.success || parsed.data.direction !== "undo")
            return authorityFailure("invalid-input", "The internal checkpoint request is invalid.")
          const result = prepareAuthorityRestore(
            base,
            parsed.data,
            history.checkpointTarget(input.handle, base),
          )
          if (!result.ok) return result
          return persist(
            {
              ...input,
              storedAt: result.event.issuedAt,
              baseSnapshot: base,
              event: result.event,
              snapshot: result.snapshot,
            },
            result.snapshot,
            false,
            input.handle,
          )
        },
      },
    },
    semanticHistory: {
      get items() {
        return current()?.history ?? []
      },
      move: (input) => mutateHistory(input, "move"),
      insert: (input) => mutateHistory(input, "insert"),
    },
    get committedSnapshot() {
      const source = current()
      const projected = source ? runtimeProjection(source) : null
      return projected?.ok ? projected.snapshot : null
    },
    async commit(input) {
      if (!authority) return legacy.commit(input)
      const base = authority
      if (!input.baseSnapshot)
        return authorityFailure(
          "invalid-input",
          "An authored document requires an existing base snapshot.",
        )
      const match = matchRuntimeProjection(base, input.baseSnapshot)
      if (match) return match
      const translated = translateLegacyDocumentEvent(modelProjection(base), input.event)
      if ("ok" in translated) return translated
      const result = prepareAuthorityModelEvent(base, translated, createPart)
      if (!result.ok) return authorityFailure(result.diagnostic.code, result.diagnostic.message)
      const resultMatch =
        base.schemaVersion === 5 || base.schemaVersion === 6
          ? matchLegacyCommitResult(input.baseSnapshot, [input.event], input.snapshot)
          : matchRuntimeProjection(result.snapshot, input.snapshot)
      if (resultMatch) return resultMatch
      return persist(
        { ...input, baseSnapshot: base, event: result.event, snapshot: result.snapshot },
        result.snapshot,
      )
    },
    async validateDraft(input) {
      if (!authority) return legacy.validateDraft(input)
      const prepared = prepareDraft(authority, input)
      return prepared.ok ? { ok: true, value: undefined } : prepared
    },
    async commitDraft(input) {
      if (!authority) return legacy.commitDraft(input)
      const base = authority
      const prepared = prepareDraft(base, input)
      if (!prepared.ok) return prepared
      if (
        !history.permitsPublication(
          base,
          prepared.snapshot,
          prepared.events.map(({ actor }) => actor),
        )
      )
        return authorityFailure(
          "checkpoint-budget-exceeded",
          "The model change exceeds the assistant checkpoint limit and was not saved.",
        )
      let saved: SessionPortResult<unknown>
      try {
        saved = await repository.commitAuthorityDraft({
          ...input,
          baseSnapshot: base,
          events: prepared.events,
          snapshot: prepared.snapshot,
        })
      } catch {
        return authorityFailure("persistence-failed", "The authored draft was not saved.")
      }
      if (saved.ok) {
        history.record(
          base,
          prepared.snapshot,
          prepared.events.map(({ actor }) => actor),
        )
        authority = prepared.snapshot
      }
      return saved
    },
    async recover(documentId) {
      let result: SessionPortResult<AuthorityRecoveryReport>
      try {
        result = await repository.recoverAuthority(documentId)
      } catch {
        return authorityFailure(
          "persistence-failed",
          "The authored document could not be recovered.",
        )
      }
      if (!result.ok) return result
      const parsed = documentAuthoritySnapshotSchema.safeParse(result.value.snapshot)
      if (!parsed.success)
        return authorityFailure("invalid-recovered-document", "The recovered authority is invalid.")
      const projected = runtimeProjection(parsed.data)
      if (!projected.ok)
        return authorityFailure("invalid-recovered-document", projected.diagnostic.message)
      authority = parsed.data.schemaVersion !== 1 ? parsed.data : null
      legacy = createVersionedPersistenceAdapter(
        repository,
        parsed.data.schemaVersion === 1 ? parsed.data : null,
        result.value.lostRevisionCount === 0 ? result.value.navigation : undefined,
      )
      history.restore(result.value.lostRevisionCount === 0 ? result.value.navigation : undefined)
      return {
        ok: true,
        value: {
          ...result.value,
          snapshot: projected.snapshot,
          migration: {
            provenance: result.value.migration.migrationProvenance,
            diagnostic: result.value.migration.migrationDiagnostic,
            unavailableRecords: result.value.migration.unavailableRecords,
          },
        },
      }
    },
    async closeCleanly(input) {
      try {
        if (!authority) return await legacy.closeCleanly(input)
        return await repository.closeAuthorityCleanly(input)
      } catch {
        return authorityFailure(
          "persistence-failed",
          "The authored document could not close cleanly.",
        )
      } finally {
        history.clear()
        legacy = createVersionedPersistenceAdapter(repository, legacy.currentV1Snapshot)
      }
    },
  }
}

function matchLegacyCommitResult(
  base: import("@vibeshape/domain/document").DocumentSnapshot,
  events: readonly import("@vibeshape/domain/commands").DocumentEvent[],
  expected: import("@vibeshape/domain/document").DocumentSnapshot,
) {
  let snapshot = base
  for (const event of events) {
    const reduced = reduceDocumentEvent(snapshot, event)
    if (!reduced.ok)
      return authorityFailure(
        "invalid-event",
        "The committed runtime event does not reproduce its requested revision.",
      )
    snapshot = reduced.snapshot
  }
  return canonicalJson(snapshot) === canonicalJson(expected)
    ? null
    : authorityFailure("invalid-input", "The requested runtime snapshot does not match its events.")
}
