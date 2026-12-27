import type { PrintPreparationMesh } from "@vibeshape/protocol"
import { Vector3 } from "three"

type EdgeState = { count: number; direction: number }
function weldedVertexIds(mesh: PrintPreparationMesh, tolerance: number) {
  const unique = new Map<string, number>()
  return Array.from({ length: mesh.vertices.length / 3 }, (_, i) => {
    const vertex = mesh.vertices.slice(3 * i, 3 * i + 3)
    const key = (tolerance ? vertex.map((n) => Math.round(n / tolerance)) : vertex).join(":")
    const existing = unique.get(key)
    if (existing !== undefined) return existing
    const id = unique.size
    unique.set(key, id)
    return id
  })
}
function addEdges(edges: Map<string, EdgeState>, ids: number[], triangle: number[]) {
  for (let e = 0; e < 3; e++) {
    const x = ids[triangle[e] as number] as number,
      y = ids[triangle[(e + 1) % 3] as number] as number
    if (x === y) return false
    const key = x < y ? `${x}:${y}` : `${y}:${x}`
    const prior = edges.get(key) ?? { count: 0, direction: 0 }
    prior.count++
    prior.direction += x < y ? 1 : -1
    edges.set(key, prior)
  }
  return true
}
/** Edge closure includes face-local duplicate vertices; identities are disposable analysis data. */
export function closedMeshVolume(mesh: PrintPreparationMesh, epsilon: number, weldTolerance = 0) {
  const ids = weldedVertexIds(mesh, weldTolerance)
  const edges = new Map<string, EdgeState>()
  const a = new Vector3(),
    b = new Vector3(),
    c = new Vector3(),
    cross = new Vector3()
  let volume = 0
  // Subtract a local origin to keep translated models numerically stable.
  const origin = new Vector3().fromArray(mesh.vertices)
  for (let t = 0; t < mesh.triangles.length; t += 3) {
    const triangle = mesh.triangles.slice(t, t + 3)
    a.fromArray(mesh.vertices, 3 * (triangle[0] as number)).sub(origin)
    b.fromArray(mesh.vertices, 3 * (triangle[1] as number)).sub(origin)
    c.fromArray(mesh.vertices, 3 * (triangle[2] as number)).sub(origin)
    cross.crossVectors(b.clone().sub(a), c.clone().sub(a))
    if (cross.lengthSq() <= epsilon ** 4 || !addEdges(edges, ids, triangle)) return 0
    volume += a.dot(cross.crossVectors(b, c)) / 6
  }
  return volume > epsilon ** 3 &&
    edges.size > 0 &&
    [...edges.values()].every(({ count, direction }) => count === 2 && direction === 0)
    ? volume
    : 0
}
