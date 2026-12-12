import { afterEach, expect, it, mock } from "bun:test"
import type { Edge } from "replicad"

const native = (() => ({
  point: (t: number) => [Math.cos(t), Math.sin(t), 0],
  first: 0,
  last: Math.PI * 2,
  points: 0,
  evaluations: 0,
  deletedPoints: 0,
  deletedAdaptors: 0,
  failRelease: false,
}))()
mock.module("replicad", () => ({
  getOC: () => ({
    gp_Pnt_1: class {
      coordinates: number[] = []
      constructor() {
        native.points++
      }
      X() {
        return this.coordinates[0]
      }
      Y() {
        return this.coordinates[1]
      }
      Z() {
        return this.coordinates[2]
      }
      delete() {
        native.deletedPoints++
        if (native.failRelease) throw new Error("Point release failed")
      }
    },
    BRepAdaptor_Curve_2: class {
      FirstParameter() {
        return native.first
      }
      LastParameter() {
        return native.last
      }
      D0(t: number, point: { coordinates: number[] }) {
        native.evaluations++
        point.coordinates = native.point(t)
      }
      delete() {
        native.deletedAdaptors += 1
      }
    },
  }),
}))

const { edgeDisplayPolyline } = await import("./edge-display-polyline")
const edge = { wrapped: {} } as Edge

afterEach(() => {
  expect(native.points).toBe(1)
  expect(native.deletedPoints).toBe(native.points)
  expect(native.deletedAdaptors).toBe(1)
  native.point = (t) => [Math.cos(t), Math.sin(t), 0]
  native.first = 0
  native.last = Math.PI * 2
  native.failRelease = false
  native.evaluations = 0
  native.points = 0
  native.deletedPoints = 0
  native.deletedAdaptors = 0
})

it("samples a closed curve with bounded display error and releases native coordinates", () => {
  const points = edgeDisplayPolyline(edge)
  expect(points).toBeDefined()
  if (!points) throw new Error("Expected a display polyline.")
  expect(points.length).toBeGreaterThan(16)
  expect(points[0]).toEqual([1, 0, 0])
  expect(points.at(-1)?.[0]).toBeCloseTo(1)
  for (let index = 1; index < points.length; index += 1) {
    const a = points[index - 1]
    const b = points[index]
    if (!a || !b) throw new Error("Expected adjacent samples.")
    expect(1 - Math.hypot((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)).toBeLessThanOrEqual(0.025)
  }
})

it("does not require an analytical curve class to produce a display polyline", () => {
  native.first = -1
  native.last = 1
  native.point = (t) => [t * 20, t * t * 12, t * t * t * 8]
  const points = edgeDisplayPolyline(edge)
  expect(points?.[0]).toEqual([-20, 12, -8])
  expect(points?.at(-1)).toEqual([20, 12, 8])
})

it("stops sampling at the caller's remaining aggregate budget", () => {
  native.first = -1
  native.last = 1
  native.point = (t) => [t * 20, t * t * 12, t * t * t * 8]
  expect(edgeDisplayPolyline(edge, 2)).toBeUndefined()
  expect(native.evaluations).toBeLessThanOrEqual(50)
})

it("omits display geometry when the bounded approximation cannot represent the curve", () => {
  native.point = (t) => [Math.cos(t) * 1e9, Math.sin(t) * 1e9, 0]
  expect(edgeDisplayPolyline(edge)).toBeUndefined()
  expect(native.evaluations).toBeLessThan(3100)
})

it("still releases the curve adaptor if the scratch point fails to release", () => {
  native.failRelease = true
  expect(edgeDisplayPolyline(edge)).toBeUndefined()
  expect(native.deletedAdaptors).toBe(1)
})

it("omits non-finite display coordinates without retaining native resources", () => {
  native.point = () => [NaN, 0, 0]
  expect(edgeDisplayPolyline(edge)).toBeUndefined()
})
