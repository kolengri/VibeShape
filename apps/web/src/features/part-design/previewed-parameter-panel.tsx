import type { ReactNode } from "react"
import type { FeaturePreviewState } from "../preview/use-feature-preview"
import { ParameterPanel, type ParameterPanelCopy } from "./parameter-panel"
import { featureActionLabel, TaskPanelFormActions } from "./task-panel-form-actions"

export type PreviewedParameterPanelCopy = ParameterPanelCopy &
  Readonly<{ parameters: string; submit: string; previewFailed: string }>

/** Parameter panel whose Apply waits for the latest exact preview and explains a failed one. */
export function PreviewedParameterPanel({
  acceptDisabled = false,
  children,
  copy,
  mode,
  disabled,
  message,
  onCancel,
  pending,
  previewDiagnostic,
  previewStatus,
}: Readonly<{
  acceptDisabled?: boolean
  children: ReactNode
  mode: "create" | "edit"
  copy: PreviewedParameterPanelCopy
  disabled: boolean
  message: string | null
  onCancel: () => void
  pending: boolean
  previewDiagnostic?: string | undefined
  previewStatus?: FeaturePreviewState["status"] | undefined
}>) {
  return (
    <ParameterPanel
      previewStatus={previewStatus}
      copy={copy}
      legend={copy.parameters}
      disabled={disabled || pending}
      message={
        message ?? (previewStatus === "error" ? (previewDiagnostic ?? copy.previewFailed) : null)
      }
      actions={
        <TaskPanelFormActions
          acceptLabel={featureActionLabel(mode, copy.submit, "apply")}
          ariaLabel={copy.title}
          cancelLabel={copy.cancel}
          disabled={disabled || acceptDisabled}
          onCancel={onCancel}
          previewStatus={previewStatus}
        />
      }
    >
      {children}
    </ParameterPanel>
  )
}
