import type { FeatureRecord } from "@vibeshape/domain"

export function inspectedFeature(type: FeatureRecord["type"]) {
  return {
    ok: true,
    value: {
      view: {
        kind: "org.vibeshape.cad.inspection.detail",
        data: { entityKind: "feature", record: { type } },
      },
    },
  }
}
