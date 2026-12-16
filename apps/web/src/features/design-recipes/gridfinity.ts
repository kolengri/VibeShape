import {
  createSketchProfileSet,
  type SketchProfileSelector,
  sketchRecordSchema,
} from "@vibeshape/domain"
import {
  type FeatureId,
  sketchEntityIdSchema,
  sketchIdSchema,
  variableIdSchema,
} from "@vibeshape/domain/identifiers"
import { extrusionFeatureTypeV6 } from "@vibeshape/domain/part-design"
import { createAngleQuantity, createLengthQuantity as mm } from "@vibeshape/domain/units"
import { z } from "zod"
import { browserAuthoredUuid } from "../../document/authored-document-session"
import { nativeRecipe } from "./native-recipe"

export const gridfinitySchema = z.strictObject({
  kind: z.enum(["bin", "tray", "plate"]),
  columns: z.number().int().min(1).max(4),
  rows: z.number().int().min(1).max(4),
  height: z.number().int().min(1).max(16),
  wall: z.number().min(0.8).max(3),
})

type Grid = z.infer<typeof gridfinitySchema>
const pitch = 42
export function gridDimensions({ kind, columns, rows, height }: Grid) {
  const gap = kind === "plate" ? 0 : 0.5
  return {
    width: columns * pitch - gap,
    depth: rows * pitch - gap,
    height: kind === "plate" ? 5 : height * 7,
  }
}

function roundedSketch(
  label: string,
  x: number,
  y: number,
  width: number,
  depth: number,
  r: number,
) {
  const entities: unknown[] = []
  const boundary: SketchProfileSelector["outerBoundaryEntityIds"] = []
  function entity(values: Record<string, unknown>) {
    const id = sketchEntityIdSchema.parse(browserAuthoredUuid())
    entities.push({ schemaVersion: 0, id, construction: false, ...values })
    return id
  }
  const point = (u: number, v: number) => entity({ type: "point", x: x + u, y: y + v })
  const a = width / 2 - r,
    b = depth / 2 - r
  const corners = [
    [a, b],
    [-a, b],
    [-a, -b],
    [a, -b],
  ] as const
  const starts = [point(a + r, b), point(-a, b + r), point(-a - r, -b), point(a, -b - r)]
  const ends = [point(a, b + r), point(-a - r, b), point(-a, -b - r), point(a + r, -b)]
  corners.forEach(([u, v], i) => {
    boundary.push(
      entity({
        type: "arc",
        centerPointId: point(u, v),
        startPointId: starts[i],
        endPointId: ends[i],
      }),
    )
    boundary.push(entity({ type: "line", startPointId: ends[i], endPointId: starts[(i + 1) % 4] }))
  })
  const sketch = sketchRecordSchema.parse({
    schemaVersion: 0,
    id: sketchIdSchema.parse(browserAuthoredUuid()),
    label,
    plane: "xy",
    entities,
    constraints: [],
  })
  return {
    sketch,
    profile: {
      schemaVersion: 0 as const,
      sketchId: sketch.id,
      outerBoundaryEntityIds: boundary.sort(),
      holeBoundaryEntityIds: [],
    },
  }
}

export function gridfinityRecipe(input: Grid) {
  const grid = gridfinitySchema.parse(input)
  const { width, depth, height } = gridDimensions(grid)
  const plate = grid.kind === "plate"
  const { recipe, append, finish } = nativeRecipe(`Gridfinity ${grid.columns} × ${grid.rows}`)
  if (!plate)
    recipe.variables.push({
      schemaVersion: 0,
      id: variableIdSchema.parse(browserAuthoredUuid()),
      name: "gridHeight",
      expression: `${height} mm`,
      customizer: {
        dimension: "length",
        group: "Gridfinity",
        min: 7,
        max: 112,
        step: 7,
        configurations: {},
      },
    })
  let last: FeatureId | undefined
  function extrude(
    label: string,
    section: ReturnType<typeof roundedSketch>,
    start: number,
    length: number,
    operation: "new" | "add" | "remove",
    draft = 0,
    expression: string | null = null,
  ) {
    const { sketch, profile } = section
    recipe.sketches.push(sketch)
    recipe.history.push({ kind: "sketch", id: sketch.id })
    last = append(
      label,
      extrusionFeatureTypeV6.type,
      {
        profiles: createSketchProfileSet([profile]),
        distance: mm(Math.abs(length), "mm", expression),
        symmetric: false,
        reversed: length < 0,
        secondDistance: null,
        operation,
        targetBody: last ? { schemaVersion: 0, featureId: last, outputRole: "result" } : null,
        startOffset: mm(start),
        draftAngle: createAngleQuantity(draft, "deg"),
        endCondition: { kind: "distance" },
      },
      last ? [last] : [],
      [{ kind: "sketch", id: sketch.id }],
    )
  }
  const base = plate ? 0 : 4.75
  extrude(
    plate ? "Gridfinity baseplate" : "Gridfinity bin",
    roundedSketch("Outer profile", 0, 0, width, depth, plate ? 4 : 3.75),
    base,
    height - base,
    "new",
    0,
    plate ? null : "#gridHeight - 4.75 mm",
  )
  function pocket(x: number, y: number, w: number, d: number) {
    const inset = 2 * grid.wall
    extrude(
      "Storage pocket",
      roundedSketch("Pocket", x, y, w - inset, d - inset, 3.75 - grid.wall),
      5.75,
      height - 5.75,
      "remove",
      0,
      "#gridHeight - 5.75 mm",
    )
  }
  for (let i = 0; i < grid.columns; i++)
    for (let j = 0; j < grid.rows; j++) {
      const x = (i - (grid.columns - 1) / 2) * pitch,
        y = (j - (grid.rows - 1) / 2) * pitch
      cell(x, y)
    }
  function cell(x: number, y: number) {
    const side = plate ? pitch : pitch - 0.5
    const radius = 4 - (pitch - side) / 2
    const operation = plate ? "remove" : "add"
    const top = plate ? 5 : 4.75
    function section(inset: number) {
      return roundedSketch(
        plate ? "Socket" : "Foot",
        x,
        y,
        side - 2 * inset,
        side - 2 * inset,
        radius - inset,
      )
    }
    extrude(plate ? "Socket entry" : "Upper foot", section(0), top, -2.15, operation, 45)
    extrude(plate ? "Socket wall" : "Foot land", section(2.15), top - 2.15, -1.8, operation)
    extrude(
      plate ? "Socket relief" : "Foot lead-in",
      section(2.15),
      top - 3.95,
      plate ? -1.05 : -0.8,
      operation,
      45,
    )
    if (grid.kind === "tray") pocket(x, y, 41.5, 41.5)
  }
  if (grid.kind === "bin") pocket(0, 0, width, depth)
  return finish()
}
