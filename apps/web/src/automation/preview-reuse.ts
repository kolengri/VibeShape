import type {
  DisposableDocumentPreview,
  DisposableDocumentPreviewResult,
} from "@vibeshape/application/disposable-document-preview"
import type { DocumentSnapshot } from "@vibeshape/domain/document"

// Draft revisions can collide across branches. Match the entire validated JSON document, with
// a single retained result per automation session. The renderer copies buffers before drawing.
export function createPreviewReuse() {
  let retained: {
    key: string
    result: Extract<DisposableDocumentPreviewResult, { ok: true }>
  } | null = null
  let epoch = 0
  function clear() {
    epoch++
    retained = null
  }
  async function read(snapshot: DocumentSnapshot, preview: DisposableDocumentPreview) {
    const key = JSON.stringify(snapshot)
    if (retained?.key === key) return retained.result
    clear()
    const current = epoch
    const result = await preview.preview(snapshot)
    if (current === epoch && result.ok && result.valid && result.rebuild && key.length <= 2_000_000)
      retained = { key, result }
    return result
  }
  return { clear, read }
}
