import { useTranslations } from "@vibeshape/i18n"
import { geometryExportFormatSchema } from "@vibeshape/protocol"
import { Button } from "@vibeshape/ui/components/button"
import { CheckboxField } from "@vibeshape/ui/components/checkbox-field"
import {
  Dialog,
  DialogBody,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@vibeshape/ui/components/dialog"
import { Settings as SettingsIcon } from "@vibeshape/ui/components/icons"
import { SelectField, SelectOption } from "@vibeshape/ui/components/select-field"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@vibeshape/ui/components/tabs"
import { useState } from "react"
import { type DialogOpenProps, useDialogOpen } from "../components/use-dialog-open"
import { DesktopMcpSettings } from "../desktop/desktop-mcp-settings"
import type { DocumentControllerState } from "../document/document-controller"
import { DocumentDisplayUnitsSettings } from "../document/document-display-units-dialog"
import { exportFormatTitleKeys } from "../document/document-export-options"
import { NavigationSettings } from "../navigation/navigation-settings"
import { PrinterSettings } from "../printing/printer-settings"
import { useViewerPreferences } from "./viewer-preferences"
import { WorkspaceLayoutSettings } from "./workspace-layout-settings"

/** Offers every protocol export format so a format chosen in an export dialog stays selectable. */
function PreferredExportFormatField() {
  const t = useTranslations("app.settings")
  const exportT = useTranslations("app.export")
  const format = useViewerPreferences((state) => state.preferredExportFormat)
  const setFormat = useViewerPreferences((state) => state.actions.setPreferredExportFormat)
  return (
    <SelectField
      label={t("exportFormat")}
      value={format}
      onValueChange={(value) => {
        const parsed = geometryExportFormatSchema.safeParse(value)
        if (parsed.success) setFormat(parsed.data)
      }}
    >
      {geometryExportFormatSchema.options.map((option) => (
        <SelectOption key={option} value={option}>
          {exportT(exportFormatTitleKeys[option])}
        </SelectOption>
      ))}
    </SelectField>
  )
}

export function SettingsDialog({
  controller,
  blocked,
  showTrigger = true,
  open: controlledOpen,
  onOpenChange,
  onCloseAutoFocus,
}: DialogOpenProps & {
  controller: DocumentControllerState
  blocked: boolean
}) {
  const t = useTranslations("app.settings")
  const [open, setOpen] = useDialogOpen(controlledOpen, onOpenChange)
  const [pending, setPending] = useState(false)
  const [category, setCategory] = useState("appearance")
  const printerT = useTranslations("app.printer")
  const categories = [
    { value: "appearance", label: t("appearance") },
    { value: "workspace", label: t("workspace") },
    { value: "controls", label: t("controls.title") },
    { value: "printer", label: printerT("title") },
    { value: "project", label: t("project") },
    { value: "export", label: t("export") },
    { value: "connections", label: t("connections") },
    { value: "about", label: t("about.title") },
  ]
  const preferences = useViewerPreferences((state) => state)
  const closeAction = (
    <DialogClose asChild>
      <Button type="button" variant="outline" disabled={pending}>
        {t("done")}
      </Button>
    </DialogClose>
  )
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) setOpen(next)
      }}
    >
      {showTrigger ? (
        <DialogTrigger asChild>
          <Button
            type="button"
            size="icon"
            variant="outline"
            aria-label={t("title")}
            title={t("title")}
          >
            <SettingsIcon aria-hidden="true" />
          </Button>
        </DialogTrigger>
      ) : null}
      <DialogContent
        onCloseAutoFocus={onCloseAutoFocus}
        showCloseButton={!pending}
        closeLabel={t("close")}
        className="max-w-3xl"
      >
        <DialogHeader>
          <DialogTitle>{t("title")}</DialogTitle>
          <DialogDescription>{t("description")}</DialogDescription>
        </DialogHeader>
        <Tabs
          value={category}
          onValueChange={(next) => {
            if (!pending) setCategory(next)
          }}
          className="flex min-h-0 flex-1 flex-col overflow-hidden"
        >
          <TabsList aria-label={t("title")} className="mx-4 mt-3 shrink-0">
            {categories.map(({ value, label }) => (
              <TabsTrigger
                className="px-2 py-1.5 text-xs"
                key={value}
                value={value}
                disabled={pending}
              >
                {label}
              </TabsTrigger>
            ))}
          </TabsList>
          <DialogBody hidden={category === "project" || category === "printer"}>
            <TabsContent
              forceMount
              value="appearance"
              hidden={category !== "appearance"}
              className="grid gap-3"
            >
              <h3 className="font-medium">{t("appearance")}</h3>
              <SelectField
                label={t("theme.label")}
                value={preferences.theme}
                onValueChange={(theme) => {
                  if (theme === "dark" || theme === "light" || theme === "system")
                    preferences.actions.setTheme(theme)
                }}
              >
                <SelectOption value="dark">{t("theme.dark")}</SelectOption>
                <SelectOption value="light">{t("theme.light")}</SelectOption>
                <SelectOption value="system">{t("theme.system")}</SelectOption>
              </SelectField>
            </TabsContent>
            <TabsContent
              forceMount
              value="workspace"
              hidden={category !== "workspace"}
              className="grid gap-3"
            >
              <h3 className="font-medium">{t("workspace")}</h3>
              <CheckboxField
                presentation="switch"
                label={t("autoHideConsumedSketches")}
                checked={preferences.autoHideConsumedSketches}
                onChange={(event) =>
                  preferences.actions.setAutoHideConsumedSketches(event.currentTarget.checked)
                }
              />
              <p className="text-xs text-muted-foreground">{t("autoHideDescription")}</p>
              <WorkspaceLayoutSettings />
            </TabsContent>
            <TabsContent value="controls">
              <NavigationSettings />
            </TabsContent>
            <TabsContent
              forceMount
              value="export"
              hidden={category !== "export"}
              className="grid gap-3"
            >
              <h3 className="font-medium">{t("export")}</h3>
              <PreferredExportFormatField />
              <p className="text-xs text-muted-foreground">{t("exportDescription")}</p>
            </TabsContent>
            <TabsContent
              forceMount
              value="connections"
              hidden={category !== "connections"}
              className="grid gap-3"
            >
              <DesktopMcpSettings />
            </TabsContent>
            <TabsContent
              forceMount
              value="about"
              hidden={category !== "about"}
              className="grid gap-3"
            >
              <h3 className="font-medium">{t("about.title")}</h3>
              <p className="text-sm text-muted-foreground">{t("about.licenses")}</p>
              <Button variant="link" className="w-fit px-0" asChild>
                <a href="/sources/index.html" target="_blank" rel="noopener noreferrer">
                  {t("about.sources")}
                </a>
              </Button>
            </TabsContent>
          </DialogBody>
          <TabsContent
            forceMount
            value="printer"
            hidden={category !== "printer"}
            className="flex min-h-0 flex-1 flex-col overflow-hidden"
          >
            <PrinterSettings closeAction={closeAction} />
          </TabsContent>
          <TabsContent
            forceMount
            value="project"
            hidden={category !== "project"}
            className="flex min-h-0 flex-1 flex-col overflow-hidden"
          >
            <DocumentDisplayUnitsSettings
              controller={controller}
              blocked={blocked}
              onPendingChange={setPending}
              closeAction={closeAction}
            />
          </TabsContent>
        </Tabs>
        {category !== "project" && category !== "printer" ? (
          <DialogFooter>{closeAction}</DialogFooter>
        ) : null}
      </DialogContent>
    </Dialog>
  )
}
