import { type PrintPreparationMesh, printPreparationInputSchema } from "@vibeshape/protocol"
import { BufferAttribute, BufferGeometry, DoubleSide, Ray, Vector3 } from "three"
import { MeshBVH } from "three-mesh-bvh"
import {
  bedRotation,
  EPS,
  type OrientationRotation,
  type Point,
  undoPrintRotation,
} from "./mesh-geometry"
import { closedMeshVolume } from "./mesh-topology"

/** Column endpoints in the XY-centered, bed-seated print copy, in mm. */
export type OrientationColumn = { x: number; y: number; bottom: number; top: number }
type Face = { a: Vector3; b: Vector3; c: Vector3; normal: Vector3; area: number; body: number }
const RAY_COUNT = 4096
const COLUMN_STRIDE = 4
const OVERHANG = Math.SQRT1_2 + 1e-9 // Readiness default, 45 degrees from vertical.

function sourceAxis(axis: Point, rotation: OrientationRotation) {
  const point = undoPrintRotation(axis, rotation)
  return new Vector3(...point.map((n) => (Math.abs(n) < 1e-14 ? 0 : n))).normalize()
}

export function exceedsOrientationBudget(meshes: readonly PrintPreparationMesh[]) {
  return (
    meshes.length > 8 ||
    meshes.reduce((n, m) => n + m.vertices.length, 0) > 3 * 250_000 ||
    meshes.reduce((n, m) => n + m.triangles.length, 0) > 3 * 250_000
  )
}
function geometryData(meshes: readonly PrintPreparationMesh[]) {
  if (exceedsOrientationBudget(meshes)) throw new Error("print-analysis.complexity-limit")
  const parsed = printPreparationInputSchema.shape.meshes.safeParse(meshes)
  if (!parsed.success) throw new Error("print-analysis.invalid-mesh")
  const bodies = parsed.data.map(surface)
  return {
    points: bodies.flatMap((body) => body.points),
    faces: bodies.flatMap((body) => body.faces),
    volumeMm3: bodies.reduce((sum, body) => sum + body.volumeMm3, 0),
    trees: bodies.map((body) => body.tree),
  }
}

function surface(mesh: PrintPreparationMesh, body: number) {
  // Match 3MF seam quantization for native CAD meshes. No coordinates are altered.
  const volumeMm3 = closedMeshVolume(mesh, EPS, EPS)
  if (!volumeMm3) throw new Error("print-analysis.invalid-mesh")
  const { vertices: positions, triangles: indices } = mesh
  const points = Array.from({ length: positions.length / 3 }, (_, i) =>
    new Vector3().fromArray(positions, 3 * i),
  )
  const at = (index: number) => points[indices[index] as number] as Vector3
  const edge = new Vector3()
  const faces = Array.from({ length: indices.length / 3 }, (_, i) => {
    const a = at(3 * i),
      b = at(3 * i + 1),
      c = at(3 * i + 2)
    const normal = new Vector3().subVectors(b, a).cross(edge.subVectors(c, a))
    const area = normal.length() / 2
    return { a, b, c, normal: normal.normalize(), area, body }
  })
  const geometry = new BufferGeometry()
  geometry.setAttribute("position", new BufferAttribute(new Float64Array(positions), 3))
  geometry.setIndex(new BufferAttribute(new Uint32Array(indices), 1))
  const tree = new MeshBVH(geometry, { verbose: false })
  return { points, faces, volumeMm3, tree }
}

function directions(faces: Face[]) {
  const groups = new Map<string, { normal: Vector3; area: number }>()
  for (const { normal, area } of faces) {
    const key = normal
      .toArray()
      .map((n) => Math.round(n * 1e6))
      .join(":")
    const group = groups.get(key)
    if (group) group.area += area
    else groups.set(key, { normal, area })
  }
  // Preserve cardinal poses and broad face seats, then cover the sphere in antipodal pairs.
  const normals: Vector3[] = []
  function add(n: Vector3) {
    if (!normals.some((other) => n.dot(other) > 1 - 1e-12)) normals.push(n)
  }
  for (const axis of [2, 1, 0]) {
    add(new Vector3().setComponent(axis, -1))
    add(new Vector3().setComponent(axis, 1))
  }
  for (const { normal } of [...groups.values()].sort((a, b) => b.area - a.area)) {
    add(normal)
    if (normals.length >= 24) break
  }
  for (let k = 0; k < 20; k++) {
    const z = (k + 0.5) / 20,
      angle = k * Math.PI * (3 - Math.sqrt(5))
    const r = Math.sqrt(1 - z * z)
    const n = new Vector3(r * Math.cos(angle), r * Math.sin(angle), z)
    add(n)
    add(n.clone().negate())
  }
  return normals.map((n) => bedRotation(n.toArray()))
}

