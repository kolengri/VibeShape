import { useFormatter, useTranslations } from "@vibeshape/i18n"
import type { PrintVolumeFit } from "@vibeshape/print-analysis"
import type { PrinterProfile } from "@vibeshape/protocol"
import { cn } from "@vibeshape/ui/lib/cn"

export function PrintVolumeStatus({
  profile,
  report,
  compact = false,
}: {
  profile: PrinterProfile
  report: PrintVolumeFit | null
  compact?: boolean
}) {
  const t = useTranslations("app.printer")
  const formatter = useFormatter()
  return (
    <div
      role="status"
      className={cn("grid gap-1 text-xs wrap-anywhere", {
        "border-s-2 border-diagnostic-warning ps-2": report !== null && !report.fits,
      })}
    >
      <p>
        {t("dimensions", {
          name: profile.name,
          width: profile.width,
          depth: profile.depth,
          height: profile.height,
        })}
      </p>
      {profile.margin > 0 ? <p>{t("edgeMargin", { margin: profile.margin })}</p> : null}
      <p className="font-medium">
        {t(report === null ? "unknown" : report.fits ? "fits" : "exceeds")}
      </p>
      {report?.overruns.map((overrun) => (
        <p key={`${overrun.axis}-${overrun.side}`}>
          {t("overrun", {
            axis: overrun.axis.toUpperCase(),
            side: t(overrun.side),
            distance: formatter.number(overrun.millimeters, {
              minimumFractionDigits: 2,
              maximumFractionDigits: overrun.millimeters < 0.01 ? 6 : 2,
            }),
          })}
        </p>
      ))}
      {!compact ? <p className="text-muted-foreground">{t("advisory")}</p> : null}
    </div>
  )
}
