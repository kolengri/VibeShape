import { describe, expect, it } from "bun:test"
import { OrthographicCamera, Vector3 } from "three"
import { defaultNavigationPreferences } from "./navigation-preferences"
import { applySpatialCameraMotion } from "./spatial-navigation"

const noMotion = { horizontal: 0, vertical: 0, zoom: 0, pitch: 0, yaw: 0, roll: 0 }

function view() {
  const camera = new OrthographicCamera(-12, 12, 10, -10)
  const target = new Vector3()
  camera.position.set(0, 0, 100)
  camera.lookAt(target)
  return { camera, target }
}

describe("spatial camera navigation", () => {
  it("pans in the camera plane and preserves distance and zoom", () => {
    const { camera, target } = view()
    applySpatialCameraMotion(
      camera,
      target,
      { ...noMotion, horizontal: 1, vertical: -0.5 },
      0.05,
      defaultNavigationPreferences,
    )
    expect(target.toArray()).toEqual([1, -0.5, 0])
    expect(camera.position.toArray()).toEqual([1, -0.5, 100])
    expect(camera.zoom).toBe(1)
  })

  it("orbits about the target, rolls the camera up vector and reverses zoom on request", () => {
    const { camera, target } = view()
    applySpatialCameraMotion(camera, target, { ...noMotion, yaw: 1, roll: 1, zoom: 1 }, 0.05, {
      ...defaultNavigationPreferences,
      reverseZoom: true,
    })
    expect(target.toArray()).toEqual([0, 0, 0])
    expect(camera.position.distanceTo(target)).toBeCloseTo(100, 10)
    expect(camera.position.x).toBeGreaterThan(0)
    expect(camera.up.x).toBeLessThan(0)
    expect(camera.up.length()).toBeCloseTo(1, 10)
    expect(camera.zoom).toBeLessThan(1)
  })
})
