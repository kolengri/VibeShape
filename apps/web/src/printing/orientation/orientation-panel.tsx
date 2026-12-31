import { useFormatter, useTranslations } from "@vibeshape/i18n"
import { checkSeatedPrintVolume } from "@vibeshape/print-analysis"
import type { OrientationRotation } from "@vibeshape/print-analysis/orientation"
import type { PrintPreparationResult } from "@vibeshape/protocol"
import { Alert } from "@vibeshape/ui/components/alert"
import { Button } from "@vibeshape/ui/components/button"
import type { OrientationFrame } from "@vibeshape/viewer/print-orientation"
import { useMemo, useState } from "react"
import { useViewerPreferences } from "../../shell/viewer-preferences"
import { type ActionContainer, OptionalActionPortal } from "../optional-action-portal"
import { PrintVolumeStatus } from "../print-volume-status"
import { LoadControls } from "./load-controls"
import { orientationSource } from "./model"
import { OrientationView } from "./orientation-view"
import { useLoadStudy } from "./use-load-study"
import { useOrientations } from "./use-orientations"

type Study = ReturnType<typeof useOrientations>
const modes = ["strongest", "balanced", "fewestSupports", "manual"] as const
function Comparison({ study }: { study: Study }) {
  const t = useTranslations("app.printOrientation")
  const formatter = useFormatter()
  const { mode, choose, estimate, search } = study
  const profile = useViewerPreferences((state) => state.printerProfile)
  const rows = modes.map((key) => {
    const item = key === "manual" ? estimate : search?.[key]
    const fit = profile && item ? checkSeatedPrintVolume(item.dimensionsMm, profile) : null
    return { key, item, fit }
  })
  const selected = rows.find((row) => row.key === mode)
  const dimensions = selected?.item?.dimensionsMm
  function score(risk: number | null) {
    const worst = search?.worstRisk
    const best = search?.strongest?.risk
    if (risk == null || worst == null || best == null) return t("unknown")
    const tolerance = 1e-9 * Math.max(1, worst)
    const fraction =
      worst - best > tolerance ? (worst - risk) / (worst - best) : risk <= best + tolerance ? 1 : 0
    return formatter.number(Math.max(0, Math.min(1, fraction)), {
      style: "percent",
      maximumFractionDigits: 0,
    })
  }
  return (
    <div className="grid min-w-0 gap-1 text-xs tabular-nums">
      <div className="grid grid-cols-4 gap-1 px-2 text-right text-muted-foreground">
        <span className="col-span-2 text-left">{t("position")}</span>
        <span>{t("layers")}</span>
        <span>{t("supports")}</span>
      </div>
      {rows.map(({ key, item, fit }) => (
        <Button
          key={key}
          type="button"
          className="grid h-auto min-h-9 w-full grid-cols-4 gap-1 whitespace-normal px-2 py-1 text-right text-xs"
          variant={mode === key ? "secondary" : "outline"}
          aria-pressed={mode === key}
          disabled={!item}
          onClick={() => choose(key)}
        >
          <span className="col-span-2 text-left">
            {t(key)}
            {fit?.fits === false ? (
              <span className="block w-fit rounded-sm bg-diagnostic-warning/15 px-1 text-foreground">
                {t("outside")}
              </span>
            ) : null}
          </span>
          <span>{score(item?.risk ?? null)}</span>
          <span>
            {item
              ? t("volume", {
                  value: formatter.number(item.supportVolumeCm3, { maximumSignificantDigits: 3 }),
                })
              : t("unknown")}
          </span>
        </Button>
      ))}
      {search ? (
        <p className="text-muted-foreground">{t("tested", { count: search.candidateCount })}</p>
      ) : null}
      {dimensions ? (
        <div className="mt-2 grid gap-1 border-t pt-2">
          <p role="status" className="font-medium">
            {t("dimensions", {
              x: formatter.number(dimensions[0], { maximumFractionDigits: 2 }),
              y: formatter.number(dimensions[1], { maximumFractionDigits: 2 }),
              z: formatter.number(dimensions[2], { maximumFractionDigits: 2 }),
            })}
          </p>
          {profile && selected.fit ? (
            <PrintVolumeStatus compact profile={profile} report={selected.fit} />
          ) : null}
        </div>
      ) : null}
    </div>
  )
}

function Angles({ study }: { study: Study }) {
  const t = useTranslations("app.printOrientation")
  const formatter = useFormatter()
  const rotation = study.active?.rotation ?? study.manual
  return (
    <div className="grid gap-1">
      {(["rotationX", "rotationY", "rotationZ"] as const).map((key) => (
        <label key={key} className="flex items-center gap-2 text-xs">
          <span className="w-12">{t(key)}</span>
          <input
            className="min-w-0 flex-1 accent-primary"
            type="range"
            min="-180"
            max="180"
            step="0.1"
            aria-label={t(key)}
            value={rotation[key]}
            onChange={(event) => study.rotate({ ...rotation, [key]: event.target.valueAsNumber })}
          />
          <span className="w-14 text-right tabular-nums">
            {t("degrees", { value: formatter.number(rotation[key], { maximumFractionDigits: 1 }) })}
          </span>
        </label>
      ))}
    </div>
  )
}

