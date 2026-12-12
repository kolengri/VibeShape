import { useTranslations } from "@vibeshape/i18n"
import { cn } from "@vibeshape/ui/lib/cn"
import WorkflowModel from "./workflow-model"

export type WorkflowStage = "sketch" | "shape" | "export"

function ModelPreview() {
  const t = useTranslations("workflow")
  return (
    <WorkflowModel
      labels={{
        title: t("model.title"),
        hint: t("model.hint"),
        fit: t("model.fit"),
        isometric: t("model.isometric"),
        front: t("model.front"),
        top: t("model.top"),
        right: t("model.right"),
        loading: t("model.loading"),
        unavailable: t("model.unavailable"),
      }}
    />
  )
}

export function WorkflowVisual({ stage }: { stage: WorkflowStage }) {
  const t = useTranslations("workflow")
  return (
    <div
      data-stage={stage}
      className={cn(
        "workflow-visual min-w-0 border-t border-border md:col-start-2 md:row-span-2 md:row-start-1 md:border-l md:border-t-0",
        stage === "shape"
          ? "p-4 sm:p-6"
          : "blueprint-grid flex min-h-80 flex-col items-center justify-center gap-7 p-8",
      )}
      aria-hidden={stage !== "shape"}
    >
      {stage === "sketch" ? (
        <>
          <div className="relative w-full max-w-60">
            <svg
              aria-hidden="true"
              viewBox="-49 -37 98 74"
              className="w-full fill-background stroke-primary"
              strokeWidth="0.8"
            >
              <rect x="-48" y="-36" width="96" height="72" rx="8" className="fill-primary/10" />
              <circle r="16" />
              <circle cx="-32" cy="-22" r="3.25" />
              <circle cx="32" cy="-22" r="3.25" />
              <circle cx="-32" cy="22" r="3.25" />
              <circle cx="32" cy="22" r="3.25" />
            </svg>
            <span className="absolute -top-7 font-mono text-xs text-primary">{t("width")}</span>
            <span className="absolute -bottom-7 font-mono text-xs text-primary">{t("bore")}</span>
          </div>
          <p className="mt-6 font-mono text-[11px] text-muted-foreground">{t("dimensions")}</p>
        </>
      ) : stage === "shape" ? (
        <ModelPreview />
      ) : (
        <div className="w-full max-w-xs space-y-3">
          {[
            [".vshape", "native"],
            ["STEP", "exact"],
            ["3MF / STL", "mesh"],
          ].map(([format, label]) => (
            <div
              key={format}
              className="flex items-center justify-between gap-2 rounded-lg border border-border bg-background p-4 text-xs"
            >
              <span className="font-mono text-primary">{format}</span>
              <span className="text-muted-foreground">
                {t(label as "native" | "exact" | "mesh")}
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
  )
}
