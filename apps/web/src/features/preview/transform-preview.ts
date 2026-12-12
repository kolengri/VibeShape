import type { DocumentSnapshot, FeatureRecord } from "@vibeshape/domain"
import {
  mirrorPreservesSource,
  readMirrorFeatureParameters,
  readMirrorFeatureParametersV3,
} from "@vibeshape/domain/part-design-mirror"
import {
  type PlacementFeatureParameters,
  readPlacementFeatureParameters,
} from "@vibeshape/domain/part-design-placement"
import {
  readScaleFeatureParameters,
  type ScaleFeatureParameters,
} from "@vibeshape/domain/part-design-scale"
import type { DocumentWorkerResponse } from "@vibeshape/protocol"
import type { ViewerMesh, ViewerVector3 } from "@vibeshape/viewer/three-viewport"
import { rotatePlacementPoint } from "../placement/placement-manipulator"

type Rebuilt = Extract<DocumentWorkerResponse, { type: "documentRebuilt" }>
type Body = NonNullable<Rebuilt["geometry"][number]["geometry"]["bodies"]>[number]

function scaleMesh(body: Body, { center, factor }: ScaleFeatureParameters) {
  const { min, max } = body.shape.bounds
  const origin: ViewerVector3 =
    center.kind === "point"
      ? [center.point.x.value, center.point.y.value, center.point.z.value]
      : center.kind === "origin"
        ? [0, 0, 0]
        : [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2]
  const positions = body.mesh.positions.slice()
  for (let i = 0; i < positions.length; i++) {
    const pivot = origin[i % 3] ?? 0
    positions[i] = pivot + ((positions[i] ?? 0) - pivot) * factor.value
  }
  return { ...body.mesh, positions }
}

function placeMesh(body: Body, { rotation, translation }: PlacementFeatureParameters) {
  const axis = (v: ViewerVector3) =>
    rotatePlacementPoint(v, rotation.x.value, rotation.y.value, rotation.z.value)
  const x = axis([1, 0, 0]),
    y = axis([0, 1, 0]),
    z = axis([0, 0, 1])
  function rotate(values: Float32Array, offset: ViewerVector3) {
    const result = new Float32Array(values.length)
    for (let i = 0; i < values.length; i += 3) {
      const a = values[i] ?? 0,
        b = values[i + 1] ?? 0,
        c = values[i + 2] ?? 0
      result[i] = a * x[0] + b * y[0] + c * z[0] + offset[0]
      result[i + 1] = a * x[1] + b * y[1] + c * z[1] + offset[1]
      result[i + 2] = a * x[2] + b * y[2] + c * z[2] + offset[2]
    }
    return result
  }
  return {
    ...body.mesh,
    positions: rotate(body.mesh.positions, [
      translation.x.value,
      translation.y.value,
      translation.z.value,
    ]),
    normals: rotate(body.mesh.normals, [0, 0, 0]),
  }
}

function mirrorMesh(body: Body, plane: "XY" | "XZ" | "YZ", offset: number) {
  const axis = { XY: 2, XZ: 1, YZ: 0 }[plane]
  const positions = body.mesh.positions.slice(),
    normals = body.mesh.normals.slice(),
    indices = body.mesh.indices.slice()
  for (let i = axis; i < positions.length; i += 3) {
    positions[i] = 2 * offset - (positions[i] ?? 0)
    normals[i] = -(normals[i] ?? 0)
  }
  // Reflection reverses winding. Keep each triangle associated with its original face.
  for (let i = 0; i < indices.length; i += 3) {
    const first = indices[i] ?? 0
    indices[i] = indices[i + 1] ?? 0
    indices[i + 1] = first
  }
  return { ...body.mesh, positions, normals, indices }
}

function transformIntent(candidate: FeatureRecord) {
  const scale = readScaleFeatureParameters(candidate)
  if (scale) return { target: scale.targetBody, apply: (body: Body) => scaleMesh(body, scale) }
  const placement = readPlacementFeatureParameters(candidate)
  if (placement)
    return { target: placement.targetBody, apply: (body: Body) => placeMesh(body, placement) }
  const mirror = readMirrorFeatureParameters(candidate) ?? readMirrorFeatureParametersV3(candidate)
  if (!mirror) return null
  const plane =
    typeof mirror.plane === "string"
      ? mirror.plane
      : mirror.plane.kind === "origin-plane"
        ? mirror.plane.plane
        : null
  if (!plane) return null
  const offset = "offset" in mirror ? mirror.offset.value : 0
  return { target: mirror.targetBody, apply: (body: Body) => mirrorMesh(body, plane, offset) }
}

/** Display only. The exact rebuild still owns all diagnostics and submission readiness. */
export function transformPreview(
  snapshot: DocumentSnapshot,
  candidate: FeatureRecord,
  response: Rebuilt,
  committedMeshes: () => readonly ViewerMesh[],
) {
  const intent = transformIntent(candidate)
  if (!intent || candidate.suppressed) return null
  const { target, apply } = intent
  const source = response.geometry.find((record) => record.featureId === target.featureId)
  const body = source?.geometry.bodies?.find((output) => output.outputRole === target.outputRole)
  if (
    !body ||
    body.representation === "triangle-mesh" ||
    !body.shape.valid ||
    body.shape.solidCount !== 1
  )
    return null
  const saved = snapshot.features.find((feature) => feature.id === candidate.id)
  const preserve = mirrorPreservesSource(candidate)
  // History edits with downstream operations need their complete exact dependency graph.
  if (saved) {
    const original = transformIntent(saved)
    if (
      snapshot.features.at(-1) !== saved ||
      mirrorPreservesSource(saved) !== preserve ||
      original?.target.featureId !== target.featureId ||
      original.target.outputRole !== target.outputRole
    )
      return null
  }
  const meshes = committedMeshes()
  const index = meshes.findIndex((mesh) =>
    saved
      ? mesh.featureId === candidate.id
      : mesh.featureId === target.featureId && mesh.outputRole === target.outputRole,
  )
  if (index < 0) return null
  const candidateMesh: ViewerMesh = {
    ...apply(body),
    featureId: candidate.id,
    outputRole: "result",
    appearance: "preview",
  }
  return {
    candidateMesh,
    meshes:
      preserve && !saved
        ? [...meshes, candidateMesh]
        : meshes.map((mesh, i) => (i === index ? candidateMesh : mesh)),
  }
}
