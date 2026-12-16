import { positionPrintPlateMesh, printPlateBoundsFit } from "@vibeshape/domain/print-plates"
import type { PrintPlateExport } from "@vibeshape/protocol"

export function placePrintPlateBody(
  name: string,
  vertices: number[],
  plate: PrintPlateExport,
  index: number,
) {
  const pose = plate.poses[index]
  if (!pose) throw new Error("Print plate placements do not match the exported bodies.")
  if (!printPlateBoundsFit(positionPrintPlateMesh(vertices, pose, vertices), plate.bed))
    throw new Error(`${name} falls outside the saved print bed.`)
  // The editor measures from the bed center. Export starts at the lower-left bed corner.
  const originX = plate.bed.width / 2
  const originY = plate.bed.depth / 2
  for (let offset = 0; offset < vertices.length; offset += 3) {
    vertices[offset] = (vertices[offset] as number) + originX
    vertices[offset + 1] = (vertices[offset + 1] as number) + originY
  }
}
