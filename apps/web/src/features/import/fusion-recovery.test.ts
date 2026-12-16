import { describe, expect, it } from "bun:test"
import type { ImportedSolidSignature } from "@vibeshape/domain/part-design-import"
import { fusionRecipe, matchesRecoveredBody, recognizeFusionBody } from "./fusion-recovery"

const block: ImportedSolidSignature = {
  faceCount: 6,
  edgeCount: 24,
  volume: 2000,
  area: 1000,
  centroid: [15, 5, 10],
  bounds: { min: [10, 0, 0], max: [20, 10, 20] },
}
const cylinder = {
  ...block,
  volume: 500 * Math.PI,
  area: 250 * Math.PI,
  faceCount: 3,
  edgeCount: 6,
}
function recipe(signature: ImportedSolidSignature) {
  const model = recognizeFusionBody(signature)
  if (!model) throw new Error("Missing reconstruction")
  return fusionRecipe(model)
}
describe("recover editable Fusion bodies", () => {
  it("centers stock at the captured position and rejects asymmetric or mismatched copies", () => {
    expect(recipe(block).features[0]?.parameters).toMatchObject({
      centered: true,
      width: { value: 10 },
      height: { value: 20 },
      origin: { x: { value: 15 }, z: { value: 10 } },
    })
    expect(recognizeFusionBody({ ...block, centroid: [15, 6, 10] })).toBeNull()
    expect(recognizeFusionBody({ ...block, volume: 1999 })).toBeNull()
    const shape = {
      ...block,
      edgeCount: 12,
      surfaceArea: 1000,
      solidCount: 1,
      valid: true as const,
    }
    expect(matchesRecoveredBody(block, shape)).toBe(true)
    expect(matchesRecoveredBody(block, { ...shape, edgeCount: 25 })).toBe(false)
    expect(matchesRecoveredBody(block, { ...shape, surfaceArea: 999 })).toBe(false)
  })
  it("recovers both equal end chamfers without accepting an inconsistent surface area", () => {
    const ends = {
      ...cylinder,
      volume: (500 - 28 / 3) * Math.PI,
      area: (212 + 18 * Math.SQRT2) * Math.PI,
      faceCount: 5,
      edgeCount: 14,
    }
    expect(recipe(ends).features.at(-1)?.parameters.distance).toMatchObject({
      value: expect.closeTo(1, 6),
    })
    expect(recognizeFusionBody({ ...ends, area: ends.area + 1 })).toBeNull()
  })
  it("reconstructs concentric through bores as a separate editable tool and cut", () => {
    for (const [stock, faces, edges] of [
      [block, 7, 30],
      [cylinder, 4, 12],
    ] as const) {
      const drilled = {
        ...stock,
        faceCount: faces,
        edgeCount: edges,
        volume: stock.volume - 80 * Math.PI,
        area: stock.area + 72 * Math.PI,
      }
      const { features } = recipe(drilled)
      expect(features[1]?.parameters.radius).toMatchObject({ value: expect.closeTo(2, 6) })
      expect(features[2]?.dependencies).toEqual(features.slice(0, 2).map((f) => f.id))
      expect(features[2]?.parameters.operation).toBe("subtract")
    }
  })
})
