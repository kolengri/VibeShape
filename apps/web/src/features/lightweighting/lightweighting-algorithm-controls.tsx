import { useTranslations } from "@vibeshape/i18n"
import { ChoiceField } from "@vibeshape/ui/components/choice-field"
import type { LightweightingAlgorithmFields } from "./lightweighting-algorithm-model"
import {
  changeStudyResolution,
  type LightweightingFields,
  studyCellSize,
} from "./lightweighting-model"
import { LightweightingNumberField } from "./lightweighting-number-field"

function StudyResolutionControl({
  fields,
  onChange,
}: {
  fields: LightweightingFields
  onChange: (fields: LightweightingFields) => void
}) {
  const t = useTranslations("app.lightweighting.algorithm")
  const source = fields.surfaceSelection?.source ?? null
  const presets = ["draft", "standard", "fine"] as const
  const current = presets.find((key) => studyCellSize(source, key) === Number(fields.cellSizeMm))
  const options = presets.map((key) => ({
    value: key,
    label: t(key, { size: studyCellSize(source, key) }),
  }))
  return (
    <ChoiceField
      presentation="auto"
      id="generative-resolution"
      label={t("resolution")}
      description={t("gridHelp")}
      value={current ?? "custom"}
      options={current ? options : [...options, { value: "custom", label: t("customGrid") }]}
      onValueChange={(key) => {
        if (key === "draft" || key === "standard" || key === "fine")
          onChange(changeStudyResolution(fields, key))
      }}
    />
  )
}

const methodHelp = {
  greedy: "greedyHelp",
  simp: "simpHelp",
  beso: "besoHelp",
  "adaptive-lattice": "latticeHelp",
} as const

export function LightweightingAlgorithmControls({
  fields,
  onChange,
  study,
}: {
  fields: LightweightingFields
  onChange: (fields: LightweightingFields) => void
  study: boolean
}) {
  const t = useTranslations("app.lightweighting.algorithm")
  const settings = fields.optimization
  const update = (next: Partial<LightweightingAlgorithmFields>) =>
    onChange({ ...fields, optimization: { ...settings, ...next } })
  const numeric = (
    key:
      | "volumePercent"
      | "filterRadiusMm"
      | "penalty"
      | "evolutionRate"
      | "cellPeriodMm"
      | "minWallThicknessMm"
      | "maxWallThicknessMm"
      | "skinThicknessMm"
      | "gamma",
    min: number,
    max?: number,
  ) => (
    <LightweightingNumberField
      id={`lightweighting-algorithm-${key}`}
      label={t(key)}
      description={key === "cellPeriodMm" ? t("resolutionHelp") : undefined}
      value={settings[key]}
      onChange={(value) => update({ [key]: value })}
      min={min}
      {...(max === undefined ? {} : { max })}
    />
  )
  return (
    <fieldset className="grid min-w-0 grid-cols-1 gap-2" aria-label={t("method")}>
      <ChoiceField
        presentation="auto"
        id="lightweighting-method"
        label={t("method")}
        value={settings.kind}
        description={
          <>
            <span className="block">{t(methodHelp[settings.kind])}</span>
            {settings.kind !== "greedy" && <span className="block">{t("verificationHelp")}</span>}
          </>
        }
        onValueChange={(kind) => {
          if (
            kind === "greedy" ||
            kind === "beso" ||
            kind === "simp" ||
            kind === "adaptive-lattice"
          )
            update({ kind })
        }}
        options={[
          { value: "greedy", label: t("greedy") },
          { value: "simp", label: t("simp") },
          { value: "beso", label: t("beso") },
          { value: "adaptive-lattice", label: t("adaptiveLattice") },
        ]}
      />
      {study && <StudyResolutionControl fields={fields} onChange={onChange} />}
      {(settings.kind === "simp" || settings.kind === "beso") && (
        <>
          {study ? (
            <p className="text-xs text-muted-foreground">{t("studyVolume")}</p>
          ) : (
            numeric("volumePercent", 10, 100)
          )}
          <div className="grid grid-cols-1 gap-2">
            {numeric("filterRadiusMm", 0.01)}
            {settings.kind === "simp"
              ? numeric("penalty", 1, 5)
              : numeric("evolutionRate", 0.01, 0.5)}
          </div>
        </>
      )}
      {settings.kind === "adaptive-lattice" && (
        <>
          <ChoiceField
            presentation="auto"
            id="lightweighting-lattice"
            label={t("lattice")}
            value={settings.lattice}
            onValueChange={(lattice) => {
              if (lattice === "gyroid" || lattice === "schwarz-p" || lattice === "schwarz-d")
                update({ lattice })
            }}
            options={[
              { value: "gyroid", label: "Gyroid" },
              { value: "schwarz-p", label: "Schwarz P" },
              { value: "schwarz-d", label: "Schwarz D" },
            ]}
          />
          <ChoiceField
            presentation="auto"
            id="lightweighting-field"
            label={t("field")}
            value={settings.field}
            onValueChange={(field) => {
              if (field === "strain-energy" || field === "von-mises") update({ field })
            }}
            options={[
              { value: "strain-energy", label: t("strainEnergy") },
              { value: "von-mises", label: t("vonMises") },
            ]}
          />
          <div className="grid grid-cols-1 gap-2">
            {numeric("cellPeriodMm", 0.01)}
            {numeric("gamma", 0.1, 8)}
            {numeric("minWallThicknessMm", 0.01)}
            {numeric("maxWallThicknessMm", 0.01)}
            {numeric("skinThicknessMm", 0)}
          </div>
          {Number.isFinite(Number(fields.cellSizeMm)) && Number(fields.cellSizeMm) > 0 && (
            <p className="text-xs text-muted-foreground">
              {t("resolutionValues", {
                cell: Number(fields.cellSizeMm),
                period: 8 * Number(fields.cellSizeMm),
                wall: 2 * Number(fields.cellSizeMm),
              })}
            </p>
          )}
        </>
      )}
    </fieldset>
  )
}
