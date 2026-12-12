import { useFormatter, useTranslations } from "@vibeshape/i18n"
import { Alert } from "@vibeshape/ui/components/alert"
import { TaskPanelLayout } from "../components/task-panel-layout"
import { PlanarImportPreview } from "../features/planar-import/import-preview"
import { ReviewActions } from "./automation-review-actions"
import type { AutomationReviewState } from "./automation-review-state"
import type { PlanarImportReviewInput } from "./planar-import-upload-session"

export function PlanarImportReviewPanel({
  review,
}: {
  review: AutomationReviewState & { input: PlanarImportReviewInput }
}) {
  const t = useTranslations("app.shell.taskPanel.planarImportReview")
  const actions = useTranslations("app.shell.taskPanel.automationReview")
  const formatter = useFormatter()
  const { input } = review
  const number = (value: number) => formatter.number(value, { maximumFractionDigits: 3 })
  return (
    <section
      aria-label={t("title")}
      className="flex min-h-0 min-w-0 flex-col overflow-hidden border-l bg-panel"
    >
      <TaskPanelLayout
        contentClassName="min-h-8"
        title={t("title")}
        actions={<ReviewActions review={review} t={actions} />}
      >
        <div className="grid min-w-0 content-start gap-3">
          <p className="text-sm">{t("description")}</p>
          <dl className="grid gap-1 text-xs">
            <div>
              <dt className="font-medium">{t("file")}</dt>
              <dd>{input.source.upload.filename}</dd>
            </div>
            <div>
              <dt className="font-medium">{t("label")}</dt>
              <dd>{input.label}</dd>
            </div>
            <div>
              <dt className="font-medium">{t("units")}</dt>
              <dd>
                {t("normalization", {
                  sourceUnit: input.source.normalization.sourceUnit,
                  scale: number(input.source.normalization.scaleToMillimeters),
                })}
              </dd>
            </div>
          </dl>
          <p className="text-xs">
            {t("plane", { plane: input.source.upload.plane.toUpperCase() })}
          </p>
          <p className="text-xs text-muted-foreground">{t(input.source.unitPolicy)}</p>
          <PlanarImportPreview inspection={input.inspection} label={t("preview")} />
          <p className="text-xs">
            {t("size", {
              x: number(input.source.bounds.max[0] - input.source.bounds.min[0]),
              y: number(input.source.bounds.max[1] - input.source.bounds.min[1]),
            })}
          </p>
          <ul className="grid gap-1 text-xs">
            <li>{t("paths", { count: input.source.pathOutputs.length })}</li>
            <li>{t("closedPaths", { count: input.source.closedPaths })}</li>
            <li>{t("curves", { count: input.source.curves })}</li>
          </ul>
          {review.status === "error" && <Alert aria-live="polite">{actions("applyFailed")}</Alert>}
        </div>
      </TaskPanelLayout>
    </section>
  )
}
