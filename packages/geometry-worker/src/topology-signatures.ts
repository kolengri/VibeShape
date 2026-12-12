import {
  MAX_TOPOLOGY_BEZIER_CHAIN_POLES,
  MAX_TOPOLOGY_DISPLAY_POLYLINE_POINTS,
  NON_ANALYTICAL_EDGE_GEOMETRY_CLASSES,
  type TopologyCandidate,
  type TopologySignature,
} from "@vibeshape/protocol"
import {
  type Edge,
  type Face,
  getOC,
  measureShapeLinearProperties,
  measureShapeSurfaceProperties,
  type Shape3D,
  type Vector,
} from "replicad"

import { fitEdgeBezierChain } from "./edge-bezier-chain"
import { edgeDisplayPolyline } from "./edge-display-polyline"
import { nativeScope } from "./occt-native-scope"

type Vector3 = [number, number, number]
type ReferenceGeometry = NonNullable<TopologyCandidate["referenceGeometry"]>

interface TopologySample {
  candidateId: string
  kind: "vertex" | "edge" | "face"
  ownKey?: number
  boundaryKeys: number[]
  signature: Omit<TopologySignature, "adjacentGeometryClasses">
  referenceGeometry?: ReferenceGeometry
  edgePolyline?: Vector3[]
}

export interface TopologyCandidateContext {
  candidateId: string
  kind: TopologyCandidate["kind"]
  signature: TopologySignature
}

export interface TopologyCandidateAnnotations {
  semanticRole?(context: TopologyCandidateContext): string | undefined
  lineageTokens?(context: TopologyCandidateContext): string[]
}

export interface TopologyCaptureSnapshot {
  candidates: TopologyCandidate[]
  // Shape keys exist only long enough to join one OCCT evaluation's history to its candidates.
  transientShapeKeys: ReadonlyMap<string, number>
}

function readVector(vector: Vector): Vector3 {
  try {
    return vector.toTuple()
  } finally {
    vector.delete()
  }
}

function normalizedDirection(vector: Vector): Vector3 | undefined {
  const tuple = readVector(vector)
  const magnitude = Math.hypot(...tuple)
  if (!Number.isFinite(magnitude) || magnitude <= Number.EPSILON) {
    return undefined
  }
  return tuple.map((component) => component / magnitude) as Vector3
}

function readBounds(shape: Face | Edge) {
  const opencascade = getOC()
  const boundingBox = new opencascade.Bnd_Box_1()
  try {
    // Display triangulation changes BRepBndLib.Add bounds without changing the exact shape.
    opencascade.BRepBndLib.AddOptimal(shape.wrapped, boundingBox, false, true)
    if (boundingBox.IsVoid() || boundingBox.IsOpen())
      throw new Error("Topology signature bounds must be finite.")
    const coordinates = [
      { current: 0 },
      { current: 0 },
      { current: 0 },
      { current: 0 },
      { current: 0 },
      { current: 0 },
    ] as const
    Reflect.apply(boundingBox.Get, boundingBox, coordinates)
    return {
      min: [coordinates[0].current, coordinates[1].current, coordinates[2].current] as Vector3,
      max: [coordinates[3].current, coordinates[4].current, coordinates[5].current] as Vector3,
    }
  } finally {
    boundingBox.delete()
  }
}

type OcctCoordinate = Readonly<{
  X(): number
  Y(): number
  Z(): number
  delete(): void
}>

function readOcctCoordinate(coordinate: OcctCoordinate): Vector3 {
  try {
    return [coordinate.X(), coordinate.Y(), coordinate.Z()]
  } finally {
    coordinate.delete()
  }
}

function readCircularReferenceGeometry(edge: Edge): ReferenceGeometry | undefined {
  if (edge.geomType !== "CIRCLE") return undefined
  const opencascade = getOC()
  const adaptor = new opencascade.BRepAdaptor_Curve_2(edge.wrapped)
  try {
    const circle = adaptor.Circle()
    try {
      const position = circle.Position()
      try {
        const geometry = {
          center: readOcctCoordinate(position.Location()),
          xAxis: readOcctCoordinate(position.XDirection()),
          yAxis: readOcctCoordinate(position.YDirection()),
          normal: readOcctCoordinate(position.Direction()),
          radius: circle.Radius(),
        }
        if (adaptor.IsClosed()) return { kind: "circle-edge", ...geometry }
        const first = adaptor.FirstParameter()
        const last = adaptor.LastParameter()
        return {
          kind: "arc-edge",
          ...geometry,
          start: readOcctCoordinate(adaptor.Value(first)),
          middle: readOcctCoordinate(adaptor.Value((first + last) / 2)),
          end: readOcctCoordinate(adaptor.Value(last)),
        }
      } finally {
        position.delete()
      }
    } finally {
      circle.delete()
    }
  } finally {
    adaptor.delete()
  }
}

