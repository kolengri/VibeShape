import { Edge, Face, getOC, type Shape3D } from "replicad"
import type { TopAbs_ShapeEnum, TopoDS_Shape } from "replicad-opencascadejs"
import { nativeScope, type OwnNative } from "./occt-native-scope"

// Replicad's list accessors downcast Current() without releasing the original handle.
// Keep the same first-occurrence order and transient keys, including across seam edges.
function uniqueSubshapes<T>(
  shape: Shape3D | Face,
  kind: "TopAbs_FACE" | "TopAbs_EDGE",
  read: (current: TopoDS_Shape, key: number) => T,
) {
  const oc = getOC()
  const explorer = new oc.TopExp_Explorer_2(
    shape.wrapped,
    oc.TopAbs_ShapeEnum[kind] as TopAbs_ShapeEnum,
    oc.TopAbs_ShapeEnum.TopAbs_SHAPE as TopAbs_ShapeEnum,
  )
  const seen = new Set<number>()
  const result: T[] = []
  try {
    while (explorer.More()) {
      const current = explorer.Current()
      try {
        const key = current.HashCode(2147483647)
        if (!seen.has(key)) {
          seen.add(key)
          result.push(read(current, key))
        }
      } finally {
        current.delete()
      }
      explorer.Next()
    }
    return result
  } finally {
    explorer.delete()
  }
}

export function collectTopology(shape: Shape3D, own: OwnNative) {
  const oc = getOC()
  const faces = uniqueSubshapes(shape, "TopAbs_FACE", (raw) => own(new Face(oc.TopoDS.Face_1(raw))))
  const edges = uniqueSubshapes(shape, "TopAbs_EDGE", (raw) => own(new Edge(oc.TopoDS.Edge_1(raw))))
  return { faces, edges }
}

export function faceBoundaryKeys(face: Face) {
  return uniqueSubshapes(face, "TopAbs_EDGE", (_, key) => key)
}

function direction(vector: {
  X(): number
  Y(): number
  Z(): number
}): [number, number, number] | undefined {
  const x = vector.X(),
    y = vector.Y(),
    z = vector.Z()
  const length = Math.hypot(x, y, z)
  if (!Number.isFinite(length) || length <= Number.EPSILON) return undefined
  return [x / length, y / length, z / length]
}

// Sample the same UV/parameter midpoints as Replicad without retaining temporary
// points, vectors or face adaptors until the JS garbage collector runs.
export function faceDirection(face: Face) {
  const oc = getOC()
  return nativeScope("Topology face normal", (own) => {
    const { uMin, uMax, vMin, vMax } = face.UVBounds
    const normal = own(new oc.gp_Vec_1())
    const props = own(new oc.BRepGProp_Face_2(face.wrapped, false))
    props.Normal((uMin + uMax) * 0.5, (vMin + vMax) * 0.5, own(new oc.gp_Pnt_1()), normal)
    return direction(normal)
  })
}

export function edgeFrame(curve: Edge["curve"]) {
  const oc = getOC()
  return nativeScope("Topology curve samples", (own) => {
    const adaptor = curve.wrapped
    const first = adaptor.FirstParameter()
    const last = adaptor.LastParameter()
    const tangent = own(new oc.gp_Vec_1())
    adaptor.D1(first + (last - first) * 0.5, own(new oc.gp_Pnt_1()), tangent)
    const point = (parameter: number): [number, number, number] => {
      const p = own(adaptor.Value(parameter))
      return [p.X(), p.Y(), p.Z()]
    }
    return { direction: direction(tangent), start: point(first), end: point(last) }
  })
}
