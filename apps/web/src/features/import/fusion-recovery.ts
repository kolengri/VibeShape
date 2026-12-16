import { resolveAuthoredParts } from "@vibeshape/application/authored-parts"
import {
  booleanFeatureType,
  boxFeatureType,
  chamferFeatureType,
  cylinderFeatureType,
  sphereFeatureType,
} from "@vibeshape/domain/part-design"
import {
  type ImportedSolidSignature,
  importedBodyOutputRole,
  readImportedFeatureParameters,
} from "@vibeshape/domain/part-design-import"
import { createLengthQuantity as mm } from "@vibeshape/domain/units"
import type { DocumentControllerState } from "../../document/document-controller"
import { nativeRecipe } from "../design-recipes/native-recipe"
import type { GeneratedShape } from "../design-recipes/native-recipe-dialog"

const close = (a: number, b: number) => Math.abs(a - b) <= Math.max(1e-5, Math.abs(b) * 1e-6)
export function matchesRecoveredBody(signature: ImportedSolidSignature, shape: GeneratedShape) {
  // The source explorer counts edge uses. The rebuild counts distinct edges.
  // A sphere has one doubled seam and two single-use degenerate poles.
  const uses = shape.edgeCount * 2 - (shape.faceCount === 1 ? 2 : 0)
  return (
    shape.valid &&
    shape.solidCount === 1 &&
    signature.faceCount === shape.faceCount &&
    signature.edgeCount === uses &&
    close(shape.volume, signature.volume) &&
    close(shape.surfaceArea, signature.area) &&
    shape.bounds.min.every((v, i) => close(v, signature.bounds.min[i] ?? 0)) &&
    shape.bounds.max.every((v, i) => close(v, signature.bounds.max[i] ?? 0))
  )
}

// A 45-degree chamfer removes one annular wedge at each end. The removed
// volume is monotone over the feasible interval, so bisection has one root.
function cylinderChamfer(r: number, h: number, volume: number) {
  const removed = Math.PI * r * r * h - volume
  let lo = 0,
    hi = Math.min(r, h / 2)
  for (let i = 0; i < 48; i++) {
    const d = (lo + hi) / 2
    if (2 * Math.PI * d * d * (r - d / 3) < removed) lo = d
    else hi = d
  }
  return (lo + hi) / 2
}

export function recognizeFusionBody(source: ImportedSolidSignature) {
  const {
    bounds: { min, max },
    centroid,
    volume,
    area,
    faceCount,
    edgeCount,
  } = source
  // Remove sub-micron bounding-box padding before authoring dimensions.
  const clean = (value: number) => Math.round(value * 1e6) / 1e6
  const w = clean(max[0] - min[0]),
    d = clean(max[1] - min[1]),
    h = clean(max[2] - min[2])
  if (Math.min(w, d, h) < 0.001) return null
  const x = clean((min[0] + max[0]) / 2),
    y = clean((min[1] + max[1]) / 2),
    z = clean((min[2] + max[2]) / 2)
  if (!close(x, centroid[0]) || !close(y, centroid[1]) || !close(z, centroid[2])) return null
  const r = w / 2
  const boxVolume = w * d * h,
    boxArea = 2 * (w * d + w * h + d * h)
  const cylinderVolume = Math.PI * r * r * h,
    cylinderArea = 2 * Math.PI * r * (h + r)
  const matches = (faces: number, edges: number, v: number, a: number) =>
    faceCount === faces && edgeCount === edges && close(volume, v) && close(area, a)
  const base = { w, d, h, x, y, z }
  if (matches(6, 24, boxVolume, boxArea)) return { ...base, kind: "box" as const }
  const round = close(w, d)
  if (round && matches(3, 6, cylinderVolume, cylinderArea))
    return { ...base, kind: "cylinder" as const }
  if (round && close(h, w) && matches(1, 4, (4 * Math.PI * r ** 3) / 3, 4 * Math.PI * r * r))
    return { ...base, kind: "sphere" as const }
  if (round && faceCount === 5) return recognizeChamfers(base, source)
  return recognizeBore(base, source, { boxVolume, boxArea, cylinderVolume, cylinderArea })
}

type Stock = { w: number; d: number; h: number; x: number; y: number; z: number }