function readEllipticalReferenceGeometry(edge: Edge): ReferenceGeometry | undefined {
  if (edge.geomType !== "ELLIPSE") return undefined
  const opencascade = getOC()
  const adaptor = new opencascade.BRepAdaptor_Curve_2(edge.wrapped)
  try {
    const ellipse = adaptor.Ellipse()
    try {
      const position = ellipse.Position()
      try {
        const geometry = {
          center: readOcctCoordinate(position.Location()),
          xAxis: readOcctCoordinate(position.XDirection()),
          yAxis: readOcctCoordinate(position.YDirection()),
          normal: readOcctCoordinate(position.Direction()),
          majorRadius: ellipse.MajorRadius(),
          minorRadius: ellipse.MinorRadius(),
        }
        if (adaptor.IsClosed()) return { kind: "ellipse-edge", ...geometry }
        const first = adaptor.FirstParameter()
        const last = adaptor.LastParameter()
        return {
          kind: "elliptical-arc-edge",
          ...geometry,
          start: readOcctCoordinate(adaptor.Value(first)),
          middle: readOcctCoordinate(adaptor.Value((first + last) / 2)),
          end: readOcctCoordinate(adaptor.Value(last)),
        }
      } finally {
        position.delete()
      }
    } finally {
      ellipse.delete()
    }
  } finally {
    adaptor.delete()
  }
}

function splinePlane(face: Face, origin: Vector3, normal: Vector3): ReferenceGeometry | undefined {
  const occt = getOC()
  return nativeScope("Spline plane inspection", (own) => {
    // Surface_2 applies the face location. BSpline conversion is exact for Bezier and spline inputs.
    const surface = own(occt.BRep_Tool.Surface_2(face.wrapped))
    const handle = own(occt.GeomConvert.SurfaceToBSplineSurface(surface))
    const spline = handle.get()
    const tolerance = occt.Precision.Confusion()
    const nu = spline.NbUPoles()
    const nv = spline.NbVPoles()
    // Positive rational basis weights keep the entire surface inside the control net's slab.
    for (let u = 1; u <= nu; u++) {
      for (let v = 1; v <= nv; v++) {
        const [x, y, z] = readOcctCoordinate(spline.Pole(u, v))
        const distance =
          (x - origin[0]) * normal[0] + (y - origin[1]) * normal[1] + (z - origin[2]) * normal[2]
        if (!(Math.abs(distance) <= tolerance)) return undefined
      }
    }
    return { kind: "plane-face", origin, normal }
  })
}

function readAnalyticFaceGeometry(
  face: Face,
  normal: Vector3 | undefined,
  centroid: Vector3,
): ReferenceGeometry | undefined {
  if (face.geomType === "BSPLINE_SURFACE" || face.geomType === "BEZIER_SURFACE")
    return normal ? splinePlane(face, centroid, normal) : undefined
  if (!["PLANE", "CYLINDRE", "SPHERE"].includes(face.geomType)) return undefined
  const adaptor = new (getOC().BRepAdaptor_Surface_2)(face.wrapped, true)
  try {
    if (face.geomType === "PLANE") {
      const plane = adaptor.Plane()
      try {
        return normal
          ? { kind: "plane-face", origin: readOcctCoordinate(plane.Location()), normal }
          : undefined
      } finally {
        plane.delete()
      }
    }
    if (face.geomType === "SPHERE") {
      const sphere = adaptor.Sphere()
      try {
        return {
          kind: "sphere-face",
          center: readOcctCoordinate(sphere.Location()),
          radius: sphere.Radius(),
        }
      } finally {
        sphere.delete()
      }
    }
    const cylinder = adaptor.Cylinder()
    try {
      const axis = cylinder.Axis()
      try {
        return {
          kind: "cylinder-face",
          origin: readOcctCoordinate(cylinder.Location()),
          axis: readOcctCoordinate(axis.Direction()),
          radius: cylinder.Radius(),
        }
      } finally {
        axis.delete()
      }
    } finally {
      cylinder.delete()
    }
  } finally {
    adaptor.delete()
  }
}
function readFaceSample(face: Face, index: number): TopologySample {
  const properties = measureShapeSurfaceProperties(face)
  const edges = face.edges
  try {
    const direction = normalizedDirection(face.normalAt())
    const centroid = properties.centerOfMass
    const referenceGeometry = readAnalyticFaceGeometry(face, direction, centroid)
    return {
      candidateId: `face:${index}`,
      kind: "face",
      ownKey: face.hashCode,
      boundaryKeys: edges.map((edge) => edge.hashCode),
      ...(referenceGeometry ? { referenceGeometry } : {}),
      signature: {
        kind: "face",
        geometryClass: face.geomType,
        measure: properties.area,
        centroid,
        bounds: readBounds(face),
        ...(direction ? { direction, directionMode: "oriented" as const } : {}),
        boundaryCount: new Set(edges.map((edge) => edge.hashCode)).size,
      },
    }
  } finally {
    for (const edge of edges) edge.delete()
    properties.delete()
  }
}

