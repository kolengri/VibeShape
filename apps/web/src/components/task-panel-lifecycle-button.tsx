import { Button, type ButtonProps } from "@vibeshape/ui/components/button"
import { CancelIcon, Check } from "@vibeshape/ui/components/icons"
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@vibeshape/ui/components/tooltip"
import { cn } from "@vibeshape/ui/lib/cn"
import { ApplyLabel } from "./apply-label"

export type TaskActionLabel = string | Readonly<{ apply: string } | { update: string }>

export function taskActionName(label: TaskActionLabel) {
  if (typeof label === "string") return label
  return "update" in label ? label.update : label.apply
}

export function TaskPanelLifecycleButton({
  kind,
  label,
  presentation = "icon",
  destructive = false,
  className,
  ...props
}: Omit<ButtonProps, "children" | "size" | "variant"> & {
  kind: "accept" | "cancel"
  label: TaskActionLabel
  presentation?: "icon" | "text"
  destructive?: boolean
}) {
  const name = taskActionName(label)
  const Icon = kind === "accept" ? Check : CancelIcon
  if (presentation === "text")
    return (
      <Button
        {...props}
        aria-label={name}
        size="sm"
        variant={kind === "cancel" ? "outline" : destructive ? "destructive" : "default"}
        className={cn("min-w-20 max-w-full", className)}
      >
        <span className="min-w-0 truncate">
          {typeof label === "string" ? label : <ApplyLabel editing={"update" in label} />}
        </span>
      </Button>
    )
  return (
    <TooltipProvider>
      <Tooltip>
        <TooltipTrigger asChild>
          <Button
            {...props}
            aria-label={name}
            size="icon-xs"
            variant={kind === "cancel" ? "ghost" : destructive ? "destructive" : "default"}
            className={cn(
              kind === "cancel" && "text-destructive hover:text-destructive",
              className,
            )}
          >
            <Icon aria-hidden="true" />
          </Button>
        </TooltipTrigger>
        <TooltipContent>{name}</TooltipContent>
      </Tooltip>
    </TooltipProvider>
  )
}
