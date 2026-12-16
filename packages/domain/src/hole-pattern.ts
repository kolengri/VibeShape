import { z } from "zod"
import { patternCountSchema } from "./part-design-pattern"
import { linearSketchPatternTransforms, MAX_SKETCH_PATTERN_INSTANCES } from "./sketch-pattern-edit"
import { angleQuantitySchema, lengthQuantitySchema } from "./units"
import {
  type EvaluatedVariable,
  type ExpressionValue,
  resolveQuantityExpression,
} from "./variables"

export const holePatternDirectionSchema = z
  .object({
    count: patternCountSchema.refine(
      ({ value }) => value <= MAX_SKETCH_PATTERN_INSTANCES,
      `Hole patterns support at most ${MAX_SKETCH_PATTERN_INSTANCES} holes.`,
    ),
    pitch: lengthQuantitySchema.refine(
      ({ value }) => value > 1e-9 && value <= 1_000_000,
      "Hole pattern pitch must exceed 1e-9 mm and stay within 1,000,000 mm.",
    ),
    angle: angleQuantitySchema,
  })
  .strict()

const holePatternShape = z
  .object({ first: holePatternDirectionSchema, second: holePatternDirectionSchema.optional() })
  .strict()
export type HolePattern = Readonly<z.infer<typeof holePatternShape>>

export function holePatternTranslations({ first, second }: HolePattern) {
  const direction = ({ count, angle, pitch }: HolePattern["first"]) => ({
    count: count.value,
    angleRadians: angle.value,
    spacing: pitch.value,
  })
  return [
    { x: 0, y: 0 },
    ...linearSketchPatternTransforms({
      first: direction(first),
      second: second ? direction(second) : null,
    }).map(({ translation }) => translation),
  ]
}

export const holePatternSchema = holePatternShape.superRefine((pattern, ctx) => {
  const { first, second } = pattern
  if (first.count.value * (second?.count.value ?? 1) > MAX_SKETCH_PATTERN_INSTANCES) {
    ctx.addIssue({
      code: "custom",
      path: [second ? "second" : "first", "count"],
      message: `Hole patterns support at most ${MAX_SKETCH_PATTERN_INSTANCES} holes.`,
    })
    return
  }
  if (second && Math.abs(Math.sin(first.angle.value - second.angle.value)) <= 1e-9) {
    ctx.addIssue({
      code: "custom",
      path: ["second", "angle"],
      message: "The two hole pattern directions must be nonparallel.",
    })
    return
  }
  try {
    holePatternTranslations(pattern)
  } catch {
    ctx.addIssue({
      code: "custom",
      path: ["first", "pitch"],
      message: "Hole pattern centers must be distinct.",
    })
  }
})

type VariableValues = ReadonlyMap<string, ExpressionValue | EvaluatedVariable>

export function resolveHolePattern(pattern: HolePattern, variables: VariableValues) {
  const resolved: { first: HolePattern["first"]; second?: HolePattern["first"] } = {
    first: pattern.first,
  }
  for (const axis of ["first", "second"] as const) {
    const direction = pattern[axis]
    if (!direction) continue
    const next = { ...direction }
    for (const key of ["count", "pitch", "angle"] as const) {
      const quantity = resolveQuantityExpression(direction[key], variables)
      const path = `pattern.${axis}.${key}`
      if (!quantity.ok) return { ok: false as const, path, diagnostic: quantity.diagnostic }
      Object.assign(next, { [key]: quantity.quantity })
    }
    resolved[axis] = next
  }
  const valid = holePatternSchema.safeParse(resolved)
  if (valid.success) return { ok: true as const, pattern: valid.data }
  const issue = valid.error.issues[0]
  return {
    ok: false as const,
    path: ["pattern", ...(issue?.path ?? [])].join("."),
    diagnostic: {
      code: "invalid-hole-pattern",
      message: issue?.message ?? "The resolved hole pattern is invalid.",
    },
  }
}
