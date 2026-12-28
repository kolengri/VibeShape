import type { loadPyodide as LoadPyodide } from "pyodide"
import { z } from "zod"
import { structuralOptimizationInputSchema, structuralSolverResponseSchema } from "./contract"
import {
  directionalStressRequestSchema,
  directionalStressResponseSchema,
} from "./directional-stress-contract"
import roundingSource from "./rounding.py?raw"
import { type NumericalRuntimeStage, numericalRuntimeMessage } from "./runtime-diagnostics"
import solverSource from "./solver.py?raw"

const requestSchema = z
  .object({
    input: z.union([structuralOptimizationInputSchema, directionalStressRequestSchema]),
    runtimeBaseUrl: z.url(),
  })
  .strict()
const runtimeModuleSchema = z.object({
  loadPyodide: z.custom<typeof LoadPyodide>((value) => typeof value === "function"),
})

function solverFor(input: z.infer<typeof requestSchema>["input"]) {
  if ("kind" in input)
    return {
      roundEdges: false,
      command: "directional_stress_json(_structural_request_json)",
      responseSchema: directionalStressResponseSchema,
    }
  return {
    roundEdges: input.roundEdges,
    command: "solve_json(_structural_request_json)",
    responseSchema: structuralSolverResponseSchema,
  }
}

let running = false
self.onmessage = async (event: MessageEvent<unknown>) => {
  if (running) return
  running = true
  let stage: NumericalRuntimeStage = "request validation"
  try {
    const { input, runtimeBaseUrl } = requestSchema.parse(event.data)
    const base = new URL(runtimeBaseUrl)
    if (base.origin !== self.location.origin || !base.pathname.endsWith("/structural-runtime/"))
      throw new Error("The numerical runtime must be served by this application.")
    self.postMessage({ type: "progress", stage: "loading" })
    stage = "module loading"
    const runtimeModule = runtimeModuleSchema.parse(
      await import(/* @vite-ignore */ new URL("pyodide.mjs", base).href),
    )
    stage = "runtime initialization"
    const pyodide = await runtimeModule.loadPyodide({
      indexURL: base.href,
      packages: ["numpy", "scipy"],
    })
    stage = "package loading"
    await pyodide.loadPackage([
      new URL("scikit_fem-12.0.2-py3-none-any.whl", base).href,
      new URL("trimesh-4.12.2-py3-none-any.whl", base).href,
    ])
    stage = "solver loading"
    await pyodide.runPythonAsync(solverSource)
    const solver = solverFor(input)
    if (solver.roundEdges) await pyodide.runPythonAsync(roundingSource)
    stage = "solve"
    pyodide.globals.set("_structural_request_json", JSON.stringify(input))
    self.postMessage({ type: "progress", stage: "solving" })
    const response: unknown = await pyodide.runPythonAsync(solver.command)
    stage = "response validation"
    if (typeof response !== "string") throw new Error("The solver response must be JSON.")
    self.postMessage({
      type: "complete",
      response: solver.responseSchema.parse(JSON.parse(response)),
    })
  } catch (error) {
    self.postMessage({
      type: "complete",
      response: {
        ok: false,
        error: {
          code: "runtime-unavailable",
          message: numericalRuntimeMessage(stage, error),
        },
      },
    })
  }
}
