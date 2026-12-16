import { afterEach, beforeAll, describe, expect, it } from "bun:test"
import { readFileSync } from "node:fs"
import { type Shape3D, setOC } from "replicad"
import initializeOpenCascade, { type OpenCascadeInstance } from "replicad-opencascadejs"
import { inspectOcctBody } from "./occt-body-validation"
import { trackNativeWrappers } from "./occt-native-tracking.test-support"
import { createOcctBox, createOcctCylinder, cutOcctShapes } from "./occt-shapes"
import { cutOcctShapeWithClearance, SubtractClearanceError } from "./occt-subtract-clearance"

let occt: OpenCascadeInstance
beforeAll(async () => {
  const wasmBinary = readFileSync(
    new URL("../node_modules/replicad-opencascadejs/src/replicad_single.wasm", import.meta.url),
  )
  occt = await Reflect.apply(initializeOpenCascade, undefined, [{ wasmBinary }])
  setOC(occt)
})

const owned: Shape3D[] = []
function own(shape: Shape3D) {
  owned.push(shape)
  return shape
}
afterEach(() => {
  for (const shape of owned.splice(0).reverse()) shape.delete()
})

function volume(shape: Shape3D) {
  return inspectOcctBody(occt, shape).volume
}

describe("Subtract clearance with pinned OCCT", () => {
  it("increases a through-cut radius by 0.2 mm and leaves both sources unchanged", () => {
    const target = own(createOcctBox(occt, [20, 20, 10]))
    const tool = own(createOcctCylinder(occt, 5, 14, [0, 0, -2]))
    const nominal = own(cutOcctShapes(occt, target, tool))
    const clearance = own(cutOcctShapeWithClearance(occt, target, tool, 0.2))
    expect(volume(nominal)).toBeCloseTo(4000 - Math.PI * 5 ** 2 * 10, 5)
    expect(volume(clearance)).toBeCloseTo(4000 - Math.PI * 5.2 ** 2 * 10, 5)
    expect(volume(target)).toBeCloseTo(4000, 5)
    expect(volume(tool)).toBeCloseTo(Math.PI * 5 ** 2 * 14, 5)
  })

  it("extends the bottom of a blind cylinder and rounds its offset shoulder", () => {
    const target = own(createOcctBox(occt, [20, 20, 10]))
    const tool = own(createOcctCylinder(occt, 5, 9, [0, 0, 3]))
    const result = own(cutOcctShapeWithClearance(occt, target, tool, 0.2))
    const faces = result.faces
    try {
      expect(faces.some((face) => face.geomType === "TORUS")).toBe(true)
      expect(
        faces.some((face) => face.geomType === "PLANE" && Math.abs(face.center.z - 2.8) < 1e-7),
      ).toBe(true)
    } finally {
      for (const face of faces) face.delete()
    }
  })

  it("rounds the corners of a box-shaped tool instead of scaling it", () => {
    const target = own(createOcctBox(occt, [20, 20, 10]))
    const tool = own(createOcctBox(occt, [6, 8, 14], false, [0, 0, -2]))
    const result = own(cutOcctShapeWithClearance(occt, target, tool, 0.2))
    const offsetArea = 6 * 8 + 2 * (6 + 8) * 0.2 + Math.PI * 0.2 ** 2
    expect(volume(result)).toBeCloseTo(4000 - offsetArea * 10, 5)
  })

  it("rejects an oversized tool and a tool that removes no material", () => {
    const target = own(createOcctBox(occt, [2, 2, 2]))
    const tool = own(createOcctCylinder(occt, 0.5, 4, [0, 0, -1]))
    const disjoint = own(createOcctCylinder(occt, 0.5, 4, [5, 0, -1]))
    expect(() => cutOcctShapeWithClearance(occt, target, tool, 5)).toThrow(SubtractClearanceError)
    expect(() => cutOcctShapeWithClearance(occt, target, disjoint, 0.2)).toThrow(
      "removes no material",
    )
    expect(volume(target)).toBeCloseTo(8, 5)
    expect(volume(tool)).toBeCloseTo(Math.PI, 5)
  })

  it("releases temporary native wrappers after successful and failed cuts", () => {
    const tracked = trackNativeWrappers(occt)
    setOC(tracked.kernel)
    try {
      const target = createOcctBox(tracked.kernel, [20, 20, 10])
      const tool = createOcctCylinder(tracked.kernel, 5, 14, [0, 0, -2])
      try {
        const baseline = tracked.live()
        cutOcctShapeWithClearance(tracked.kernel, target, tool, 0.2).delete()
        expect(tracked.live()).toBe(baseline)
        expect(() => cutOcctShapeWithClearance(tracked.kernel, target, tool, 20)).toThrow(
          SubtractClearanceError,
        )
        expect(tracked.live()).toBe(baseline)
      } finally {
        tool.delete()
        target.delete()
      }
      expect(tracked.leaks()).toEqual([])
    } finally {
      setOC(occt)
    }
  })
})
