import { describe, expect, it } from "bun:test"
import type { PrintPreparationMesh } from "@vibeshape/protocol"
import { BoxGeometry, type BufferGeometry, OctahedronGeometry, SphereGeometry } from "three"
import { preparePrintMeshes } from "./index"
import { rotate as rotatePrintPoint } from "./mesh-geometry"
import { createPrintOrientationAnalysis, type OrientationStressSample } from "./orientation"
import { extrudeProfile } from "./profile-mesh"

const level = { rotationX: 0, rotationY: 0, rotationZ: 0 }
const anisotropic: OrientationStressSample = { position: [1, 0, 1], stress: [4, 6, 1, 0, 0, 0] }

function mesh(geometry: BufferGeometry): PrintPreparationMesh {
  const vertices = Array.from(geometry.getAttribute("position").array)
  const triangles = geometry.index
    ? Array.from(geometry.index.array)
    : Array.from({ length: vertices.length / 3 }, (_, i) => i)
  geometry.dispose()
  return { name: "test body", vertices, triangles }
}

function plate(z = 0, x = 0) {
  return mesh(new BoxGeometry(10, 10, 2).translate(x, 0, z + 1))
}

function channel() {
  return extrudeProfile(
    "C section",
    [
      [0, 0],
      [20, 0],
      [20, 4],
      [4, 4],
      [4, 16],
      [20, 16],
      [20, 20],
      [0, 20],
    ],
    [1, 0, 0],
    0,
    8,
  )
}

describe("geometric support estimate", () => {
  it("measures all bodies together in the same axes as the prepared copy", () => {
    const meshes = [plate(3, -20), plate(9, 5)]
    const study = createPrintOrientationAnalysis(meshes)
    expect(study.evaluate(level).dimensionsMm).toEqual([35, 10, 8])
    expect(study.evaluate({ ...level, rotationZ: 90 }).dimensionsMm).toEqual([10, 35, 8])
    const rotation = { rotationX: 34, rotationY: -12, rotationZ: 53 }
    const estimate = study.evaluate(rotation)
    const prepared = preparePrintMeshes({ meshes, settings: { ...rotation, supports: false } })
    for (const axis of [0, 1, 2] as const)
      expect(estimate.dimensionsMm[axis]).toBeCloseTo(prepared.report.bounds[axis], 8)
  })

  it("sums independent gaps on a common bed and stops at the nearest lower body", () => {
    const study = createPrintOrientationAnalysis([plate(), plate(6), plate(15)])
    const result = study.evaluate(level)
    expect(result.supportVolumeCm3).toBeCloseTo(1.1, 7)
    expect(result.columns.length).toBeGreaterThan(0)
    expect(result.columns.length).toBeLessThanOrEqual(1024)
    expect(result.columnWidthMm).toBeGreaterThan(0)
    expect(
      result.columns.every(({ top, bottom }) =>
        Math.abs(top - 6) < 1e-7
          ? Math.abs(bottom - 2) < 1e-7
          : Math.abs(top - 15) < 1e-7 && Math.abs(bottom - 8) < 1e-7,
      ),
    ).toBe(true)
    expect(
      createPrintOrientationAnalysis([plate(), plate(2)]).evaluate(level).supportVolumeCm3,
    ).toBe(0)
  })
  it("does not count support inside intersecting bodies", () => {
    const result = createPrintOrientationAnalysis([plate(), plate(1), plate(2.5)]).evaluate(level)
    expect(result.supportVolumeCm3).toBe(0)
    expect(result.columns).toEqual([])
  })
  it("counts coincident overhangs once, including partial overlap in either body order", () => {
    const base = mesh(new BoxGeometry(15, 10, 2).translate(0, 0, 1))
    const volume = (...plates: PrintPreparationMesh[]) =>
      createPrintOrientationAnalysis([base, ...plates]).evaluate(level).supportVolumeCm3
    expect(volume(plate(10), plate(10))).toBeCloseTo(0.8, 7)
    const left = plate(10, -2.5)
    for (const z of [10, 10.001]) {
      const right = plate(z, 2.5)
      // An 8 mm gap across 150 mm² plus the small step across the right-only strip.
      const expected = 1.2 + (z - 10) * 0.05
      expect(volume(left, right)).toBeCloseTo(expected, 2)
      expect(volume(right, left)).toBeCloseTo(expected, 2)
    }
  })
  it("integrates partial occlusion by tracing both to the plate and to the model", () => {
    const result = createPrintOrientationAnalysis([plate(), plate(10, 5)]).evaluate(level)
    // Half of the upper plate sees 8 mm of air and the rest sees 10 mm.
    expect(result.supportVolumeCm3).toBeCloseTo(0.9, 2)
    expect(
      result.columns.every(({ x, bottom }) => Math.abs(bottom - (x < 2.5 ? 2 : 0)) < 1e-6),
    ).toBe(true)
    expect(result.columns.some((c) => c.bottom === 0)).toBe(true)
    expect(result.columns.some((c) => c.bottom > 0)).toBe(true)
  })
  it("keeps a recessed cavity's columns in the same frame as print preparation after yaw and translation", () => {
    const source = channel()
    source.vertices = source.vertices.map((n) => n + 20_000)
    const study = createPrintOrientationAnalysis([source])
    const rotated = study.evaluate({ ...level, rotationZ: 90 })
    expect(rotated.supportVolumeCm3).toBeCloseTo(1.536, 7)
    expect(
      rotated.columns.every(
        ({ x, y, bottom, top }) =>
          Math.abs(x) <= 4 &&
          y >= -6 &&
          y <= 10 &&
          Math.abs(bottom - 4) < 1e-6 &&
          Math.abs(top - 16) < 1e-6,
      ),
    ).toBe(true)
    expect(study.evaluate({ ...level, rotationX: 90 }).supportVolumeCm3).toBe(0)
    expect(study.evaluate(level).supportVolumeCm3).toBeCloseTo(rotated.supportVolumeCm3, 7)
  })
  it("excludes a 45 degree face and counts the projected wedge below a flatter face", () => {
    const square = mesh(new BoxGeometry(10, 10, 10))
    const study = createPrintOrientationAnalysis([square])
    expect(study.evaluate({ ...level, rotationX: 45 }).supportVolumeCm3).toBe(0)
    // Width 10, horizontal run 10 cos(30°), rise 10 sin(30°).
    expect(study.evaluate({ ...level, rotationX: 30 }).supportVolumeCm3).toBeCloseTo(
      Math.sqrt(3) / 8,
      3,
    )
  })
})

