export * from "./session-core"

import { createBrowserDocumentWorker } from "./browser-worker-startup-factory"
import { DocumentWorkerClient } from "./client-core"
import { kernelPrewarmWorkerName } from "./kernel-prewarm-worker-name"
import { DocumentWorkerSession, type DocumentWorkerSessionOptions } from "./session-core"

export function createDocumentWorkerSession(
  documentId: string,
  options: DocumentWorkerSessionOptions & { prewarmKernel?: boolean } = {},
) {
  const workerOptions = options.prewarmKernel ? { name: kernelPrewarmWorkerName } : undefined
  return new DocumentWorkerSession(
    documentId,
    () => new DocumentWorkerClient(createBrowserDocumentWorker(workerOptions)),
    options,
  )
}
