import { describe, expect, it } from "bun:test"
import { createSpaceMouseMotion, decodeSpaceMouseReport } from "./space-mouse-reports"

function packet(...axes: number[]) {
  const view = new DataView(new ArrayBuffer(axes.length * 2 + 2), 2)
  axes.forEach((value, index) => {
    view.setInt16(index * 2, value, true)
  })
  return view
}

describe("SpaceMouse motion reports", () => {
  it("decodes signed little-endian data in separate reports or a single six-axis report", () => {
    expect(decodeSpaceMouseReport(1, packet(350, -350, 60))).toEqual({
      translation: [350, -350, 60],
    })
    expect(decodeSpaceMouseReport(2, packet(1, -2, 300))).toEqual({ rotation: [1, -2, 300] })
    expect(decodeSpaceMouseReport(1, packet(9, -5, 85, 67, -29, -7))).toEqual({
      translation: [9, -5, 85],
      rotation: [67, -29, -7],
    })
    expect(decodeSpaceMouseReport(1, packet(350, 0))).toBeNull()
    expect(decodeSpaceMouseReport(3, packet(350, 1, 0))).toBeNull()
  })

  it("combines, limits and individually expires split reports, including zero release", () => {
    const input = createSpaceMouseMotion()
    input.update({ translation: [999, -350, 350] }, 1)
    input.update({ rotation: [-350, 350, 350] }, 9)
    expect(input.read(10)).toEqual({
      horizontal: 1,
      vertical: -1,
      zoom: 1,
      pitch: -1,
      yaw: -1,
      roll: 1,
    })
    expect(input.read(105)).toMatchObject({ horizontal: 0, pitch: -1 })
    expect(input.read(111)).toBeNull()
    input.update({ translation: [200, 0, 0] }, 112)
    expect(input.read(113)?.horizontal).toBeGreaterThan(0)
    input.update({ translation: [0, 12, 0] }, 114)
    expect(input.read(115)).toBeNull()
    input.update({ rotation: [50, 0, 0] }, 116)
    input.reset()
    expect(input.read(117)).toBeNull()
  })
})
