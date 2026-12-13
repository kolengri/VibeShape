import { beforeAll, describe, expect, it } from "bun:test"
import { Edge, Face, getOC, makeCylinder, setOC } from "replicad"
import initializeOpenCascade from "replicad-opencascadejs"
import { vi } from "../../../tests/unit/support/bun-test"
import { createOcctCompound } from "./occt-compound"
import { trackNativeWrappers } from "./occt-native-tracking.test-support"
import { capturePatternTopology, captureReplicadTopologySnapshot } from "./topology-signatures"

beforeAll(async () => {
  const wasmBinary = await Bun.file(
    new URL("../node_modules/replicad-opencascadejs/src/replicad_single.wasm", import.meta.url),
  ).bytes()
  setOC(await Reflect.apply(initializeOpenCascade, undefined, [{ wasmBinary }]))
})

describe("exact topology signatures", () => {
  it("shares only identical Pattern subshapes while preserving local IDs and adjacency", () => {
    const first = makeCylinder(2, 4)
    const second = makeCylinder(2, 4, [10, 0, 0])
    const compound = createOcctCompound(getOC(), [first, second])
    const outputs = [{ shape: first }, { shape: second }]
    const bounds = vi.spyOn(getOC().BRepBndLib, "AddOptimal")
    const faces = vi.spyOn(Face.prototype, "isEqual")
    const edges = vi.spyOn(Edge.prototype, "isEqual")
    try {
      const aggregate = captureReplicadTopologySnapshot(compound)
      const reads = bounds.mock.calls.length
      const bodies = outputs.map(({ shape }) => captureReplicadTopologySnapshot(shape))
      bounds.mockClear()
      expect(capturePatternTopology(compound, outputs)).toEqual({ aggregate, bodies })
      expect(bounds).toHaveBeenCalledTimes(reads)
      bounds.mockClear()
      faces.mockReturnValue(false)
      edges.mockReturnValue(false)
      expect(capturePatternTopology(compound, outputs)).toEqual({ aggregate, bodies })
      expect(bounds).toHaveBeenCalledTimes(2 * reads)
    } finally {
      bounds.mockRestore()
      faces.mockRestore()
      edges.mockRestore()
      compound.delete()
      first.delete()
      second.delete()
    }
  })

  it("keeps curved edge and face signatures independent of display tessellation", () => {
    const outer = makeCylinder(34, 147)
    const bore = makeCylinder(31.6, 147)
    const tube = outer.cut(bore)
    try {
      const signatures = () =>
        captureReplicadTopologySnapshot(tube).candidates.map(({ kind, signature }) => ({
          kind,
          signature,
        }))
      const exact = signatures()
      const innerTop = exact.find(
        ({ kind, signature }) =>
          kind === "edge" &&
          signature.geometryClass === "CIRCLE" &&
          Math.abs(signature.measure - 2 * Math.PI * 31.6) < 1e-7 &&
          Math.abs(signature.centroid[2] - 147) < 1e-7,
      )
      expect(innerTop).toBeDefined()
      expect(innerTop?.signature.bounds.min[0]).toBeCloseTo(-31.6, 5)
      expect(innerTop?.signature.bounds.max[2]).toBeCloseTo(147, 5)
      for (const tolerance of [0.5, 0.05, 0.01]) {
        tube.mesh({ tolerance, angularTolerance: 0.1 })
        expect(signatures()).toEqual(exact)
      }
    } finally {
      tube.delete()
      bore.delete()
      outer.delete()
    }
  })
})

it("releases topology handles on a complete capture and an interrupted capture", () => {
  const original = getOC()
  const shape = makeCylinder(2, 4)
  const tracked = trackNativeWrappers(original)
  try {
    setOC(tracked.kernel)
    const result = captureReplicadTopologySnapshot(shape)
    expect(result.candidates.filter((c) => c.kind === "face")).toHaveLength(3)
    expect(tracked.leaks()).toEqual([])
    expect(() =>
      captureReplicadTopologySnapshot(shape, {
        semanticRole() {
          throw new Error("Interrupted")
        },
      }),
    ).toThrow("Interrupted")
    expect(tracked.live()).toBe(0)
    // The explorer has already acquired the faces when the first edge downcast fails.
    const cast = vi.spyOn(original.TopoDS, "Edge_1").mockImplementationOnce(() => {
      throw new Error("edge access failed")
    })
    try {
      expect(() => captureReplicadTopologySnapshot(shape)).toThrow("edge access failed")
      expect(tracked.live()).toBe(0)
    } finally {
      cast.mockRestore()
    }
  } finally {
    setOC(original)
    shape.delete()
  }
})