describe("orientation search", () => {
  it("returns geometric advice only without stress, including for multiple bodies", () => {
    const search = createPrintOrientationAnalysis([plate(), plate(10)]).search()
    expect(search).toMatchObject({
      strongest: null,
      balanced: null,
      worstRisk: null,
      fewestSupports: {
        supportVolumeCm3: 0,
        columns: [],
        heat: null,
        peakTensionMPa: null,
        risk: null,
      },
    })
  })
  it("ranks loaded poses consistently with manual evaluation and preserves source meshes", () => {
    const source = channel(),
      before = structuredClone(source)
    const study = createPrintOrientationAnalysis([source], [anisotropic])
    const result = study.search()
    expect(result.strongest?.risk).toBeCloseTo(1, 7)
    expect(result.strongest?.supportVolumeCm3).toBeCloseTo(1.536, 7)
    expect(result.worstRisk).toBeCloseTo(6, 7)
    expect(result.fewestSupports.supportVolumeCm3).toBe(0)
    expect(result.fewestSupports.risk).toBeCloseTo(4, 7)
    expect(result.balanced?.risk).toBeGreaterThanOrEqual(1)
    expect(result.balanced?.risk).toBeLessThanOrEqual(4)
    expect(result.balanced?.supportVolumeCm3).toBeLessThanOrEqual(1.536)
    for (const pose of [result.strongest, result.balanced, result.fewestSupports]) {
      if (!pose) throw new Error("Missing loaded pose")
      expect(pose).toEqual(study.evaluate(pose.rotation))
    }
    expect(study.search()).toEqual(result)
    expect(source).toEqual(before)
  })
  it("seats an oblique flat face even when none is axis-aligned", () => {
    const source = plate()
    for (let i = 0; i < source.vertices.length; i += 3) {
      const [x = 0, y = 0, z = 0] = source.vertices.slice(i, i + 3)
      source.vertices.splice(i, 3, ...rotatePrintPoint([x, y, z], 24, -37, 16))
    }
    const choice = createPrintOrientationAnalysis([source]).search().fewestSupports
    const prepared = preparePrintMeshes({
      meshes: [source],
      settings: { ...choice.rotation, supports: false },
    })
    expect(choice.supportVolumeCm3).toBe(0)
    expect(choice.dimensionsMm[2]).toBeCloseTo(2, 7)
    expect(prepared.report.bounds[2]).toBeCloseTo(2, 7)
  })
  it("compares spherical directions on curved geometry while bounding the candidate count", () => {
    const source = mesh(new SphereGeometry(10, 24, 16))
    const result = createPrintOrientationAnalysis(
      [source],
      [{ position: [0, 0, 0], stress: [2, 2, 2, 0, 0, 0] }],
    ).search()
    expect(result.candidateCount).toBeGreaterThan(24)
    expect(result.candidateCount).toBeLessThanOrEqual(64)
    expect(result.fewestSupports.supportVolumeCm3).toBeGreaterThan(0)
    expect(result.strongest?.risk).toBe(2)
    expect(result.worstRisk).toBe(2)
    expect(result.strongest?.rotation).toEqual(result.fewestSupports.rotation)
  })
  it("rejects a point seat even when it has the least tension", () => {
    const study = createPrintOrientationAnalysis([mesh(new OctahedronGeometry(10))], [anisotropic])
    expect(study.evaluate(level).risk).toBeCloseTo(1, 7)
    expect(study.search().strongest?.risk).toBeGreaterThan(3)
  })
  it("reports an unavailable search on an all-spike solid but retains manual evaluation", () => {
    const star = mesh(new OctahedronGeometry(10))
    const triangles: number[] = []
    // Dent each triangular face toward the origin, leaving only isolated spikes on the convex hull.
    const originalLength = star.vertices.length
    for (let i = 0; i < originalLength; i += 9) {
      const center = star.vertices.length / 3
      for (let j = 0; j < 3; j++) {
        triangles.push(i / 3 + j, i / 3 + ((j + 1) % 3), center)
        star.vertices.push(
          0.12 *
            ((star.vertices[i + j] ?? 0) +
              (star.vertices[i + j + 3] ?? 0) +
              (star.vertices[i + j + 6] ?? 0)),
        )
      }
    }
    star.triangles = triangles
    const study = createPrintOrientationAnalysis([star])
    expect(study.search).toThrow("print-analysis.no-stable-orientation")
    expect(study.evaluate(level).supportVolumeCm3).toBeGreaterThan(0)
  })
})

