import { afterEach, expect, it } from "bun:test"
import { preparePrintMeshes } from "@vibeshape/print-analysis"
import { vi } from "../../../../../tests/unit/support/bun-test"
import { runOrientationStudy } from "./client"
import type { OrientationMessage } from "./contract"
import { orientationSource } from "./model"

const meshes = [
  {
    name: "Tetrahedron",
    vertices: [-2, 3, 1, 10, 3, 1, -2, 12, 1, -2, 3, 5],
    triangles: [0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3],
  },
]
const rotation = { rotationX: 21, rotationY: -42, rotationZ: 70 }
const start = { version: 2, type: "start", meshes, rotation, samples: [] } as const
const estimate = {
  rotation,
  dimensionsMm: [12, 9, 4],
  risk: null,
  peakTensionMPa: null,
  supportVolumeCm3: 0,
  columnWidthMm: 0,
  columns: [],
  heat: null,
}
function open() {
  const receive = vi.fn()
  const messages: OrientationMessage[] = []
  const terminate = vi.fn()
  let respond: (message: unknown) => void = () => {
    throw new Error("Worker has not started.")
  }
  vi.stubGlobal(
    "Worker",
    class {
      onmessage?: (event: { data: unknown }) => void
      constructor() {
        respond = (data) => this.onmessage?.({ data })
      }
      postMessage(input: OrientationMessage) {
        messages.push(input)
      }
      terminate = terminate
    },
  )
  const client = runOrientationStudy({ ...start, samples: [] }, receive)
  return { client, respond, messages, receive, terminate }
}
afterEach(() => vi.unstubAllGlobals())

it("undoes all three rotations before re-seating a copy and strips generated fins", () => {
  const prepared = preparePrintMeshes({ meshes, settings: { ...rotation, supports: false } })
  const body = prepared.meshes[0]
  if (!body) throw new Error("Missing print body")
  const source = orientationSource({ ...prepared, meshes: [body, body] }, rotation)
  expect(source).toHaveLength(1)
  const settings = { rotationX: -31, rotationY: 13, rotationZ: 92, supports: false }
  const copy = preparePrintMeshes({ meshes: source, settings })
  const direct = preparePrintMeshes({ meshes, settings })
  expect(copy.meshes[0]?.triangles).toEqual(meshes[0]?.triangles)
  for (const [i, value] of direct.meshes[0]?.vertices.entries() ?? [])
    expect(copy.meshes[0]?.vertices[i]).toBeCloseTo(value, 9)
})

it("coalesces drag changes, drops superseded angles and ignores late replies after close", () => {
  const { client, respond, messages, receive, terminate } = open()
  respond({ version: 2, type: "ready", search: null, estimate })
  const last = { ...rotation, rotationX: 40 }
  client.evaluate({ ...rotation, rotationX: 22 })
  client.evaluate({ ...rotation, rotationX: 30 })
  client.evaluate(last)
  expect(messages).toHaveLength(2)
  respond({
    version: 2,
    type: "manual",
    estimate: { ...estimate, rotation: { ...rotation, rotationX: 22 } },
  })
  expect(receive).toHaveBeenCalledTimes(1)
  expect(messages.at(-1)).toEqual({ version: 2, type: "manual", rotation: last })
  respond({ version: 2, type: "manual", estimate: { ...estimate, rotation: last } })
  expect(receive).toHaveBeenCalledTimes(2)
  client.stop()
  respond({ version: 2, type: "failure", limit: true })
  expect(terminate).toHaveBeenCalledTimes(1)
  expect(receive).toHaveBeenCalledTimes(2)
})
it.each([
  { columns: [{ x: 0, y: 0, bottom: 0, top: Infinity }] },
  { dimensionsMm: [12, -9, 4] },
  { dimensionsMm: [12, 9, NaN] },
  { dimensionsMm: [12, 9] },
])("ends the analysis on malformed worker output %j", (invalid) => {
  const { client, respond, receive, terminate, messages } = open()
  respond({
    version: 2,
    type: "ready",
    search: null,
    estimate: { ...estimate, ...invalid },
  })
  expect(receive).toHaveBeenCalledWith({ version: 2, type: "failure", limit: false })
  client.evaluate(rotation)
  expect(terminate).toHaveBeenCalledTimes(1)
  expect(messages).toHaveLength(1)
})

it("rejects a reply for an angle the worker was never asked to evaluate", () => {
  const { respond, receive, terminate } = open()
  respond({
    version: 2,
    type: "ready",
    search: null,
    estimate: { ...estimate, rotation: { ...rotation, rotationX: 7 } },
  })
  expect(receive).toHaveBeenCalledWith({ version: 2, type: "failure", limit: false })
  expect(terminate).toHaveBeenCalledTimes(1)
})
