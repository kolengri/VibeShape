import { type DesignRecipe, designRecipeSchema } from "@vibeshape/application/design-recipes"
import { featureIdSchema } from "@vibeshape/domain/identifiers"
import { browserAuthoredUuid } from "../../document/authored-document-session"

type Feature = DesignRecipe["features"][number]

/** Only built-in features enter a generated history. The replay owner remaps all local IDs. */
export function nativeRecipe(name: string) {
  const recipe: DesignRecipe = {
    format: "vibeshape.recipe",
    version: 1,
    name,
    displayUnits: { length: "mm", angle: "deg" },
    variables: [],
    sketches: [],
    features: [],
    history: [],
  }
  function append(
    label: string,
    type: Feature["type"],
    parameters: Feature["parameters"],
    dependencies: Feature["dependencies"] = [],
    semanticInputs: Feature["semanticInputs"] = [],
  ) {
    const id = featureIdSchema.parse(browserAuthoredUuid())
    recipe.features.push({
      schemaVersion: 1,
      id,
      type,
      label,
      parameters,
      dependencies,
      semanticInputs,
      references: [],
      suppressed: false,
    })
    recipe.history.push({ kind: "feature", id })
    return id
  }
  return { recipe, append, finish: () => designRecipeSchema.parse(recipe) }
}
