import { useTranslations } from "@vibeshape/i18n"
import { SelectField, SelectOption } from "@vibeshape/ui/components/select-field"
import { useState } from "react"
import { type NativeDialogProps, NativeRecipeDialog } from "../design-recipes/native-recipe-dialog"
import { fusionBodies, fusionRecipe, matchesRecoveredBody } from "./fusion-recovery"

export function FusionRecoveryDialog(props: NativeDialogProps) {
  const t = useTranslations("app.fusionRecovery")
  const bodies = fusionBodies(props.controller)
  const [selected, setSelected] = useState<string | undefined>(bodies[0]?.part.id)
  const current = bodies.find(({ part }) => part.id === selected)
  const model = current?.model
  return (
    <NativeRecipeDialog
      {...props}
      title={t("title")}
      description={t("description")}
      inputKey={selected ?? ""}
      create={model ? () => fusionRecipe(model) : null}
      hideSourcePartId={current?.part.id}
      verify={(shape) => !!current && matchesRecoveredBody(current.signature, shape)}
      mismatch={t("mismatch")}
    >
      {bodies.length > 0 ? (
        <SelectField label={t("body")} value={selected ?? ""} onValueChange={setSelected}>
          {bodies.map(({ part, filename }, index) => (
            <SelectOption key={part.id} value={part.id}>
              {t("option", { filename, index: index + 1, name: part.name })}
            </SelectOption>
          ))}
        </SelectField>
      ) : (
        <p>{t("empty")}</p>
      )}
      {current &&
        (model ? (
          <p>
            {t("proposal", {
              operation: t(model.kind),
              width: model.w,
              depth: model.d,
              height: model.h,
            })}
          </p>
        ) : (
          <p role="status">{t("unsupported")}</p>
        ))}
    </NativeRecipeDialog>
  )
}
