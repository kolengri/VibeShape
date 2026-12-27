import { type OrientationRotation, undoPrintRotation } from "@vibeshape/print-analysis/orientation"
import type { PrintPreparationResult } from "@vibeshape/protocol"

// Recover model axes up to a shared translation, which cancels when seating on the plate.
// Triangle order stays local to this disposable preparation, excluding generated fins.
export function orientationSource(result: PrintPreparationResult, rotation: OrientationRotation) {
  return result.meshes.slice(0, result.report.bodyCount).map((mesh) => {
    const vertices = new Array<number>(mesh.vertices.length)
    for (let i = 0; i < vertices.length; i += 3) {
      const point = undoPrintRotation(
        [mesh.vertices[i] ?? 0, mesh.vertices[i + 1] ?? 0, mesh.vertices[i + 2] ?? 0],
        rotation,
      )
      vertices[i] = point[0]
      vertices[i + 1] = point[1]
      vertices[i + 2] = point[2]
    }
    return { ...mesh, vertices }
  })
}

export function sameRotation(a: OrientationRotation, b: OrientationRotation) {
  return a.rotationX === b.rotationX && a.rotationY === b.rotationY && a.rotationZ === b.rotationZ
}
