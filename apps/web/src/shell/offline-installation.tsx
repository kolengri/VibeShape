import { useTranslations } from "@vibeshape/i18n"
import { createContext, type ReactNode, useContext, useEffect, useState } from "react"
import { getDesktopHost } from "../desktop/desktop-host"
import { useReportApplicationSuccess } from "./application-notices"

type Installation = "installing" | "ready" | "waiting" | "unavailable"
const InstallationContext = createContext<Installation | null>(null)

export function OfflineInstallation({ children }: { children: ReactNode }) {
  const t = useTranslations("app.offline")
  const [state, setState] = useState<Installation | null>(null)
  useReportApplicationSuccess(state === "waiting" ? t("waiting") : null)
  useEffect(() => {
    if (!import.meta.env.PROD || getDesktopHost()) return
    if (!window.isSecureContext || !("serviceWorker" in navigator)) {
      setState("unavailable")
      return
    }
    const controller = new AbortController()
    const { signal } = controller
    setState("installing")
    async function install() {
      const registration = await navigator.serviceWorker.register("/offline.js", {
        updateViaCache: "none",
      })
      if (signal.aborted) return
      function refresh() {
        if (registration.waiting && registration.active) setState("waiting")
        else if (registration.active?.state === "activated") setState("ready")
        else if (!registration.installing && !registration.active) setState("unavailable")
      }
      function observe() {
        registration.installing?.addEventListener("statechange", refresh, { signal })
        refresh()
      }
      registration.addEventListener("updatefound", observe, { signal })
      navigator.serviceWorker.addEventListener("controllerchange", refresh, { signal })
      registration.active?.addEventListener("statechange", refresh, { signal })
      observe()
    }
    void install().catch(() => {
      if (!signal.aborted) setState("unavailable")
    })
    return () => controller.abort()
  }, [])
  return <InstallationContext.Provider value={state}>{children}</InstallationContext.Provider>
}

export function OfflineStatus() {
  const state = useContext(InstallationContext)
  const t = useTranslations("app.offline")
  if (!state) return null
  return (
    <p role="status" className="text-sm break-words text-muted-foreground">
      {t("storage", { status: t(state), origin: window.location.origin })}
    </p>
  )
}