function facetMarkers(fixed: number | null, loaded: number | null, selected: number | null) {
  const markers: OrientationFrame["markers"] = []
  if (fixed !== null) markers.push({ kind: "fixed", facet: fixed })
  if (loaded !== null) markers.push({ kind: "loaded", facet: loaded })
  if (selected !== null && selected !== fixed && selected !== loaded)
    markers.push({ kind: "selected", facet: selected })
  return markers
}

function useFrame(study: Study, load: ReturnType<typeof useLoadStudy>, selected: number | null) {
  const { fixed, loaded, samples } = load
  const { active, manual } = study
  // The Frobenius norm bounds the normal traction in every orientation. Keep the same legend on drag.
  const scale = useMemo(
    () =>
      samples.reduce(
        (max, { stress: [a, b, c, d, e, f] }) =>
          Math.max(max, Math.hypot(a, b, c, d, e, f, d, e, f)),
        0,
      ),
    [samples],
  )
  return useMemo(() => {
    const { rotation, heat, columns, columnWidthMm } = active ?? {
      rotation: manual,
      heat: null,
      columns: [],
      columnWidthMm: 0,
    }
    return {
      rotation,
      heat,
      columns,
      columnWidthMm,
      scale,
      markers: samples.length ? [] : facetMarkers(fixed, loaded, selected),
    }
  }, [active, manual, scale, fixed, loaded, selected, samples])
}

function StudyResults({
  study,
  load,
  scale,
}: {
  study: Study
  load: ReturnType<typeof useLoadStudy>
  scale: number
}) {
  const { active, failure, search, ready } = study
  const peak = active?.peakTensionMPa
  const t = useTranslations("app.printOrientation")
  const formatter = useFormatter()
  if (failure) return <Alert>{t(failure)}</Alert>
  if (!ready) return <p role="status">{t("searching")}</p>
  return (
    <>
      <Comparison study={study} />
      {!active ? <p role="status">{t("updating")}</p> : null}
      {!search ? <Alert>{t("unstable")}</Alert> : null}
      {peak != null ? (
        <p role="status">
          {t("heat", {
            value: formatter.number(peak, { maximumSignificantDigits: 3 }),
            scale: formatter.number(scale, { maximumSignificantDigits: 3 }),
          })}
        </p>
      ) : null}
      <p className="text-muted-foreground">{t(load.samples.length ? "relative" : "noLoad")}</p>
      <p className="text-muted-foreground">{t("estimate")}</p>
    </>
  )
}

export function OrientationPanel({
  result,
  initial,
  disabled,
  actionContainer,
  onApply,
  onClose,
}: {
  result: PrintPreparationResult
  initial: OrientationRotation
  disabled: boolean
  actionContainer: ActionContainer
  onApply: (rotation: OrientationRotation) => Promise<void>
  onClose: () => void
}) {
  const t = useTranslations("app.printOrientation")
  const [meshes] = useState(() => orientationSource(result, initial))
  const [selected, select] = useState<number | null>(null)
  const load = useLoadStudy(meshes)
  const study = useOrientations(meshes, initial, load.samples)
  const frame = useFrame(study, load, selected)
  const { active, failure } = study
  return (
    <section className="@container grid min-w-0 gap-3 text-xs" aria-label={t("title")}>
      <h3 className="text-sm font-medium">{t("title")}</h3>
      <div className="grid min-w-0 gap-3 @2xl:grid-cols-2">
        <div className="grid min-w-0 content-start gap-2">
          <OrientationView
            meshes={meshes}
            onRotate={study.rotate}
            onSelect={select}
            frame={frame}
          />
          <p className="text-muted-foreground">{t("drag")}</p>
          <Angles study={study} />
        </div>
        <div className="grid min-w-0 content-start gap-3">
          <StudyResults study={study} load={load} scale={frame.scale} />
        </div>
      </div>
      {!failure && (
        <LoadControls study={load} selected={selected} disabled={disabled || !study.ready} />
      )}
      <OptionalActionPortal container={actionContainer}>
        <Button type="button" variant="outline" onClick={onClose}>
          {t("back")}
        </Button>
        <Button
          type="button"
          disabled={disabled || !!load.pending || !!failure || !active}
          onClick={() => active && onApply(active.rotation)}
        >
          {t("apply")}
        </Button>
      </OptionalActionPortal>
    </section>
  )
}