describe("interlayer tension", () => {
  it("retains tensile bands in a narrow rib above a broad compressed base", () => {
    const rib = extrudeProfile(
      "Rib",
      [
        [0, 0],
        [17, 0],
        [17, 10],
        [9, 10],
        [9, 17],
        [8, 17],
        [8, 10],
        [0, 10],
      ],
      [1, 0, 0],
      8.5,
      17,
    )
    const samples: OrientationStressSample[] = []
    for (let z = 0.5; z < 17; z++) {
      const inset = z < 10 ? 0 : 8
      const zz = z > 15 ? 10 : -1
      for (let y = 0.5; y < 17; y++)
        for (let x = inset + 0.5; x < 17 - inset; x++)
          samples.push({ position: [x, y, z], stress: [1, 1, zz, 0, 0, 0] })
    }
    expect(samples).toHaveLength(3009)
    const study = createPrintOrientationAnalysis([rib], samples)
    expect(study.evaluate(level).risk).toBeCloseTo(10, 7)
    expect(study.evaluate({ ...level, rotationX: 90 }).risk).toBeCloseTo(1, 7)
    const strongest = study.search().strongest
    expect(strongest?.rotation).not.toEqual(level)
    expect(strongest?.risk).toBeLessThanOrEqual(1)
  })
  it("uses signed tensor shear in XYZ order, ignores yaw and clips compression", () => {
    const study = createPrintOrientationAnalysis(
      [plate()],
      [{ position: [0, 0, 1], stress: [2, 4, 8, 3, -2, -1] }],
    )
    // n = (-1/2, sqrt(6)/4, sqrt(6)/4).
    for (const rotationZ of [-115, 0, 72]) {
      const result = study.evaluate({ rotationX: 45, rotationY: 30, rotationZ })
      expect(result.peakTensionMPa).toBeCloseTo(3.5 - Math.sqrt(6) / 2, 8)
    }
    const compressed = createPrintOrientationAnalysis(
      [plate()],
      [{ position: [0, 0, 1], stress: [-1, -2, -3, 0, 0, 0] }],
    ).search()
    expect(compressed.strongest?.risk).toBe(0)
    expect(compressed.balanced?.risk).toBe(0)
    expect(compressed.worstRisk).toBe(0)
  })
  it("maps local stress to the nearest sample in source vertex order and measures the worst loaded band", () => {
    const box = mesh(new BoxGeometry(4, 4, 100))
    const samples = Array.from({ length: 64 }, (_, i): OrientationStressSample => {
      const x = (i % 4) - 1.5,
        y = (Math.floor(i / 4) % 4) - 1.5,
        z = 20 * (Math.floor(i / 16) - 1.5)
      return { position: [x, y, z], stress: [0, 0, z > 0 && x < 0 ? 8 : 0, 0, 0, 0] }
    }).reverse()
    const study = createPrintOrientationAnalysis([box], samples)
    const pose = study.evaluate(level)
    expect(pose.peakTensionMPa).toBe(8)
    expect(pose.risk).toBeCloseTo(Math.sqrt(8 * 4), 7)
    expect(pose.heat?.[0]).toEqual(
      box.vertices.flatMap((x, i) =>
        i % 3 === 0 ? [x < 0 && (box.vertices[i + 2] ?? 0) > 0 ? 8 : 0] : [],
      ),
    )
    expect(study.evaluate({ ...level, rotationX: 180 }).risk).toBeCloseTo(Math.sqrt(8 * 4), 7)
    expect(study.evaluate({ ...level, rotationX: 90 }).heat?.[0]?.every((x) => x === 0)).toBe(true)
  })
})

