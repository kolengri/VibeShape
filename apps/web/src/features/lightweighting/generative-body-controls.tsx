import { useTranslations } from "@vibeshape/i18n"
import { Button } from "@vibeshape/ui/components/button"
import { FieldHelp } from "@vibeshape/ui/components/field-help"
import { SelectField, SelectOption } from "@vibeshape/ui/components/select-field"
import type { GenerativeBodyRole } from "./generative-design-model"
import type { useGenerativeDesignBodies } from "./use-generative-design-bodies"

const BODY_ROLES = ["preserve", "keep-out"] as const

export function GenerativeBodyControls({
  bodies,
  picking,
  disabled,
  onPick,
  onChoose,
  onStopPicking,
}: {
  bodies: ReturnType<typeof useGenerativeDesignBodies>
  picking: GenerativeBodyRole | null
  disabled: boolean
  onPick: (role: GenerativeBodyRole) => void
  onChoose: (role: GenerativeBodyRole, id: string) => void
  onStopPicking: () => void
}) {
  const t = useTranslations("app.generativeDesign")
  const common = useTranslations("app.lightweighting")
  const canPick = bodies.available.some(({ part }) => part.visible)
  return (
    <fieldset className="grid min-w-0 gap-2">
      <legend className="mb-1 inline-flex items-center gap-1 font-medium text-xs">
        {t("constraintBodies")}
        <FieldHelp label={t("constraintBodies")}>{t("constraintBodiesHelp")}</FieldHelp>
      </legend>
      {BODY_ROLES.map((role) => {
        const label = t(role === "preserve" ? "preserveBodies" : "keepOutBodies")
        const pickLabel = t(role === "preserve" ? "pickPreserveBody" : "pickKeepOutBody")
        const active = picking === role
        const selected = bodies.selected.filter((body) => body.role === role)
        return (
          <div key={role} className="grid min-w-0 gap-1">
            <SelectField
              label={label}
              value="unselected"
              disabled={disabled || bodies.available.length === 0}
              onOpenChange={(open) => {
                if (open) onStopPicking()
              }}
              onValueChange={(id) => onChoose(role, id)}
              action={
                <Button
                  type="button"
                  size="sm"
                  variant={active ? "secondary" : "outline"}
                  aria-label={pickLabel}
                  aria-pressed={active}
                  disabled={disabled || (!active && !canPick)}
                  className="h-auto shrink-0 whitespace-normal"
                  onClick={() => onPick(role)}
                >
                  {active ? common("finishPicking") : common("pick")}
                </Button>
              }
            >
              <SelectOption value="unselected" disabled>
                {common("choosePart")}
              </SelectOption>
              {bodies.available.map(({ part }) => (
                <SelectOption key={part.id} value={part.id}>
                  {part.name}
                </SelectOption>
              ))}
            </SelectField>
            {selected.length > 0 && (
              <ul aria-label={label} className="grid min-w-0 gap-1">
                {selected.map(({ partId, name }) => (
                  <li key={partId} className="flex min-w-0 items-center justify-between gap-2">
                    <span className="min-w-0 wrap-anywhere text-xs">{name}</span>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      aria-label={t("removeConstraintBody", { part: name })}
                      disabled={disabled}
                      onClick={() => bodies.removePart(partId)}
                    >
                      {t("removeBody")}
                    </Button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        )
      })}
      {picking && (
        <p role="status" className="text-xs">
          {t("constraintBodyPickHelp")}
        </p>
      )}
      {bodies.reset && (
        <p role="status" className="text-xs">
          {t("constraintBodiesReset")}
        </p>
      )}
    </fieldset>
  )
}
