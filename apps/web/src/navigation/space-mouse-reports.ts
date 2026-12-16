import type { SpatialNavigationMotion } from "@vibeshape/viewer/navigation-preferences"

type Axes = readonly [number, number, number]

export type SpaceMouseReport = Readonly<{
  translation?: Axes
  rotation?: Axes
}>

function axes(data: DataView, offset: number): Axes {
  return [
    data.getInt16(offset, true),
    data.getInt16(offset + 2, true),
    data.getInt16(offset + 4, true),
  ]
}

export function decodeSpaceMouseReport(reportId: number, data: DataView): SpaceMouseReport | null {
  if (reportId === 1 && data.byteLength === 12) {
    return { translation: axes(data, 0), rotation: axes(data, 6) }
  }
  if (data.byteLength !== 6) return null
  if (reportId === 1) return { translation: axes(data, 0) }
  if (reportId === 2) return { rotation: axes(data, 0) }
  return null
}

const zeroAxes: Axes = [0, 0, 0]
const deadZone = 12
const fullScale = 350
const staleAfterMs = 100

function normalized(value: number) {
  return (
    Math.sign(value) *
    Math.min(1, Math.max(0, (Math.abs(value) - deadZone) / (fullScale - deadZone)))
  )
}

/** Split report halves retain their own expiry so a dropped packet cannot leave an axis active. */
export function createSpaceMouseMotion() {
  let translation = zeroAxes
  let rotation = zeroAxes
  let translatedAt = -Infinity
  let rotatedAt = -Infinity
  return {
    reset() {
      translatedAt = -Infinity
      rotatedAt = -Infinity
    },
    update(report: SpaceMouseReport, now: number) {
      if (report.translation) {
        translation = report.translation
        translatedAt = now
      }
      if (report.rotation) {
        rotation = report.rotation
        rotatedAt = now
      }
    },
    read(now: number): SpatialNavigationMotion | null {
      const [x, y, z] = now - translatedAt <= staleAfterMs ? translation : zeroAxes
      const [rx, ry, rz] = now - rotatedAt <= staleAfterMs ? rotation : zeroAxes
      const motion = {
        horizontal: normalized(x),
        vertical: normalized(-z),
        zoom: normalized(-y),
        pitch: normalized(rx),
        yaw: normalized(-rz),
        roll: normalized(ry),
      }
      return Object.values(motion).some(Boolean) ? motion : null
    },
  }
}
