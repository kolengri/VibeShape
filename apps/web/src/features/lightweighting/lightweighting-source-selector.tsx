import { useTranslations } from "@vibeshape/i18n"
import { Alert } from "@vibeshape/ui/components/alert"
import { Button } from "@vibeshape/ui/components/button"
import { MousePointer2 } from "@vibeshape/ui/components/icons"
import { SelectField, SelectOption } from "@vibeshape/ui/components/select-field"
import type { ViewerSelection } from "@vibeshape/viewer/three-viewport"
import { createContext, useContext, useLayoutEffect, useRef, useState } from "react"
import type { DocumentControllerState } from "../../document/document-controller"
import {
  availableLightweightingParts,
  type LightweightingSource,
  selectedLightweightingPart,
} from "./lightweighting-model"

export type SourcePick = {
  picking: true
  overlays: readonly []
  onFacePick: (selection: ViewerSelection | null) => boolean
}

export const SourcePickContext = createContext<
  ((pick: SourcePick | null) => void) | null | undefined
>(undefined)
export const SourcePickingActiveContext = createContext(false)

function useSourcePick(enabled: boolean, choose: (selection: ViewerSelection) => boolean) {
  const register = useContext(SourcePickContext)
  const [picking, setPicking] = useState(false)
  const [invalid, setInvalid] = useState(false)
  const latest = useRef(choose)
  useLayoutEffect(() => {
    latest.current = choose
  })
  useLayoutEffect(() => {
    if (!picking) return
    if (!register || !enabled) {
      setPicking(false)
      return
    }
    const cancel = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return
      event.preventDefault()
      event.stopPropagation()
      setPicking(false)
    }
    register({
      picking: true,
      overlays: [],
      onFacePick(selection) {
        if (selection && latest.current(selection)) setPicking(false)
        else setInvalid(true)
        return true
      },
    })
    document.addEventListener("keydown", cancel)
    return () => {
      register(null)
      document.removeEventListener("keydown", cancel)
    }
  }, [enabled, picking, register])
  return {
    available: register !== undefined,
    facePicking: register === null,
    picking,
    invalid,
    toggle: () => {
      setInvalid(false)
      setPicking(!picking)
    },
    stop: () => setPicking(false),
  }
}

export function LightweightingSourceSelector({
  controller,
  state,
  disabled,
  description,
}: {
  controller: DocumentControllerState
  state: { partId: string; source: LightweightingSource | null; choosePart: (id: string) => void }
  disabled: boolean
  description?: string
}) {
  const t = useTranslations("app.lightweighting")
  const parts = availableLightweightingParts(controller)
  const canPick = !disabled && parts.some(({ part }) => part.visible)
  const pick = useSourcePick(canPick, (selection) => {
    const target = selectedLightweightingPart(parts, null, selection)
    if (!target) return false
    if (target.part.id !== state.partId) state.choosePart(target.part.id)
    return true
  })
  return (
    <>
      <span className="sr-only" id="lightweighting-part-description">
        {description ?? t("partDescription")}
      </span>
      <SelectField
        id="lightweighting-part"
        aria-describedby="lightweighting-part-description"
        label={t("part")}
        required
        value={state.partId || "unselected"}
        disabled={disabled || parts.length === 0 || pick.facePicking}
        onOpenChange={(open) => {
          if (open) pick.stop()
        }}
        onValueChange={state.choosePart}
        action={
          pick.available && (
            <Button
              type="button"
              size="sm"
              variant={pick.picking ? "default" : "outline"}
              className="h-7 shrink-0 gap-1 px-2"
              aria-label={t("pickPart")}
              title={t("pickPart")}
              aria-pressed={pick.picking}
              disabled={!canPick || pick.facePicking}
              onClick={pick.toggle}
            >
              <MousePointer2 aria-hidden="true" className="size-3.5" />
              {t("pick")}
            </Button>
          )
        }
      >
        <SelectOption value="unselected" disabled>
          {t("choosePart")}
        </SelectOption>
        {parts.map(({ part }) => (
          <SelectOption key={part.id} value={part.id}>
            {part.name}
          </SelectOption>
        ))}
      </SelectField>
      {pick.picking && (
        <p role="status" className="text-xs leading-relaxed text-muted-foreground">
          {t(pick.invalid ? "invalidPick" : "pickHint")}
        </p>
      )}
      {parts.length === 0 && (
        <p role="status" className="text-xs leading-relaxed">
          {t("noParts")}
        </p>
      )}
      {state.partId && !state.source && <Alert>{t("partUnavailable")}</Alert>}
    </>
  )
}
