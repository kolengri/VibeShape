import type { StructuralMesh } from "./contract"

export function sourceMeshBounds(input: { mesh: StructuralMesh }) {
  const minimum = [Infinity, Infinity, Infinity]
  const maximum = [-Infinity, -Infinity, -Infinity]
  input.mesh.vertices.forEach((value, index) => {
    const axis = index % 3
    minimum[axis] = Math.min(minimum[axis] ?? Infinity, value)
    maximum[axis] = Math.max(maximum[axis] ?? -Infinity, value)
  })
  return { minimum, maximum }
}
