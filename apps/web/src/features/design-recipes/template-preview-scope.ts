import type { DesignRecipe } from "@vibeshape/application/design-recipes"
import type { DocumentSnapshot, FeatureRecord } from "@vibeshape/domain"
import type { ModelMeasurementEvidence } from "@vibeshape/domain/model-measurements"

type Added = readonly Pick<FeatureRecord, "id">[]

// Recipe validation requires a self-contained model. Keep the project's variable table
// and projected V0 records, without rebuilding unrelated broken or opaque operations.
export function templatePreviewDocument(
  snapshot: DocumentSnapshot,
  recipe: Pick<DesignRecipe, "sketches"> & { features: Added },
) {
  const features = new Set(recipe.features.map(({ id }) => id))
  const sketches = new Set(recipe.sketches.map(({ id }) => id))
  return {
    ...snapshot,
    features: snapshot.features.filter(({ id }) => features.has(id)),
    sketches: snapshot.sketches.filter(({ id }) => sketches.has(id)),
  }
}

export function templateFeaturesBuilt(added: Added, records: ModelMeasurementEvidence["features"]) {
  const succeeded = new Set(
    records.filter((record) => record.status === "succeeded").map((record) => record.featureId),
  )
  return added.every((feature) => succeeded.has(feature.id))
}
