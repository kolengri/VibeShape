import { describe, expect, it } from "bun:test"
import { gridDimensions, gridfinityRecipe } from "./gridfinity"

const bin = { kind: "bin" as const, columns: 2, rows: 3, height: 6, wall: 1.6 }
describe("Gridfinity templates", () => {
  it("preserves live height expressions and a standard foot per cell", () => {
    expect(gridDimensions(bin)).toEqual({ width: 83.5, depth: 125.5, height: 42 })
    const result = gridfinityRecipe(bin)
    expect(result.features).toHaveLength(20)
    expect(result.variables[0]?.customizer).toMatchObject({ step: 7 })
    expect(result.features[0]?.parameters.distance).toMatchObject({
      value: 37.25,
      source: { expression: "#gridHeight - 4.75 mm" },
    })
    expect(result.features.at(-1)?.parameters.distance).toMatchObject({
      value: 36.25,
      source: { expression: "#gridHeight - 5.75 mm" },
    })
    expect(result.features.filter((item) => item.parameters.operation === "add")).toHaveLength(18)
    expect(result.features.filter((item) => item.parameters.operation === "remove")).toHaveLength(1)
  })
  it("limits the recipe budget before generating geometry", () => {
    expect(() => gridfinityRecipe({ ...bin, columns: 5 })).toThrow()
    expect(() => gridfinityRecipe({ ...bin, rows: 1.5 })).toThrow()
    expect(() => gridfinityRecipe({ ...bin, wall: 4 })).toThrow()
    expect(gridfinityRecipe({ ...bin, columns: 4, rows: 4, kind: "tray" }).features).toHaveLength(
      65,
    )
  })
})
