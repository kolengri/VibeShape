import { documentNameInputSchema } from "@vibeshape/domain/document"
import { useTranslations } from "@vibeshape/i18n"
import { type ComponentProps, useState } from "react"
import { ProjectNameSuggestion } from "../assistant/project-name-suggestion"
import {
  SemanticRenameDialog,
  type SemanticRenameDialogCopy,
} from "../components/semantic-rename-dialog"
import {
  type DocumentControllerState,
  getProjectActionBlock,
  renameActiveProject,
} from "./document-controller"

export function projectRenameAvailable(controller: DocumentControllerState) {
  return (
    controller.status === "ready" &&
    controller.report?.mode === "read-write" &&
    controller.saveStatus !== "saving" &&
    !getProjectActionBlock()
  )
}

function untitledProject(
  controller: DocumentControllerState,
  defaultName: string,
  enabled: boolean,
) {
  const report = controller.report
  if (
    !enabled ||
    controller.status !== "ready" ||
    controller.saveStatus !== "saved" ||
    report?.mode !== "read-write" ||
    report.snapshot.name !== defaultName
  )
    return null
  return report.snapshot
}

export function DocumentRenameDialog({
  controller,
  disabled = false,
  onRenamed,
  open: controlledOpen,
  onOpenChange,
  showTrigger = true,
  onCloseAutoFocus,
}: {
  controller: DocumentControllerState
  disabled?: boolean
  onRenamed?: (name: string) => void
  open?: boolean
  onOpenChange?: (open: boolean) => void
  showTrigger?: boolean
  onCloseAutoFocus?: ComponentProps<typeof SemanticRenameDialog>["onCloseAutoFocus"]
}) {
  const t = useTranslations("app.projectRename")
  const appBar = useTranslations("app.shell.applicationBar")
  const [localOpen, setLocalOpen] = useState(false)
  const report = controller.report
  const currentName = report?.snapshot.name ?? t("title")
  const writable = controller.status === "ready" && report?.mode === "read-write"
  const open = controlledOpen ?? localOpen
  const candidate = untitledProject(controller, appBar("untitledProject"), open && !disabled)
  const copy: SemanticRenameDialogCopy = {
    cancel: t("cancel"),
    closeLabel: t("closeLabel"),
    description: t("description"),
    fieldDescription: t("fieldDescription"),
    fieldLabel: t("fieldLabel"),
    invalidName: t("invalidName"),
    save: t("save"),
    shortSave: t("shortSave"),
    saveFailed: t("saveFailed"),
    staleRevision: t("staleRevision"),
    title: t("title"),
    unchangedName: t("unchangedName"),
  }

  return (
    <SemanticRenameDialog
      formKey={JSON.stringify([report?.snapshot.id, currentName])}
      copy={copy}
      renderNameSuggestion={
        candidate
          ? (draft, accept) => (
              <ProjectNameSuggestion
                key={candidate.revision}
                draft={draft}
                snapshot={candidate}
                authority={controller.authoredSnapshot}
                onSuggest={accept}
              />
            )
          : undefined
      }
      currentName={currentName}
      disabled={disabled || !writable}
      disabledTooltip={t("readOnly")}
      nameSchema={documentNameInputSchema}
      open={open}
      showTrigger={showTrigger}
      triggerLabel={report ? t("trigger", { name: currentName }) : t("tooltip")}
      triggerTooltip={t("tooltip")}
      onOpenChange={onOpenChange ?? setLocalOpen}
      onCloseAutoFocus={onCloseAutoFocus}
      onRename={(name) => renameActiveProject(report?.snapshot.revision ?? 0, name)}
      onRenamed={onRenamed}
    />
  )
}
