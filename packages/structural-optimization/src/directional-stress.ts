import { structuralMaterialCatalog } from "@vibeshape/domain/lightweighting-materials"
import {
  type DirectionalStressInput,
  type DirectionalStressSample,
  directionalStressInputSchema,
  directionalStressResponseSchema,
} from "./directional-stress-contract"
import { StructuralOptimizationError } from "./errors"
import { invalidInputMessage } from "./input-diagnostics"
import { sourceMeshBounds } from "./mesh-bounds"
import { runStructuralWorker, type StructuralWorkerOptions } from "./worker-client"

export type { DirectionalStressInput, DirectionalStressSample } from "./directional-stress-contract"

/**
 * Solve a single static load on the captured solid without changing its design.
 * Facets are zero-based triangle ordinals in this mesh. Single picks grow across
 * connected faces within 30 degrees of the picked normal. Explicit sets stay exact.
 */
export function analyzeDirectionalStress(
  input: DirectionalStressInput,
  options: StructuralWorkerOptions = {},
): Promise<DirectionalStressSample[]> {
  const parsed = directionalStressInputSchema.safeParse(input)
  if (!parsed.success)
    return Promise.reject(
      new StructuralOptimizationError(
        "invalid-input",
        invalidInputMessage("Directional stress inputs are invalid.", parsed.error),
      ),
    )
  const defaults = structuralMaterialCatalog.presets.find(({ id }) => id === "pla")
  if (!defaults)
    return Promise.reject(
      new StructuralOptimizationError("invalid-input", "The PLA material preset is unavailable."),
    )
  const request = {
    ...parsed.data,
    schemaVersion: 1,
    kind: "directional-stress",
    material: { ...defaults.material, ...parsed.data.material },
  } as const
  return runStructuralWorker(request, options, directionalStressResponseSchema, (samples) => {
    const { minimum, maximum } = sourceMeshBounds(request)
    if (
      samples.some(({ position }) =>
        position.some(
          (value, axis) =>
            value <= (minimum[axis] ?? Infinity) || value >= (maximum[axis] ?? -Infinity),
        ),
      )
    )
      throw new StructuralOptimizationError(
        "invalid-result",
        "Stress samples must lie within the captured mesh bounds.",
      )
  })
}