function recognizeChamfers(base: Stock, { edgeCount, area, volume }: ImportedSolidSignature) {
  const { w, h } = base
  const r = w / 2
  const cylinderVolume = Math.PI * r * r * h
  if (edgeCount !== 14) return null
  const cut = cylinderChamfer(r, h, volume)
  const surface =
    2 * Math.PI * (r * (h - 2 * cut) + (r - cut) ** 2 + (2 * r - cut) * Math.SQRT2 * cut)
  if (
    cut > 0.001 &&
    cut < Math.min(h / 2, r) &&
    close(surface, area) &&
    close(cylinderVolume - 2 * Math.PI * cut * cut * (r - cut / 3), volume)
  )
    return { ...base, kind: "chamfer" as const, cut }

  return null
}

function recognizeBore(
  base: Stock,
  { faceCount, edgeCount, area, volume }: ImportedSolidSignature,
  stock: { boxVolume: number; boxArea: number; cylinderVolume: number; cylinderArea: number },
) {
  const { w, d, h } = base
  function drilled(kind: "drilledBox" | "tube", solidVolume: number, solidArea: number) {
    const bore = Math.sqrt((solidVolume - volume) / (Math.PI * h))
    if (
      bore > 0.001 &&
      bore < Math.min(w, d) / 2 &&
      close(solidArea + 2 * Math.PI * bore * (h - bore), area)
    )
      return { ...base, kind, bore }
    return null
  }
  if (faceCount === 7 && edgeCount === 30)
    return drilled("drilledBox", stock.boxVolume, stock.boxArea)
  if (faceCount === 4 && edgeCount === 12 && close(w, d))
    return drilled("tube", stock.cylinderVolume, stock.cylinderArea)
  return null
}

type Recovery = NonNullable<ReturnType<typeof recognizeFusionBody>>
export function fusionRecipe(model: Recovery) {
  const { w, d, h, x, y, z, kind } = model
  const { append, finish } = nativeRecipe("Fusion recovery")
  const origin = { x: mm(x), y: mm(y), z: mm(z) }
  if (kind === "sphere")
    append("Recovered sphere", sphereFeatureType.type, { origin, radius: mm(w / 2) })
  else {
    const body =
      kind === "box" || kind === "drilledBox"
        ? append("Recovered box", boxFeatureType.type, {
            width: mm(w),
            depth: mm(d),
            height: mm(h),
            centered: true,
            origin,
          })
        : append("Recovered cylinder", cylinderFeatureType.type, {
            radius: mm(w / 2),
            height: mm(h),
            centered: true,
            origin,
          })
    if (kind === "chamfer")
      append("Recovered chamfer", chamferFeatureType.type, { distance: mm(model.cut) }, [body])
    if (kind === "tube" || kind === "drilledBox") {
      const tool = append("Bore tool", cylinderFeatureType.type, {
        radius: mm(model.bore),
        height: mm(h + 2),
        centered: true,
        origin,
      })
      append("Recovered bore", booleanFeatureType.type, { operation: "subtract" }, [body, tool])
    }
  }
  return finish()
}

/** Resolve by captured output identity, never by position in a new rebuild. */
export function fusionBodies(controller: DocumentControllerState) {
  const doc = controller.authoredSnapshot
  if (!doc || !("assets" in doc) || !controller.report) return []
  const files = new Map(
    doc.assets
      .filter((asset) => asset.filename.toLowerCase().endsWith(".f3d"))
      .map((asset) => [asset.id, asset.filename]),
  )
  const sources = new Map(
    doc.features.map((feature) => [feature.id, readImportedFeatureParameters(feature)]),
  )
  return (resolveAuthoredParts(doc, controller.report) ?? []).flatMap(({ body, part, status }) => {
    if (status !== "available" || !body || !part.visible) return []
    const source = sources.get(body.featureId)
    if (!source) return []
    const filename = files.get(source.sourceAssetId)
    const output = source.outputs.find(
      (o) => importedBodyOutputRole(o.outputId) === body.outputRole,
    )
    if (!filename || !output) return []
    return [
      { filename, part, signature: output.signature, model: recognizeFusionBody(output.signature) },
    ]
  })
}