describe("orientation analysis admission", () => {
  it("fails closed on invalid topology, malformed rotations and invalid or ambiguous stress data", () => {
    const box = plate()
    for (const source of [
      [],
      [{ ...box, triangles: box.triangles.slice(3) }],
      [{ ...box, triangles: [...box.triangles].reverse() }],
      [{ ...box, vertices: [NaN, ...box.vertices.slice(1)] }],
      [{ ...box, triangles: [10000, ...box.triangles.slice(1)] }],
    ]) {
      expect(() => createPrintOrientationAnalysis(source)).toThrow("print-analysis.invalid-mesh")
    }
    expect(() =>
      createPrintOrientationAnalysis([box]).evaluate({ ...level, rotationY: 181 }),
    ).toThrow("print-analysis.invalid-rotation")
    expect(() =>
      createPrintOrientationAnalysis([box], [{ ...anisotropic, stress: [0, 0, NaN, 0, 0, 0] }]),
    ).toThrow("print-analysis.invalid-stress")
    expect(() => createPrintOrientationAnalysis([box, plate(8)], [anisotropic])).toThrow(
      "print-analysis.stress-requires-one-body",
    )
  })
  it("checks aggregate budgets before building spatial indexes", () => {
    const oversized = { ...plate(), triangles: new Array<number>(3 * 125001).fill(0) }
    expect(() => createPrintOrientationAnalysis([oversized, oversized])).toThrow(
      "print-analysis.complexity-limit",
    )
    expect(() =>
      createPrintOrientationAnalysis(
        [plate()],
        new Array<OrientationStressSample>(100001).fill(anisotropic),
      ),
    ).toThrow("print-analysis.complexity-limit")
  })
})
