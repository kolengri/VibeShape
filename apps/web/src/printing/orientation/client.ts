import type { OrientationRotation } from "@vibeshape/print-analysis/orientation"
import { type OrientationMessage, type OrientationResult, orientationResponse } from "./contract"
import { sameRotation } from "./model"

type Start = Extract<OrientationMessage, { type: "start" }>

function matchesPending(
  pending: OrientationMessage | null,
  result: Exclude<OrientationResult, { type: "failure" }>,
) {
  return (
    pending !== null &&
    (pending.type === "start") === (result.type === "ready") &&
    sameRotation(pending.rotation, result.estimate.rotation)
  )
}

/** One analysis per capture. While a request runs, only retain the latest drag target. */
export function runOrientationStudy(start: Start, receive: (message: OrientationResult) => void) {
  const worker = new Worker(new URL("./orientation.worker.ts", import.meta.url), { type: "module" })
  let closed = false
  let pending: OrientationMessage | null = start
  let target = start.rotation
  const stop = () => {
    closed = true
    worker.terminate()
  }
  function fail(limit = false) {
    if (closed) return
    stop()
    receive({ version: 1, type: "failure", limit })
  }
  function send(message: OrientationMessage) {
    try {
      worker.postMessage(message)
    } catch {
      fail()
    }
  }
  function evaluate(rotation: OrientationRotation) {
    target = rotation
    if (closed || pending) return
    pending = { version: 1, type: "manual", rotation }
    send(pending)
  }
  worker.onerror = worker.onmessageerror = () => fail()
  worker.onmessage = (event: MessageEvent<unknown>) => {
    if (closed) return
    const parsed = orientationResponse.safeParse(event.data)
    if (!parsed.success) return fail()
    const result = parsed.data
    if (result.type === "failure") return fail(result.limit)
    if (!matchesPending(pending, result)) return fail()
    pending = null
    const current = sameRotation(result.estimate.rotation, target)
    if (current || result.type === "ready") receive(result)
    if (!current) evaluate(target)
  }
  send(start)
  return { stop, evaluate }
}
