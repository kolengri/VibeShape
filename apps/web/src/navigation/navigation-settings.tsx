import { useTranslations } from "@vibeshape/i18n"
import { Button } from "@vibeshape/ui/components/button"
import { CheckboxField } from "@vibeshape/ui/components/checkbox-field"
import { SelectField, SelectOption } from "@vibeshape/ui/components/select-field"
import {
  defaultNavigationPreferences,
  type NavigationPreferences,
  navigationActions,
  navigationSpeeds,
} from "@vibeshape/viewer/navigation-preferences"
import { useSyncExternalStore } from "react"
import { useViewerPreferences } from "../shell/viewer-preferences"
import { ShortcutSettings } from "./shortcut-settings"

const pointerFields = ["middleDrag", "rightDrag"] as const
const speedFields = ["orbitSpeed", "panSpeed", "zoomSpeed"] as const
const toggleFields = ["zoomToCursor", "reverseZoom"] as const

function PointerNavigationSettings() {
  const t = useTranslations("app.settings.controls")
  const navigation = useViewerPreferences((state) => state.navigation)
  const setNavigation = useViewerPreferences((state) => state.actions.setNavigation)
  function update<Key extends keyof NavigationPreferences>(
    field: Key,
    value: NavigationPreferences[Key],
  ) {
    setNavigation({ ...navigation, [field]: value })
  }
  return (
    <section className="grid gap-3" aria-labelledby="camera-navigation-settings">
      <h3 id="camera-navigation-settings" className="font-medium">
        {t("camera")}
      </h3>
      <div className="grid gap-3 sm:grid-cols-2">
        {pointerFields.map((field) => (
          <SelectField
            key={field}
            label={t(field)}
            value={navigation[field]}
            onValueChange={(value) => {
              const action = navigationActions.find((item) => item === value)
              if (action) update(field, action)
            }}
          >
            {navigationActions.map((action) => (
              <SelectOption key={action} value={action}>
                {t(action)}
              </SelectOption>
            ))}
          </SelectField>
        ))}
      </div>
      <div className="grid gap-3 sm:grid-cols-3">
        {speedFields.map((field) => (
          <SelectField
            key={field}
            label={t(field)}
            value={String(navigation[field])}
            onValueChange={(value) => {
              const speed = navigationSpeeds.find((item) => String(item) === value)
              if (speed !== undefined) update(field, speed)
            }}
          >
            {navigationSpeeds.map((speed) => (
              <SelectOption key={speed} value={String(speed)}>
                {t("speedValue", { speed })}
              </SelectOption>
            ))}
          </SelectField>
        ))}
      </div>
      {toggleFields.map((field) => (
        <CheckboxField
          key={field}
          label={t(field)}
          checked={navigation[field]}
          onChange={(event) => update(field, event.currentTarget.checked)}
        />
      ))}
      <div>
        <Button
          type="button"
          size="sm"
          variant="outline"
          onClick={() => setNavigation(defaultNavigationPreferences)}
        >
          {t("resetNavigation")}
        </Button>
      </div>
    </section>
  )
}

function SpaceMouseSettings() {
  const t = useTranslations("app.settings.controls")
  const spaceMouse = useViewerPreferences((state) => state.spaceMouse)
  const status = useSyncExternalStore(spaceMouse.subscribe, spaceMouse.status)
  const available = spaceMouse.available()
  const pending = status === "connecting" || status === "disconnecting"
  return (
    <section className="grid gap-2 border-t pt-3" aria-labelledby="space-mouse-settings">
      <h3 id="space-mouse-settings" className="font-medium">
        {t("spaceMouse")}
      </h3>
      <p className="text-xs text-muted-foreground" role="status">
        {available ? t(`deviceStatus.${status}`) : t("deviceStatus.unavailable")}
      </p>
      {available && (
        <div>
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={pending}
            aria-busy={pending}
            onClick={() =>
              status === "connected" ? spaceMouse.disconnect() : spaceMouse.connect()
            }
          >
            {status === "connected" || status === "disconnecting" ? t("disconnect") : t("connect")}
          </Button>
        </div>
      )}
    </section>
  )
}

export function NavigationSettings() {
  return (
    <div className="grid gap-4">
      <PointerNavigationSettings />
      <ShortcutSettings />
      <SpaceMouseSettings />
    </div>
  )
}
