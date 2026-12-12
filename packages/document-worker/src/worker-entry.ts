/// <reference lib="webworker" />

import { resolveSelectedEdgeCandidates } from "@vibeshape/application/selected-edge-resolution"
import { resolveShellOpeningCandidates } from "@vibeshape/application/shell-opening-resolution"
import { ReplicadGeometryEngine } from "@vibeshape/geometry-worker/engine"
import {
  createBrowserAssemblyConstraintSolvePort,
  createBrowserSketchSolvePort,
} from "@vibeshape/sketch-solver/browser"
import { kernelPrewarmWorkerName } from "./kernel-prewarm-worker-name"
import { createDocumentWorkerRuntime } from "./runtime"

const workerScope = self as DedicatedWorkerGlobalScope
const engine = new ReplicadGeometryEngine(
  resolveSelectedEdgeCandidates,
  resolveShellOpeningCandidates,
)
if (workerScope.name === kernelPrewarmWorkerName) {
  // The first real request joins initialization or retries it after a failed prewarm.
  void engine.initialize().catch(() => undefined)
}
let sketchSolvePortPromise: ReturnType<typeof createBrowserSketchSolvePort> | null = null
let assemblySolvePortPromise: ReturnType<typeof createBrowserAssemblyConstraintSolvePort> | null =
  null
const runtime = createDocumentWorkerRuntime(
  engine,
  {
    postMessage(message, transfer = []) {
      workerScope.postMessage(message, { transfer })
    },
  },
  {
    async solveAssembly(input) {
      assemblySolvePortPromise ??= createBrowserAssemblyConstraintSolvePort()
      const solve = await assemblySolvePortPromise
      return solve(input)
    },
    async solveSketch(input) {
      sketchSolvePortPromise ??= createBrowserSketchSolvePort()
      const solveSketch = await sketchSolvePortPromise
      return solveSketch(input)
    },
  },
)

workerScope.addEventListener("message", (event: MessageEvent<unknown>) => {
  void runtime.handle(event.data)
})
