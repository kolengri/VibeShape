import type { Shape3D } from "replicad"
import type { BRepOffset_Mode, GeomAbs_JoinType, OpenCascadeInstance } from "replicad-opencascadejs"
import { featureResultMetricsAreValid } from "./feature-result-validation"
import { inspectOcctBody } from "./occt-body-validation"
import { adoptOcctShape, castOcctShape } from "./occt-cast"
import { copySourceWithFaces, ownership } from "./occt-offset-slab"
import { cutOcctShapes } from "./occt-shapes"

export class SubtractClearanceError extends Error {}

function exactSolidVolume(occt: OpenCascadeInstance, shape: Shape3D, message: string) {
  const metrics = inspectOcctBody(occt, shape)
  if (!featureResultMetricsAreValid(metrics, 1) || !Number.isFinite(metrics.volume))
    throw new SubtractClearanceError(message)
  return metrics.volume
}

export function cutOcctShapeWithClearance(
  occt: OpenCascadeInstance,
  target: Shape3D,
  tool: Shape3D,
  clearanceMm: number,
) {
  const { own, release } = ownership()
  try {
    const targetVolume = exactSolidVolume(
      occt,
      target,
      "Cut clearance requires one valid target solid.",
    )
    const toolVolume = exactSolidVolume(occt, tool, "Cut clearance requires one valid tool solid.")
    // OCCT offsets must not change the retained source or its cached topology.
    const { copied } = copySourceWithFaces(occt, tool, [], own)
    const progress = own(new occt.Message_ProgressRange_1())
    const builder = own(new occt.BRepOffsetAPI_MakeOffsetShape())
    builder.PerformByJoin(
      copied,
      clearanceMm,
      1e-7,
      occt.BRepOffset_Mode.BRepOffset_Skin as BRepOffset_Mode,
      false,
      false,
      occt.GeomAbs_JoinType.GeomAbs_Arc as GeomAbs_JoinType,
      false,
      progress,
    )
    if (!builder.IsDone())
      throw new SubtractClearanceError(
        "The tool cannot be offset by this gap. Try a smaller gap or choose another tool.",
      )
    const enlarged = own(adoptOcctShape(builder.Shape(), castOcctShape))
    const offsetVolume = exactSolidVolume(
      occt,
      enlarged,
      "The gap does not produce a valid offset solid. Try a smaller gap or choose another tool.",
    )
    if (offsetVolume <= toolVolume)
      throw new SubtractClearanceError(
        "The gap did not enlarge the tool. Choose a different gap or tool.",
      )
    const result = cutOcctShapes(occt, target, enlarged)
    try {
      const resultVolume = exactSolidVolume(
        occt,
        result,
        "The gap must leave one valid target solid. Try a smaller gap or change the tool placement.",
      )
      if (resultVolume >= targetVolume)
        throw new SubtractClearanceError(
          "The offset tool removes no material. Change the tool placement or gap.",
        )
      return result
    } catch (error) {
      result.delete()
      throw error
    }
  } catch (error) {
    if (error instanceof SubtractClearanceError) throw error
    throw new SubtractClearanceError(
      "The tool cannot be offset and subtracted at this gap. Try a smaller gap or choose another tool.",
      { cause: error },
    )
  } finally {
    release()
  }
}
