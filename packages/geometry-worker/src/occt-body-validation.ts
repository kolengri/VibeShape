import type { Shape3D } from "replicad"
import type { OpenCascadeInstance, TopAbs_ShapeEnum } from "replicad-opencascadejs"

type Validation = Readonly<{ valid: boolean; volume: number }>

// Only reuse evidence while native consumers are known to operate on copies.
export type TransformValidations = WeakMap<Shape3D, Validation>

export function validateOcctShape(
  occt: OpenCascadeInstance,
  shape: Shape3D,
  validations?: TransformValidations,
): Validation {
  const native = shape.wrapped
  const cached = validations?.get(shape)
  if (cached) return cached
  const analyzer = new occt.BRepCheck_Analyzer(native, true, false)
  try {
    const properties = new occt.GProp_GProps_1()
    try {
      occt.BRepGProp.VolumeProperties_1(native, properties, false, false, false)
      const validation = { valid: analyzer.IsValid_2(), volume: properties.Mass() }
      if (validation.valid) validations?.set(shape, validation)
      return validation
    } finally {
      properties.delete()
    }
  } finally {
    analyzer.delete()
  }
}

export function inspectOcctBody(
  occt: OpenCascadeInstance,
  shape: Shape3D,
  validations?: TransformValidations,
): Readonly<{ valid: boolean; solidCount: number; volume: number }> {
  const validation = validateOcctShape(occt, shape, validations)
  // Body operations count occurrences, including repeated instances of the same solid.
  const explorer = new occt.TopExp_Explorer_2(
    shape.wrapped,
    occt.TopAbs_ShapeEnum.TopAbs_SOLID as TopAbs_ShapeEnum,
    occt.TopAbs_ShapeEnum.TopAbs_SHAPE as TopAbs_ShapeEnum,
  )
  try {
    let solidCount = 0
    while (explorer.More()) {
      solidCount += 1
      explorer.Next()
    }
    return { ...validation, solidCount }
  } finally {
    explorer.delete()
  }
}
