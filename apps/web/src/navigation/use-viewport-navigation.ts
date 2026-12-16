import { useBlockingActivity } from "@vibeshape/ui/components/activity"
import type { GeometryViewport } from "@vibeshape/viewer/three-viewport"
import { type RefObject, useEffect, useLayoutEffect } from "react"
import { useOptionalViewerPreferences } from "../shell/viewer-preferences"

export function useViewportNavigation(
  viewport: RefObject<GeometryViewport | null>,
  region: RefObject<HTMLElement | null>,
  available: boolean,
) {
  const navigation = useOptionalViewerPreferences((state) => state.navigation)
  const spaceMouse = useOptionalViewerPreferences((state) => state.spaceMouse)
  const blocking = useBlockingActivity() !== null
  useLayoutEffect(() => {
    if (available) viewport.current?.setNavigationPreferences?.(navigation)
  }, [available, navigation, viewport])
  useEffect(() => {
    if (blocking || !available) return
    return spaceMouse.subscribeMotion((motion, seconds) => {
      // Only the visible viewport under the pointer consumes device reports.
      if (region.current?.matches(":hover"))
        viewport.current?.applySpatialNavigation?.(motion, seconds)
    })
  }, [available, blocking, region, spaceMouse, viewport])
}
