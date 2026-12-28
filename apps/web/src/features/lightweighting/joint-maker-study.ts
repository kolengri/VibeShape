import type { ViewerVector3 } from "@vibeshape/viewer/three-viewport"
import { gripFrame, type JointMakerInput } from "./joint-maker"
import {
  changeStudyResolution,
  initialLightweightingFields,
  type LightweightingFields,
  type LightweightingSource,
} from "./lightweighting-model"

type Grip = JointMakerInput["fixed"]

type FaceMatch = { fit: boolean; sleeve: boolean; pin: boolean }

function gripClassifier(grip: Grip, vertices: Float32Array | Float64Array) {
  const { u, v, axis, outer, bore } = gripFrame(grip)
  const tolerance = Math.min(0.0001, grip.wall / 10)
  return (index: number, face: FaceMatch) => {
    const x = (vertices[index * 3] ?? Number.NaN) - grip.x
    const y = (vertices[index * 3 + 1] ?? Number.NaN) - grip.y
    const z = (vertices[index * 3 + 2] ?? Number.NaN) - grip.z
    const project = (direction: ViewerVector3) =>
      direction[0] * x + direction[1] * y + direction[2] * z
    const a = project(u),
      b = project(v),
      axial = project(axis)
    const radius = grip.profile === "round" ? Math.hypot(a, b) : Math.max(Math.abs(a), Math.abs(b))
    face.fit &&= Math.abs(radius - bore) < tolerance
    face.sleeve &&= radius <= outer + tolerance && Math.abs(axial) <= grip.length / 2 + tolerance
    face.pin &&= Math.abs(Math.hypot(a, axial) - grip.pin / 2) < tolerance
  }
}

function gripCandidates({ body }: LightweightingSource, grip: Grip) {
  const { indices, triangleFaceIds, precisePositions, positions } = body.mesh
  const classify = gripClassifier(grip, precisePositions ?? positions)
  const faces = new Map<number, FaceMatch>()
  for (const [i, index] of indices.entries()) {
    const id = triangleFaceIds[Math.floor(i / 3)]
    if (id === undefined) return null
    const face = faces.get(id) ?? { fit: true, sleeve: true, pin: grip.pin > 0 }
    classify(index, face)
    faces.set(id, face)
  }
  return faces
}

function gripFaces(source: LightweightingSource, grip: Grip) {
  const faces = gripCandidates(source, grip)
  if (!faces) return null
  const fit: number[] = [],
    preserve: number[] = []
  for (const [id, face] of faces) {
    if (face.fit) fit.push(id)
    else if (face.sleeve || face.pin) preserve.push(id)
  }
  return fit.length === (grip.profile === "round" ? 1 : 4) && preserve.length
    ? { fit, preserve }
    : null
}

// Reacquire faces on the committed mesh. Preview IDs are local to a separate OCCT worker.
export function jointStudyFields(
  source: LightweightingSource,
  input: JointMakerInput,
  caseName: string,
  force: number,
): LightweightingFields | null {
  const fixed = gripFaces(source, input.fixed),
    loaded = gripFaces(source, input.loaded)
  if (!fixed || !loaded) return null
  const all = [...fixed.fit, ...loaded.fit, ...fixed.preserve, ...loaded.preserve]
  if (new Set(all).size !== all.length) return null
  const fields = changeStudyResolution(
    initialLightweightingFields(source, caseName, true, true),
    "fine",
  )
  return {
    ...fields,
    optimization: { ...fields.optimization, kind: "beso" },
    loadCases: fields.loadCases.map((load) => ({
      ...load,
      surfaceForce: { magnitudeN: String(force), direction: "z", flipped: true },
    })),
    surfaceSelection: {
      source,
      supportFaces: fixed.fit,
      loadFaces: { 0: loaded.fit },
      preserveFaces: [...fixed.preserve, ...loaded.preserve],
      depthMm: String(Math.max(input.fixed.wall, input.loaded.wall)),
    },
  }
}
