import { useTranslations } from "@vibeshape/i18n"
import { Alert } from "@vibeshape/ui/components/alert"
import { Button } from "@vibeshape/ui/components/button"
import { Input } from "@vibeshape/ui/components/input"
import { useId } from "react"
import type { useLoadStudy } from "./use-load-study"

export function LoadControls({
  study,
  selected,
  disabled,
}: {
  study: ReturnType<typeof useLoadStudy>
  selected: number | null
  disabled: boolean
}) {
  const id = useId()
  const t = useTranslations("app.printOrientation")
  const { body, values, change, pending, solve, cancel, failure, valid } = study
  if (!body) return <p className="text-xs text-muted-foreground">{t("single")}</p>
  return (
    <section
      className="grid gap-2 rounded-md border p-3"
      aria-label={t("load")}
      aria-busy={!!pending}
    >
      <h4 className="text-sm font-medium">{t("load")}</h4>
      <p className="text-xs text-muted-foreground">
        {t("choose", { count: body.triangles.length / 3 })}
      </p>
      <fieldset disabled={!!pending || disabled} className="grid min-w-0 gap-2">
        <div className="grid grid-cols-2 gap-2">
          {(["fixed", "loaded"] as const).map((key) => (
            <div className="grid gap-1" key={key}>
              <label htmlFor={id + key} className="grid gap-1 text-xs">
                {t(key)}
                <Input
                  id={id + key}
                  type="number"
                  min="1"
                  max={body.triangles.length / 3}
                  step="1"
                  value={values[key]}
                  onChange={(e) => change({ ...values, [key]: e.target.value })}
                />
              </label>
              <Button
                type="button"
                variant="outline"
                size="content"
                disabled={selected === null}
                onClick={() => {
                  if (selected !== null) change({ ...values, [key]: String(selected + 1) })
                }}
              >
                {t(key === "fixed" ? "fix" : "applyForce")}
              </Button>
            </div>
          ))}
        </div>
        <div className="grid grid-cols-3 gap-2">
          {(["x", "y", "z"] as const).map((axis) => (
            <label htmlFor={id + axis} key={axis} className="grid gap-1 text-xs">
              {t(axis)}
              <Input
                id={id + axis}
                type="number"
                step="any"
                value={values[axis]}
                onChange={(e) => change({ ...values, [axis]: e.target.value })}
              />
            </label>
          ))}
        </div>
      </fieldset>
      <p className="text-xs text-muted-foreground">{t("assumptions")}</p>
      <div className="flex flex-wrap items-center gap-2">
        <Button
          type="button"
          size="content"
          variant="secondary"
          disabled={!valid || disabled || !!pending || study.samples.length > 0}
          isLoading={!!pending}
          onClick={solve}
        >
          {t("solve")}
        </Button>
        {pending ? (
          <>
            <Button type="button" variant="outline" onClick={cancel}>
              {t("cancel")}
            </Button>
            <span role="status" className="text-xs">
              {t(pending)}
            </span>
          </>
        ) : null}
      </div>
      {failure !== null ? <Alert>{t("solveFailed", { details: failure })}</Alert> : null}
    </section>
  )
}
