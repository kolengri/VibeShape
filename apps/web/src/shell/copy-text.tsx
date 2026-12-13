import { useTranslations } from "@vibeshape/i18n"
import { Button } from "@vibeshape/ui/components/button"
import { Copy } from "@vibeshape/ui/components/icons"
import { Input } from "@vibeshape/ui/components/input"
import { Tooltip, TooltipContent, TooltipTrigger } from "@vibeshape/ui/components/tooltip"
import { useState } from "react"

export function CopyText({ label, value, rows }: { label: string; value: string; rows?: number }) {
  const t = useTranslations("app.shell.copyText")
  const [status, setStatus] = useState<"idle" | "copied" | "failed">("idle")
  return (
    <div className="grid min-w-0 gap-2">
      <div className="flex items-center justify-between gap-2">
        <span className="font-medium">{label}</span>
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              asChild
              size="icon-sm"
              variant="outline"
              aria-label={t("copy", { label })}
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(value)
                  setStatus("copied")
                } catch {
                  setStatus("failed")
                }
              }}
            >
              {/* Keep keyboard focus during the ARIA-disabled clipboard request. */}
              <button type="button">
                <Copy aria-hidden="true" />
              </button>
            </Button>
          </TooltipTrigger>
          <TooltipContent>{t("copy", { label })}</TooltipContent>
        </Tooltip>
      </div>
      {rows ? (
        <textarea
          aria-label={label}
          readOnly
          value={value}
          rows={rows}
          className="min-w-0 w-full resize-y rounded-md border bg-muted p-3 font-mono text-xs focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        />
      ) : (
        <Input aria-label={label} readOnly value={value} className="font-mono text-xs" />
      )}
      {status !== "idle" ? (
        <p role="status" className="text-xs text-muted-foreground">
          {t(status)}
        </p>
      ) : null}
    </div>
  )
}
