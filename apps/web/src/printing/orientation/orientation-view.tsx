import { useTranslations } from "@vibeshape/i18n"
import type { OrientationRotation } from "@vibeshape/print-analysis/orientation"
import type { PrintPreparationMesh } from "@vibeshape/protocol"
import { Alert } from "@vibeshape/ui/components/alert"
import type { createOrientationView, OrientationFrame } from "@vibeshape/viewer/print-orientation"
import { useEffect, useRef, useState } from "react"

export function OrientationView({
  meshes,
  frame,
  onRotate,
  onSelect,
}: {
  meshes: PrintPreparationMesh[]
  frame: OrientationFrame
  onRotate: (rotation: OrientationRotation) => void
  onSelect: (facet: number | null) => void
}) {
  const t = useTranslations("app.printOrientation")
  const canvas = useRef<HTMLCanvasElement>(null)
  const [view, setView] = useState<ReturnType<typeof createOrientationView> | null>(null)
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    let disposed = false
    let instance: ReturnType<typeof createOrientationView> | undefined
    void import("@vibeshape/viewer/print-orientation")
      .then(({ createOrientationView }) => {
        if (disposed || !canvas.current) return
        instance = createOrientationView(canvas.current, meshes, { onRotate, onSelect })
        setView(instance)
      })
      .catch(() => {
        if (!disposed) setFailed(true)
      })
    return () => {
      disposed = true
      instance?.dispose()
    }
  }, [meshes, onRotate, onSelect])
  useEffect(() => {
    view?.update(frame)
  }, [view, frame])
  if (failed) return <Alert>{t("viewFailed")}</Alert>
  return (
    <div className="h-72 min-w-0 overflow-hidden rounded-md border bg-muted/30">
      <canvas className="h-full w-full touch-none" ref={canvas} aria-label={t("canvas")} />
    </div>
  )
}
