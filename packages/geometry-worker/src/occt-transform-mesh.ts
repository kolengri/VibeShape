import type { FeatureMeshPolicy, TopologyCandidate } from "@vibeshape/protocol"
import type { Shape3D, ShapeMesh } from "replicad"
import type { BRepBuilderAPI_Transform, gp_Trsf, OpenCascadeInstance } from "replicad-opencascadejs"
import { adoptOcctShape, type OcctShapeCaster } from "./occt-cast"
import { meshOcctShape, PatternMeshBudget, tessellationPayload } from "./occt-mesh"

type Basis = {
  positions: Float64Array
  normals: Float32Array
  indices: Uint32Array
  groups: ShapeMesh["faceGroups"]
  policy: FeatureMeshPolicy
}

type Copy = {
  source: Shape3D
  faces: Map<number, number>
  rows: [Row, Row, Row]
  scale: number
  reflected: boolean
}
type Row = [number, number, number, number]
export type PatternCopyHistory = WeakMap<Shape3D, Copy>

function row(transform: gp_Trsf, i: number): Row {
  return [
    transform.Value(i, 1),
    transform.Value(i, 2),
    transform.Value(i, 3),
    transform.Value(i, 4),
  ]
}

// The builder is the authority for face correspondence. A hash collision disables reuse.
function faceHistory(source: Shape3D, builder: BRepBuilderAPI_Transform) {
  const faces = source.faces
  const history = new Map<number, number>()
  try {
    for (const face of faces) {
      let mapped: ReturnType<typeof builder.ModifiedShape>
      try {
        mapped = builder.ModifiedShape(face.wrapped)
      } catch {
        // Missing native history only disables the display optimization.
        return null
      }
      try {
        if (mapped.IsNull() || history.has(face.hashCode)) return null
        history.set(face.hashCode, mapped.HashCode(2_147_483_647))
      } finally {
        mapped.delete()
      }
    }
    return new Set(history.values()).size === faces.length ? history : null
  } finally {
    for (const face of faces) face.delete()
  }
}

function transformVectors(input: Float64Array | Float32Array, copy: Copy, normal: boolean) {
  const values = new Float32Array(input.length)
  for (const [axis, [a, b, c, t]] of copy.rows.entries()) {
    const offset = normal ? 0 : t
    const divisor = normal ? copy.scale : 1
    for (let i = 0; i < values.length; i += 3) {
      values[i + axis] =
        (a * (input[i] ?? 0) + b * (input[i + 1] ?? 0) + c * (input[i + 2] ?? 0) + offset) / divisor
    }
  }
  return values
}

function project(basis: Basis, copy: Copy) {
  const indices = basis.indices.slice()
  const triangleFaceIds = new Uint32Array(indices.length / 3)
  for (const group of basis.groups) {
    const id = copy.faces.get(group.faceId)
    if (id === undefined) return null
    triangleFaceIds.fill(id, group.start / 3, (group.start + group.count) / 3)
  }
  const positions = transformVectors(basis.positions, copy, false)
  const normals = transformVectors(basis.normals, copy, true)
  if (copy.reflected) {
    for (let i = 0; i < indices.length; i += 3) {
      const first = indices[i] ?? 0
      indices[i] = indices[i + 1] ?? 0
      indices[i + 1] = first
    }
  }
  return { positions, normals, indices, triangleFaceIds }
}

function matchesFaces(faceIds: readonly number[], candidates: readonly TopologyCandidate[]) {
  const ids = candidates.filter((c) => c.kind === "face").map((c) => c.meshFaceId)
  if (!ids.length || faceIds.length !== ids.length) return false
  const remaining = new Set(ids)
  return faceIds.every((id) => remaining.delete(id))
}

// Uniform Scale and the identity seed of a Pattern can provide a finer source mesh.
// Pull back the double coordinates before releasing the temporary tessellation.
function sourceBasis(raw: ShapeMesh, copy: Copy) {
  const inverse = new Map(Array.from(copy.faces, ([a, b]) => [b, a]))
  for (const group of raw.faceGroups) {
    const id = inverse.get(group.faceId)
    if (id === undefined) return false
    group.faceId = id
  }
  for (const [axis, values] of copy.rows.entries()) {
    for (let i = axis; i < raw.vertices.length; i += 3)
      raw.vertices[i] = ((raw.vertices[i] ?? 0) - values[3]) / copy.scale
  }
  return true
}

// Keep one private double-precision basis. Buffers returned to the caller can be transferred.
export class TransformMeshes {
  #basis = new WeakMap<Shape3D, Basis>()
  readonly #copies: WeakMap<Shape3D, Copy>
  readonly #budget: PatternMeshBudget | undefined

  constructor(patternHistory?: PatternCopyHistory) {
    // Only the native face correspondence and placement survive a pattern rebuild.
    this.#copies = patternHistory ?? new WeakMap()
    this.#budget = patternHistory ? new PatternMeshBudget() : undefined
  }

