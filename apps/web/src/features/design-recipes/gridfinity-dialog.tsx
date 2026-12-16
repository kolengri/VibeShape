import { useTranslations } from "@vibeshape/i18n"
import { SelectField, SelectOption } from "@vibeshape/ui/components/select-field"
import { TextField } from "@vibeshape/ui/components/text-field"
import { useState } from "react"
import { gridDimensions, gridfinityRecipe, gridfinitySchema } from "./gridfinity"
import { type NativeDialogProps, NativeRecipeDialog } from "./native-recipe-dialog"

export function GridfinityDialog(props: NativeDialogProps) {
  const t = useTranslations("app.nativeTemplates")
  const [kind, setKind] = useState("bin")
  const [values, setValues] = useState({ columns: "1", rows: "1", height: "4", wall: "1.6" })
  const { data } = gridfinitySchema.safeParse({
    kind,
    columns: Number(values.columns),
    rows: Number(values.rows),
    height: kind === "plate" ? 1 : Number(values.height),
    wall: kind === "plate" ? 1 : Number(values.wall),
  })
  return (
    <NativeRecipeDialog
      {...props}
      title={t("gridTitle")}
      description={t("gridDescription")}
      inputKey={JSON.stringify([kind, values])}
      create={data ? () => gridfinityRecipe(data) : null}
    >
      <SelectField label={t("kind")} value={kind} onValueChange={setKind}>
        {gridfinitySchema.shape.kind.options.map((item) => (
          <SelectOption key={item} value={item}>
            {t(item)}
          </SelectOption>
        ))}
      </SelectField>
      <div className="grid grid-cols-2 gap-3">
        {(["columns", "rows", "height", "wall"] as const).map((key) =>
          kind === "plate" && (key === "height" || key === "wall") ? null : (
            <TextField
              key={key}
              type="number"
              label={t(key)}
              value={values[key]}
              min={key === "wall" ? 0.8 : 1}
              max={key === "wall" ? 3 : key === "height" ? 16 : 4}
              step={key === "wall" ? 0.1 : 1}
              onChange={(event) => setValues({ ...values, [key]: event.target.value })}
            />
          ),
        )}
      </div>
      {data ? <p>{t("dimensions", gridDimensions(data))}</p> : <p role="alert">{t("invalid")}</p>}
    </NativeRecipeDialog>
  )
}