const nonAnalyticalEdgeClasses: ReadonlySet<string> = new Set(NON_ANALYTICAL_EDGE_GEOMETRY_CLASSES)

function readBezierChainReferenceGeometry(
  edge: Edge,
  chainPoleBudget: number,
): ReferenceGeometry | undefined {
  const chain = fitEdgeBezierChain(edge)
  // Budget exhaustion omits the chain; Use then fails closed instead of truncating geometry.
  if (!chain || chain.poles.length > chainPoleBudget) return undefined
  return { kind: "bezier-chain-edge", poles: chain.poles, maxDeviation: chain.maxDeviation }
}

function readEdgeReferenceGeometry(
  edge: Edge,
  start: Vector3,
  end: Vector3,
  chainPoleBudget: number,
): ReferenceGeometry | undefined {
  if (edge.geomType === "LINE") return { kind: "line-edge" as const, start, end }
  if (nonAnalyticalEdgeClasses.has(edge.geomType)) {
    return readBezierChainReferenceGeometry(edge, chainPoleBudget)
  }
  return edge.geomType === "ELLIPSE"
    ? readEllipticalReferenceGeometry(edge)
    : readCircularReferenceGeometry(edge)
}

function readEdgeDisplayGeometry(
  edge: Edge,
  start: Vector3,
  end: Vector3,
  displayPointBudget: number,
) {
  if (displayPointBudget < 2) return undefined
  return edge.geomType === "LINE"
    ? [start, end]
    : edgeDisplayPolyline(edge, Math.min(1025, displayPointBudget))
}

type EdgeSampleBudgets = Readonly<{ chainPoles: number; displayPoints: number }>

/** Reads selectable reference and display geometry; singular boundaries publish neither. */
function readEdgeGeometry(edge: Edge, start: Vector3, end: Vector3, budgets: EdgeSampleBudgets) {
  if (getOC().BRep_Tool.Degenerated(edge.wrapped)) {
    return { chainPoleCount: 0, displayPointCount: 0, geometry: {} }
  }
  const referenceGeometry = readEdgeReferenceGeometry(edge, start, end, budgets.chainPoles)
  const edgePolyline = readEdgeDisplayGeometry(edge, start, end, budgets.displayPoints)
  return {
    chainPoleCount:
      referenceGeometry?.kind === "bezier-chain-edge" ? referenceGeometry.poles.length : 0,
    displayPointCount: edgePolyline?.length ?? 0,
    geometry: {
      ...(referenceGeometry ? { referenceGeometry } : {}),
      ...(edgePolyline ? { edgePolyline } : {}),
    },
  }
}

function readEdgeSample(edge: Edge, index: number, budgets: EdgeSampleBudgets) {
  const properties = measureShapeLinearProperties(edge)
  try {
    const direction = normalizedDirection(edge.tangentAt(0.5))
    const start = readVector(edge.startPoint)
    const end = readVector(edge.endPoint)
    // Singular surface boundaries remain topology, but cannot serve as selectable model curves.
    const { chainPoleCount, displayPointCount, geometry } = readEdgeGeometry(
      edge,
      start,
      end,
      budgets,
    )
    return {
      endpoints: [start, end] as const,
      chainPoleCount,
      displayPointCount,
      sample: {
        candidateId: `edge:${index}`,
        kind: "edge" as const,
        ownKey: edge.hashCode,
        boundaryKeys: [],
        signature: {
          kind: "edge" as const,
          geometryClass: edge.geomType,
          measure: properties.length,
          centroid: properties.centerOfMass,
          bounds: readBounds(edge),
          ...(direction ? { direction, directionMode: "axis" as const } : {}),
          boundaryCount: edge.isClosed ? 0 : 2,
        },
        ...geometry,
      },
    }
  } finally {
    properties.delete()
  }
}

