import { createPrintOrientationAnalysis } from "@vibeshape/print-analysis/orientation"
import { type OrientationResult, orientationRequest } from "./contract"

let study: ReturnType<typeof createPrintOrientationAnalysis> | undefined
function respond(message: OrientationResult) {
  self.postMessage(message)
}

function alternatives(analysis: NonNullable<typeof study>) {
  try {
    return analysis.search()
  } catch (error) {
    if (error instanceof Error && error.message === "print-analysis.no-stable-orientation")
      return null
    throw error
  }
}

self.onmessage = (event: MessageEvent<unknown>) => {
  try {
    const request = orientationRequest.parse(event.data)
    if (request.type === "start") {
      study = createPrintOrientationAnalysis(request.meshes, request.samples)
      respond({
        version: 2,
        type: "ready",
        search: alternatives(study),
        estimate: study.evaluate(request.rotation),
      })
    } else if (study) {
      respond({ version: 2, type: "manual", estimate: study.evaluate(request.rotation) })
    } else throw new Error("Missing print study.")
  } catch (error) {
    respond({
      version: 2,
      type: "failure",
      limit: error instanceof Error && error.message === "print-analysis.complexity-limit",
    })
  }
}
