import "../../../../tests/unit/support/dom"
import { afterEach, expect, it, mock } from "bun:test"
import { documentIdSchema } from "@vibeshape/domain"
import { vi } from "../../../../tests/unit/support/bun-test"

const openProject = vi.fn()
const createWorker = vi.fn()
mock.module("@vibeshape/application/authority-document-session", () => ({
  openAuthorityDocumentSession: openProject,
}))
mock.module("@vibeshape/document-worker/session", () => ({
  createDocumentWorkerSession: createWorker,
}))

const { createDocumentControllerRuntime } = await import("./document-controller-runtime")
const documentId = documentIdSchema.parse("0195b5ac-b213-7f2c-9c33-67a36a7f21ad")

afterEach(() => {
  openProject.mockReset()
  createWorker.mockReset()
})

it.each(["rejected recovery", "missing project"] as const)(
  "starts a single project worker before recovery and releases it after %s",
  async (failure) => {
    const rebuild = vi.fn()
    const worker = { rebuild, terminate: vi.fn() }
    createWorker.mockReturnValue(worker)
    const recovery = Promise.withResolvers<unknown>()
    openProject.mockReturnValue(recovery.promise)

    const runtime = createDocumentControllerRuntime({ initialProject: { documentId } })
    const started = runtime.startDocumentController("Untitled")
    expect(openProject).toHaveBeenCalledTimes(1)
    expect(createWorker).toHaveBeenCalledTimes(1)
    expect(createWorker).toHaveBeenCalledWith(
      documentId,
      expect.objectContaining({ prewarmKernel: true }),
    )
    expect(rebuild).not.toHaveBeenCalled()
    expect(openProject.mock.calls[0]?.[0].createRebuildPort(documentId)).toBe(worker)
    if (failure === "rejected recovery") recovery.reject(new Error("Injected recovery failure."))
    else
      recovery.resolve({
        ok: false,
        diagnostic: {
          code: "persistence-failed",
          message: "The project could not be opened.",
          retryable: false,
          sourceCode: "document-not-found",
        },
      })
    await started
    expect(runtime.getDocumentControllerState().status).toBe("error")
    expect(createWorker).toHaveBeenCalledTimes(1)
    expect(worker.terminate).toHaveBeenCalledTimes(1)
  },
)

it("keeps library-only startup free of document workers", async () => {
  const runtime = createDocumentControllerRuntime({ initialProject: null })
  await runtime.startDocumentController("Untitled")
  expect(runtime.getDocumentControllerState().status).toBe("library")
  expect(openProject).not.toHaveBeenCalled()
  expect(createWorker).not.toHaveBeenCalled()
})
