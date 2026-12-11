import type { SurfaceTextureLayer } from "@vibeshape/domain/surface-textures"
import { useTranslations } from "@vibeshape/i18n"
import { ChoiceField } from "@vibeshape/ui/components/choice-field"
import { Field, FieldLabel } from "@vibeshape/ui/components/field"
import { Input } from "@vibeshape/ui/components/input"
import { useEffect, useId, useState } from "react"
import { BooleanParameterField } from "../part-design/boolean-parameter-field"

export function TextureNumberField({
  label,
  value,
  min,
  max,
  step = "any",
  onChange,
}: {
  label: string
  value: number
  min: number
  max: number
  step?: number | "any"
  onChange: (value: number) => void
}) {
  const id = useId()
  const [text, setText] = useState(String(value))
  useEffect(() => setText(String(value)), [value])
  const invalid =
    text === "" || !Number.isFinite(Number(text)) || Number(text) < min || Number(text) > max
  return (
    <Field>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <Input
        id={id}
        type="number"
        value={text}
        min={min}
        max={max}
        step={step}
        required
        aria-invalid={invalid}
        onChange={(event) => {
          const next = event.target.value
          setText(next)
          if (
            next !== "" &&
            Number.isFinite(Number(next)) &&
            Number(next) >= min &&
            Number(next) <= max
          )
            onChange(Number(next))
        }}
      />
    </Field>
  )
}

export function SurfaceTextureControls({
  layer,
  update,
}: {
  layer: SurfaceTextureLayer
  update: (patch: Partial<SurfaceTextureLayer>) => void
}) {
  const t = useTranslations("app.surfaceTexture")
  const [linked, setLinked] = useState(layer.sizeUMm === layer.sizeVMm)
  return (
    <div className="grid gap-2">
      <TextureNumberField
        label={t("height")}
        value={layer.heightMm}
        min={0.01}
        max={100}
        step={0.01}
        onChange={(heightMm) => update({ heightMm })}
      />
      <ChoiceField
        presentation="auto"
        label={t("direction")}
        value={layer.direction}
        onValueChange={(value) => update({ direction: value as SurfaceTextureLayer["direction"] })}
        options={(["outward", "inward", "centered"] as const).map((value) => ({
          value,
          label: t(value),
        }))}
      />
      <TextureNumberField
        label={t("width")}
        value={layer.sizeUMm}
        min={0.02}
        max={100_000}
        onChange={(sizeUMm) => update({ sizeUMm, ...(linked ? { sizeVMm: sizeUMm } : {}) })}
      />
      <TextureNumberField
        label={t("length")}
        value={layer.sizeVMm}
        min={0.02}
        max={100_000}
        onChange={(sizeVMm) => update({ sizeVMm, ...(linked ? { sizeUMm: sizeVMm } : {}) })}
      />
      <BooleanParameterField
        label={t("linkedSize")}
        checked={linked}
        onChange={(event) => {
          setLinked(event.target.checked)
          if (event.target.checked) update({ sizeVMm: layer.sizeUMm })
        }}
      />
      <TextureNumberField
        label={t("rotation")}
        value={layer.rotationDeg}
        min={-360}
        max={360}
        step={1}
        onChange={(rotationDeg) => update({ rotationDeg })}
      />
      <ChoiceField
        presentation="auto"
        label={t("mapping")}
        value={layer.mapping.kind}
        onValueChange={(value) =>
          update({
            mapping: {
              ...layer.mapping,
              kind: value as SurfaceTextureLayer["mapping"]["kind"],
            },
          })
        }
        options={(["triplanar", "planar", "cylindrical", "spherical"] as const).map((value) => ({
          value,
          label: t(`projections.${value}`),
        }))}
      />
      {layer.mapping.kind !== "triplanar" && (
        <ChoiceField
          presentation="auto"
          label={t("axis")}
          value={layer.mapping.axis}
          onValueChange={(value) =>
            update({ mapping: { ...layer.mapping, axis: value as "x" | "y" | "z" } })
          }
          options={["x", "y", "z"].map((value) => ({ value, label: value.toUpperCase() }))}
        />
      )}
      <details className="border-t pt-2">
        <summary className="cursor-pointer text-xs font-medium">{t("advanced")}</summary>
        <div className="mt-2 grid gap-2">
          <BooleanParameterField
            label={t("invert")}
            checked={layer.invert}
            onChange={(event) => update({ invert: event.target.checked })}
          />
          <TextureNumberField
            label={t("offsetU")}
            value={layer.offsetUMm}
            min={-100_000}
            max={100_000}
            onChange={(offsetUMm) => update({ offsetUMm })}
          />
          <TextureNumberField
            label={t("offsetV")}
            value={layer.offsetVMm}
            min={-100_000}
            max={100_000}
            onChange={(offsetVMm) => update({ offsetVMm })}
          />
          <TextureNumberField
            label={t("boundaryFade")}
            value={layer.boundaryFadeMm}
            min={0}
            max={100_000}
            onChange={(boundaryFadeMm) => update({ boundaryFadeMm })}
          />
          <ChoiceField
            presentation="auto"
            label={t("overlap")}
            value={layer.blend}
            onValueChange={(value) => update({ blend: value as SurfaceTextureLayer["blend"] })}
            options={(["replace", "add"] as const).map((value) => ({ value, label: t(value) }))}
          />
        </div>
      </details>
    </div>
  )
}
