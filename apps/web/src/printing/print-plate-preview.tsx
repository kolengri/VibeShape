import type { ResolvedAuthoredPart } from "@vibeshape/application/authored-parts"
import {
  type PrintPlate,
  positionPrintPlateMesh,
  printPlateBoundsFit,
} from "@vibeshape/domain/print-plates"
import { useTranslations } from "@vibeshape/i18n"
import { Alert } from "@vibeshape/ui/components/alert"
import { cn } from "@vibeshape/ui/lib/cn"
import { useMemo } from "react"

export function PrintPlatePreview({
  plate,
  parts,
}: {
  plate: PrintPlate
  parts: ReadonlyMap<string, ResolvedAuthoredPart>
}) {
  const t = useTranslations("app.printPlates")
  const footprints = useMemo(
    () =>
      plate.parts.flatMap((pose) => {
        const current = parts.get(pose.partId)
        const mesh = current?.body?.mesh
        if (!current || !mesh?.positions.length) return []
        const bounds = positionPrintPlateMesh(mesh.precisePositions ?? mesh.positions, pose)
        return [
          {
            id: pose.partId,
            name: current.part.name,
            ...bounds,
            fits: printPlateBoundsFit(bounds, plate.bed),
          },
        ]
      }),
    [plate, parts],
  )
  const { width, depth, margin } = plate.bed
  const usableWidth = (100 * (width - 2 * margin)) / width
  const usableDepth = (100 * (depth - 2 * margin)) / depth
  const outside = footprints.filter(({ fits }) => !fits).map(({ name }) => name)
  return (
    <figure className="grid min-w-0 content-start gap-2">
      <figcaption className="text-sm font-medium">{t("footprints")}</figcaption>
      <div className="flex items-center justify-center rounded-md border bg-muted/40 p-3">
        <div
          aria-hidden="true"
          className="relative overflow-hidden border bg-background"
          style={{ width: `${100 * Math.min(1, width / depth)}%`, aspectRatio: width / depth }}
        >
          <div
            className="absolute border border-dashed border-muted-foreground/50"
            style={{ inset: `${(100 - usableDepth) / 2}% ${(100 - usableWidth) / 2}%` }}
          />
          {footprints.map(({ id, name, minX, maxX, minY, maxY, fits }) => (
            <div
              key={id}
              title={name}
              className={cn(
                "absolute min-h-px min-w-px overflow-hidden border px-1 text-xs",
                fits ? "border-primary/70 bg-primary/20" : "border-destructive bg-destructive/20",
              )}
              style={{
                left: `${50 + (100 * minX) / width}%`,
                top: `${50 - (100 * maxY) / depth}%`,
                width: `${(100 * (maxX - minX)) / width}%`,
                height: `${(100 * (maxY - minY)) / depth}%`,
              }}
            >
              <span className="block truncate">{name}</span>
            </div>
          ))}
        </div>
      </div>
      {outside.length ? <Alert>{t("outside", { parts: outside.join(", ") })}</Alert> : null}
    </figure>
  )
}
