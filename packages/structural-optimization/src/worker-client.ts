import { z } from "zod"
import type { StructuralOptimizationInput } from "./contract"
import type { DirectionalStressRequest } from "./directional-stress-contract"
import { StructuralOptimizationError } from "./errors"

const progressSchema = z
  .object({ type: z.literal("progress"), stage: z.enum(["loading", "solving"]) })
  .strict()

export type StructuralWorkerOptions = {
  signal?: AbortSignal
  runtimeBaseUrl?: string
  onProgress?: (stage: "loading" | "solving") => void
}

export function runStructuralWorker<T>(
  input: StructuralOptimizationInput | DirectionalStressRequest,
  options: StructuralWorkerOptions,
  solverResponse: z.ZodType<
    { ok: true; result: T } | { ok: false; error: { code: string; message: string } }
  >,
  validate: (result: T) => void,
): Promise<T> {
  if (options.signal?.aborted)
    return Promise.reject(new DOMException("Analysis canceled.", "AbortError"))
  const responseSchema = z
    .object({ type: z.literal("complete"), response: solverResponse })
    .strict()
  return new Promise((resolve, reject) => {
    let worker: Worker
    try {
      worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" })
    } catch {
      reject(
        new StructuralOptimizationError(
          "runtime-unavailable",
          "The analysis worker could not start.",
        ),
      )
      return
    }
    let settled = false
    const finish = (operation: () => void) => {
      if (settled) return
      settled = true
      options.signal?.removeEventListener("abort", abort)
      worker.terminate()
      operation()
    }
    const abort = () => finish(() => reject(new DOMException("Analysis canceled.", "AbortError")))
    options.signal?.addEventListener("abort", abort, { once: true })
    worker.onerror = () =>
      finish(() =>
        reject(
          new StructuralOptimizationError("runtime-unavailable", "The analysis worker failed."),
        ),
      )
    worker.onmessage = (event: MessageEvent<unknown>) => {
      if (settled) return
      const progress = progressSchema.safeParse(event.data)
      if (progress.success) {
        try {
          options.onProgress?.(progress.data.stage)
        } catch (error) {
          finish(() => reject(error))
        }
        return
      }
      finish(() => {
        try {
          const { response } = responseSchema.parse(event.data)
          if (!response.ok) {
            reject(new StructuralOptimizationError(response.error.code, response.error.message))
            return
          }
          validate(response.result)
          resolve(response.result)
        } catch (error) {
          reject(
            error instanceof StructuralOptimizationError
              ? error
              : new StructuralOptimizationError(
                  "invalid-result",
                  "The solver returned an invalid mesh or response.",
                ),
          )
        }
      })
    }
    worker.onmessageerror = () =>
      finish(() =>
        reject(
          new StructuralOptimizationError(
            "invalid-result",
            "The analysis response could not be decoded.",
          ),
        ),
      )
    try {
      worker.postMessage({
        input,
        runtimeBaseUrl:
          options.runtimeBaseUrl ?? new URL("structural-runtime/", document.baseURI).href,
      })
    } catch (error) {
      finish(() => reject(error))
    }
  })
}