function readVertexSample(position: Vector3, index: number): TopologySample {
  return {
    candidateId: `vertex:${index}`,
    kind: "vertex",
    boundaryKeys: [],
    signature: {
      kind: "vertex",
      geometryClass: "POINT",
      measure: 0,
      centroid: position,
      bounds: { min: position, max: position },
      boundaryCount: 0,
    },
    referenceGeometry: { kind: "vertex", position },
  }
}

function vertexSamples(edgeSamples: readonly ReturnType<typeof readEdgeSample>[]) {
  const positions = new Map<string, Vector3>()
  for (const { endpoints } of edgeSamples) {
    for (const position of endpoints) {
      const key = position.map((coordinate) => Math.round(coordinate * 1e9)).join(":")
      if (!positions.has(key)) positions.set(key, position)
    }
  }
  return [...positions.values()].map(readVertexSample)
}

function indexBoundaryFaces(samples: TopologySample[]) {
  const faces = new Map<number, TopologySample[]>()
  for (const sample of samples) {
    if (sample.kind !== "face") continue
    for (const key of new Set(sample.boundaryKeys)) {
      const owners = faces.get(key)
      if (owners) owners.push(sample)
      else faces.set(key, [sample])
    }
  }
  return faces
}

function adjacentClasses(sample: TopologySample, faces: Map<number, TopologySample[]>) {
  if (sample.kind !== "face") {
    const owners = sample.ownKey === undefined ? [] : (faces.get(sample.ownKey) ?? [])
    return owners.map((face) => face.signature.geometryClass).sort()
  }
  // Two faces can share multiple edges. Preserve distinct faces of the same class.
  const neighbors = new Set<TopologySample>()
  for (const key of sample.boundaryKeys) {
    for (const face of faces.get(key) ?? []) {
      if (face.candidateId !== sample.candidateId) neighbors.add(face)
    }
  }
  return Array.from(neighbors, (face) => face.signature.geometryClass).sort()
}

export function createTopologyCandidates(
  samples: TopologySample[],
  annotations: TopologyCandidateAnnotations = {},
): TopologyCandidate[] {
  const faces = indexBoundaryFaces(samples)
  return samples.map((sample) => {
    const signature: TopologySignature = {
      ...sample.signature,
      adjacentGeometryClasses: adjacentClasses(sample, faces),
    }
    const context: TopologyCandidateContext = {
      candidateId: sample.candidateId,
      kind: sample.kind,
      signature,
    }
    const semanticRole = annotations.semanticRole?.(context)
    return {
      candidateId: sample.candidateId,
      kind: sample.kind,
      ...(sample.kind === "face" ? { meshFaceId: sample.ownKey } : {}),
      signature,
      ...(sample.referenceGeometry ? { referenceGeometry: sample.referenceGeometry } : {}),
      ...(sample.edgePolyline ? { edgePolyline: sample.edgePolyline } : {}),
      lineageTokens: annotations.lineageTokens?.(context) ?? [],
      ...(semanticRole ? { semanticRole } : {}),
    }
  })
}

export function captureReplicadTopologyCandidates(
  shape: Shape3D,
  annotations: TopologyCandidateAnnotations = {},
) {
  return captureReplicadTopologySnapshot(shape, annotations).candidates
}

export function captureReplicadTopologySnapshot(
  shape: Shape3D,
  annotations: TopologyCandidateAnnotations = {},
): TopologyCaptureSnapshot {
  const faces: Face[] = []
  const edges: Edge[] = []
  try {
    faces.push(...shape.faces)
    edges.push(...shape.edges)
    let displayPoints = MAX_TOPOLOGY_DISPLAY_POLYLINE_POINTS
    let chainPoles = MAX_TOPOLOGY_BEZIER_CHAIN_POLES
    const capturedEdges = edges.map((edge, index) => {
      const sample = readEdgeSample(edge, index, { chainPoles, displayPoints })
      displayPoints -= sample.displayPointCount
      chainPoles -= sample.chainPoleCount
      return sample
    })
    const samples = [
      ...vertexSamples(capturedEdges),
      ...faces.map((face, index) => readFaceSample(face, index)),
      ...capturedEdges.map(({ sample }) => sample),
    ]
    return {
      candidates: createTopologyCandidates(samples, annotations),
      transientShapeKeys: new Map(
        samples.flatMap((sample) =>
          sample.ownKey === undefined ? [] : [[sample.candidateId, sample.ownKey]],
        ),
      ),
    }
  } finally {
    for (const face of faces) face.delete()
    for (const edge of edges) edge.delete()
  }
}
