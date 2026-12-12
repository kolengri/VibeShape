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
          ? "grid min-w-6 max-w-[55%] shrink-[6] gap-0.5 self-center text-xs text-muted-foreground"
          : "grid w-full max-w-xs gap-2 rounded-lg border bg-popover p-4 text-sm font-medium text-popover-foreground shadow-overlay"
      }
    >
      <p role="status" className={compact ? "truncate leading-4" : "break-words"} title={status}>
        {status}
      </p>
      <div
        role="progressbar"
        aria-label={label}
        aria-valuetext={status}
        className="activity-track"
      />
    </div>
  )
}
