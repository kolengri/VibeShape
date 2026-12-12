type TaskProgressProps = {
  status: string
  label: string
  compact?: boolean
}

export function TaskProgress({ status, label, compact = false }: TaskProgressProps) {
  return (
    <div
      data-slot={compact ? "preview-progress" : "task-progress"}
      className={
        compact
          ? "absolute inset-x-0 bottom-0"
          : "grid w-full max-w-xs gap-2 rounded-lg border bg-popover p-4 text-sm font-medium text-popover-foreground shadow-overlay"
      }
    >
      <p role="status" className={compact ? "sr-only" : "break-words"} title={status}>
        {status}
      </p>
      <div
        role="progressbar"
        aria-label={label}
        aria-valuetext={status}
        title={status}
        className="activity-track"
      />
    </div>
  )
}