function printFrame(points: Vector3[], rotation: OrientationRotation) {
  const x = sourceAxis([1, 0, 0], rotation),
    y = sourceAxis([0, 1, 0], rotation),
    up = sourceAxis([0, 0, 1], rotation)
  let x0 = Infinity,
    x1 = -Infinity,
    y0 = Infinity,
    y1 = -Infinity,
    bed = Infinity,
    top = -Infinity
  for (const p of points) {
    const u = p.dot(x),
      v = p.dot(y),
      z = p.dot(up)
    x0 = Math.min(x0, u)
    x1 = Math.max(x1, u)
    y0 = Math.min(y0, v)
    y1 = Math.max(y1, v)
    bed = Math.min(bed, z)
    top = Math.max(top, z)
  }
  const dimensionsMm: Point = [x1 - x0, y1 - y0, top - bed]
  return { x, y, up, bed, centerX: (x0 + x1) / 2, centerY: (y0 + y1) / 2, dimensionsMm }
}

// A plane cuts a triangle into a similar triangle and a trapezoid. Integrate the area
// near the bed independently of how a large face happened to be triangulated.
function fractionBelow(a: number, b: number, c: number, z: number) {
  const low = Math.min(a, b, c),
    high = Math.max(a, b, c)
  if (low >= z) return 0
  if (high <= z) return 1
  const mid = Math.max(Math.min(a, b), Math.min(Math.max(a, b), c))
  return z < mid
    ? (z - low) ** 2 / ((mid - low) * (high - low))
    : 1 - (high - z) ** 2 / ((high - mid) * (high - low))
}

function projection(faces: Face[], { up, bed }: ReturnType<typeof printFrame>, scale: number) {
  const overhangs: { face: Face; area: number }[] = []
  let footprint = 0,
    flat = 0,
    total = 0
  for (const face of faces) {
    const down = -face.normal.dot(up)
    if (down <= 0) continue
    const a = face.a.dot(up) - bed,
      b = face.b.dot(up) - bed,
      c = face.c.dot(up) - bed
    const area = face.area * down
    footprint += area * fractionBelow(a, b, c, 0.02 * scale)
    if (Math.max(a, b, c) <= EPS) flat += area
    else if (down > OVERHANG) {
      total += area
      overhangs.push({ face, area })
    }
  }
  return { flat, stable: footprint >= 0.05 * scale ** 2, total, overhangs }
}

function gapBelow(trees: MeshBVH[], ray: Ray, top: number, body: number) {
  let gap = top
  // Start just above the sampled surface. Only earlier bodies can claim a
  // coincident underside, so the first body owns each shared area exactly once.
  ray.origin.addScaledVector(ray.direction, -EPS)
  for (const [index, tree] of trees.entries()) {
    const near = index < body ? 0 : 2 * EPS
    const hit = tree.raycastFirst(ray, DoubleSide, near, top + 2 * EPS)
    if (!hit) continue
    // An outward first crossing starts inside material or on a shared underside.
    if (hit.face && hit.face.normal.dot(ray.direction) > 0) return 0
    gap = Math.min(gap, hit.distance - EPS)
  }
  return gap
}

function supportGaps(
  trees: MeshBVH[],
  frame: ReturnType<typeof printFrame>,
  { total, overhangs }: ReturnType<typeof projection>,
  preview: boolean,
) {
  const columns: OrientationColumn[] = []
  const step = total / RAY_COUNT
  const ray = new Ray(new Vector3(), frame.up.clone().negate())
  let sample = 0,
    start = 0,
    length = 0
  for (const {
    face: { a, b, c, body },
    area,
  } of overhangs) {
    // Equal projected-area samples, with a low-discrepancy second barycentric coordinate.
    while (sample < RAY_COUNT && (sample + 0.5) * step < start + area) {
      const u = Math.sqrt(Math.max(0, ((sample + 0.5) * step - start) / area))
      const v = ((sample + 0.5) * 0.6180339887498949) % 1
      ray.origin
        .copy(a)
        .multiplyScalar(1 - u)
        .addScaledVector(b, u * (1 - v))
        .addScaledVector(c, u * v)
      const top = Math.max(0, ray.origin.dot(frame.up) - frame.bed)
      const gap = gapBelow(trees, ray, top, body)
      if (gap > EPS) {
        length += gap
        if (preview && sample % COLUMN_STRIDE === 0)
          columns.push({
            x: ray.origin.dot(frame.x) - frame.centerX,
            y: ray.origin.dot(frame.y) - frame.centerY,
            bottom: Math.max(0, top - gap),
            top,
          })
      }
      sample++
    }
    start += area
  }
  return {
    supportVolumeCm3: (length * step) / 1000,
    columnWidthMm: Math.sqrt(step * COLUMN_STRIDE),
    columns,
  }
}

export function supportGeometry(meshes: readonly PrintPreparationMesh[]) {
  const { points, faces, volumeMm3, trees } = geometryData(meshes)
  const scale = Math.cbrt(volumeMm3)
  return {
    volumeMm3,
    points,
    candidates: () => directions(faces),
    measure(rotation: OrientationRotation, preview: boolean) {
      const frame = printFrame(points, rotation)
      const projected = projection(faces, frame, scale)
      if (!preview && !projected.stable) return null
      return {
        up: frame.up,
        dimensionsMm: frame.dimensionsMm,
        flat: projected.flat,
        support: supportGaps(trees, frame, projected, preview),
      }
    },
  }
}
