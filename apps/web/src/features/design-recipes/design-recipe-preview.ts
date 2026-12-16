import { type DesignRecipe, prepareDesignRecipeReplay } from "@vibeshape/application/design-recipes"
import { createDisposableDocumentPreview } from "@vibeshape/application/disposable-document-preview"
import { createDocumentWorkerSession } from "@vibeshape/document-worker/session"
import { projectDocumentSnapshotV1ToV0 } from "@vibeshape/domain"
import { documentV2MetadataCommandSchema } from "@vibeshape/domain/document-v2-command-schemas"
import { browserAuthoredUuid } from "../../document/authored-document-session"
import {
  commitAuthoredTransaction,
  getDocumentControllerState,
  materializeActiveDocumentSourceAssets,
} from "../../document/document-controller"
import { PRODUCT_MESH_POLICY } from "../../document/document-worker-settings"
import { templateFeaturesBuilt, templatePreviewDocument } from "./template-preview-scope"

export async function previewDesignRecipe(
  recipe: DesignRecipe,
  signal: AbortSignal,
  mode: "script" | "template" = "script",
) {
  const state = getDocumentControllerState()
  const target = state.authoredSnapshot
  if (state.status !== "ready" || !target || state.report?.mode !== "read-write")
    throw new Error("Open a writable design before replaying a recipe.")
  const prepared = prepareDesignRecipeReplay(
    recipe,
    target,
    {
      transactionId: browserAuthoredUuid(),
      issuedAt: new Date().toISOString(),
      actor: { type: "user", userId: null },
    },
    browserAuthoredUuid,
  )
  if (!prepared.ok) throw new Error(prepared.message)
  const projected = projectDocumentSnapshotV1ToV0(prepared.model)
  if (!projected.ok) throw new Error(projected.diagnostic.message)
  const preview = createDisposableDocumentPreview({
    mesh: PRODUCT_MESH_POLICY,
    retainRebuild: mode === "template",
    createRebuildPort: (id) =>
      createDocumentWorkerSession(id, {
        materializeSourceAssets: materializeActiveDocumentSourceAssets,
      }),
  })
  const cancel = () => preview.cancel()
  signal.addEventListener("abort", cancel, { once: true })
  try {
    if (signal.aborted) throw new Error("Recipe preview cancelled.")
    const input =
      mode === "template"
        ? templatePreviewDocument(projected.snapshot, prepared.recipe)
        : projected.snapshot
    const result = await preview.preview(input)
    if (!result.ok) throw new Error(`Recipe preview failed: ${result.code}.`)
    if (
      mode === "template" &&
      !templateFeaturesBuilt(prepared.recipe.features, result.evidence.features)
    )
      throw new Error("The generated features could not be rebuilt.")
    if (!result.valid)
      throw new Error(
        "The recipe produces failed or blocked geometry. Correct the script before applying.",
      )
    if (signal.aborted) throw new Error("Recipe preview cancelled.")
    const lastId = prepared.recipe.features.at(-1)?.id
    const output = result.rebuild?.geometry.find(({ featureId }) => featureId === lastId)?.geometry
    return { ...prepared, output, documentId: target.id, baseRevision: target.revision }
  } finally {
    signal.removeEventListener("abort", cancel)
    preview.dispose()
  }
}

export async function applyDesignRecipePreview(
  prepared: Awaited<ReturnType<typeof previewDesignRecipe>>,
  hideSourcePartId?: string,
) {
  const state = getDocumentControllerState()
  if (
    state.authoredSnapshot?.id !== prepared.documentId ||
    state.authoredSnapshot.revision !== prepared.baseRevision
  )
    throw new Error("The design changed after preview. Preview the script again.")
  const { transaction, baseRevision, documentId } = prepared
  const commands = [...transaction.commands]
  if (hideSourcePartId) {
    commands.push(
      documentV2MetadataCommandSchema.parse({
        commandId: browserAuthoredUuid(),
        documentId,
        issuedAt: new Date().toISOString(),
        baseRevision: baseRevision + commands.length,
        actor: { type: "user", userId: null },
        schemaVersion: 2,
        kind: "org.vibeshape.document.metadata-command",
        payload: { kind: "part.set-visibility", partId: hideSourcePartId, visible: false },
      }),
    )
  }
  const result = await commitAuthoredTransaction(baseRevision, { ...transaction, commands })
  if (!result.ok) throw new Error(result.diagnostic.message)
}
