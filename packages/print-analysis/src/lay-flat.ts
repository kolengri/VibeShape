import { type PrintPreparationMesh, printPreparationResultSchema } from "@vibeshape/protocol"
import {
  bedRotation,
  EPS,
  meshPoints,
  type Point,
  printRotationSchema,
  sub,
  undoPrintRotation,
} from "./mesh-geometry"

const meshSchema = printPreparationResultSchema.shape.meshes.element
/** Derive source-copy rotation from a disposable triangle in the currently prepared mesh. */
export function layPrintFacetOnBed(
  raw: PrintPreparationMesh,
  triangleIndex: number,
  currentRotation: { rotationX: number; rotationY: number; rotationZ: number },
): { rotationX: number; rotationY: number; rotationZ: 0 } {
  const mesh = meshSchema.parse(raw)
  const rotation = printRotationSchema.parse(currentRotation)
  const index = meshSchema.shape.triangles.element
    .max(mesh.triangles.length / 3 - 1)
    .parse(triangleIndex)
  const points = meshPoints(mesh)
  const [a, b, c] = mesh.triangles.slice(index * 3, index * 3 + 3).map((i) => points[i])
  if (!a || !b || !c) throw new Error("print-analysis.missing-facet-vertex")
  const ab = sub(b, a)
  const ac = sub(c, a)
  const cross: Point = [
    ab[1] * ac[2] - ab[2] * ac[1],
    ab[2] * ac[0] - ab[0] * ac[2],
    ab[0] * ac[1] - ab[1] * ac[0],
  ]
  const magnitude = Math.hypot(...cross)
  if (magnitude <= EPS) throw new Error("print-analysis.degenerate-facet")
  const normal: Point = [cross[0] / magnitude, cross[1] / magnitude, cross[2] / magnitude]
  return bedRotation(undoPrintRotation(normal, rotation))
}