  record(
    source: Shape3D,
    result: Shape3D,
    builder: BRepBuilderAPI_Transform,
    transform: gp_Trsf,
    scale: number,
  ) {
    const faces = faceHistory(source, builder)
    if (!faces) return
    this.#copies.set(result, {
      source,
      faces,
      rows: [row(transform, 1), row(transform, 2), row(transform, 3)],
      scale,
      reflected: transform.IsNegative(),
    })
  }

  #remember(shape: Shape3D, raw: ShapeMesh, policy: FeatureMeshPolicy) {
    const bytes = 12 * raw.vertices.length + 4 * raw.triangles.length
    if (
      bytes > 16 * 1024 * 1024 ||
      !raw.faceGroups.length ||
      new Set(raw.faceGroups.map((group) => group.faceId)).size !== raw.faceGroups.length
    )
      return
    this.#basis = new WeakMap()
    this.#basis.set(shape, {
      positions: Float64Array.from(raw.vertices),
      normals: Float32Array.from(raw.normals),
      indices: Uint32Array.from(raw.triangles),
      groups: raw.faceGroups,
      policy: { ...policy },
    })
  }

  #reuse(copy: Copy, policy: FeatureMeshPolicy) {
    const basis = this.#basis.get(copy.source)
    if (
      !basis ||
      basis.groups.length !== copy.faces.size ||
      basis.policy.chordTolerance * copy.scale > policy.chordTolerance ||
      basis.policy.angularTolerance > policy.angularTolerance
    )
      return null
    // A missing face falls back to native tessellation, which reserves each face separately.
    if (this.#budget) {
      if (basis.groups.some((group) => !copy.faces.has(group.faceId))) return null
      this.#budget.reserve(basis.positions.length / 3, basis.indices.length / 3)
    }
    return project(basis, copy)
  }

  #meshSource(
    shape: Shape3D,
    policy: FeatureMeshPolicy,
    generate: (policy: FeatureMeshPolicy) => ShapeMesh,
    candidates: readonly TopologyCandidate[],
    prepareScaleBasis: boolean,
  ) {
    // Pattern bodies without builder history cannot serve as a projection basis.
    if (this.#budget) return tessellationPayload(generate(policy))
    const finish = (raw: ShapeMesh, quality: FeatureMeshPolicy) => {
      const result = tessellationPayload(raw)
      this.#remember(shape, raw, quality)
      return result
    }
    if (prepareScaleBasis && policy.chordTolerance >= 0.002) {
      // The next transform can project this mesh up to 2x at the original tolerance.
      try {
        const finer = { ...policy, chordTolerance: policy.chordTolerance / 2 }
        const raw = generate(finer)
        // OCCT can omit individual triangulations without throwing.
        const faces = raw.faceGroups.filter((group) => group.count > 0).map((group) => group.faceId)
        if (matchesFaces(faces, candidates)) return finish(raw, finer)
      } catch {
        // Optional refinement must not prevent ordinary source tessellation.
      }
    }
    return finish(generate(policy), policy)
  }

  mesh(
    occt: OpenCascadeInstance,
    shape: Shape3D,
    candidates: readonly TopologyCandidate[],
    policy: FeatureMeshPolicy,
    prepareScaleBasis = false,
  ) {
    const generate = ({ chordTolerance, angularTolerance }: FeatureMeshPolicy) =>
      meshOcctShape(occt, shape, {
        tolerance: chordTolerance,
        angularTolerance,
        budget: this.#budget,
      })
    const copy = this.#copies.get(shape)
    if (!this.#budget) this.#copies.delete(shape)
    if (!copy) return this.#meshSource(shape, policy, generate, candidates, prepareScaleBasis)
    if (matchesFaces(Array.from(copy.faces.values()), candidates)) {
      const projected = this.#reuse(copy, policy)
      if (projected) return projected
      if (
        copy.scale > 1 ||
        copy.rows.every((row, i) => row.every((value, j) => value === Number(i === j)))
      ) {
        // Reserve headroom for nearby edits without relaxing the requested chord tolerance.
        const tier = 2 ** Math.ceil(Math.log2(copy.scale))
        const chordTolerance = Math.max(0.001, (policy.chordTolerance * copy.scale) / tier)
        const raw = generate({ ...policy, chordTolerance })
        const result = tessellationPayload(raw)
        if (sourceBasis(raw, copy))
          this.#remember(copy.source, raw, {
            ...policy,
            chordTolerance: chordTolerance / copy.scale,
          })
        return result
      }
    }
    return tessellationPayload(generate(policy))
  }
}

export function adoptTransformedShape(
  source: Shape3D,
  builder: BRepBuilderAPI_Transform,
  transform: gp_Trsf,
  cast: OcctShapeCaster,
  meshes?: TransformMeshes,
  scale = 1,
) {
  const shape = adoptOcctShape(builder.Shape(), cast)
  try {
    meshes?.record(source, shape, builder, transform, scale)
    return shape
  } catch (error) {
    shape.delete()
    throw error
  }
}
