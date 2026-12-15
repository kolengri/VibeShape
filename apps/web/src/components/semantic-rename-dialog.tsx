import { Alert } from "@vibeshape/ui/components/alert"
import { Button } from "@vibeshape/ui/components/button"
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
import { PenLine } from "@vibeshape/ui/components/icons"
import { Tooltip, TooltipContent, TooltipTrigger } from "@vibeshape/ui/components/tooltip"
import { Form, useAppForm } from "@vibeshape/ui/integrations/tanstack-form"
import { type ComponentProps, type ReactNode, useRef, useState } from "react"
import type { z } from "zod"

export type SemanticRenameResult =
  | { ok: true }
  | { ok: false; diagnostic: Readonly<{ sourceCode: string | null }> }

type RenderNameSuggestion = (draft: string, accept: (name: string) => void) => ReactNode

export type SemanticRenameDialogCopy = Readonly<{
  cancel: string
  closeLabel: string
  description: string
  fieldDescription: string
  fieldLabel: string
  invalidName: string
  shortSave?: string
  save: string
  saveFailed: string
  staleRevision: string
  title: string
  unchangedName: string
}>

function semanticNameIssue(
  value: string,
  currentName: string,
  nameSchema: z.ZodType<string>,
  copy: SemanticRenameDialogCopy,
) {
  const parsed = nameSchema.safeParse(value)
  if (!parsed.success) return copy.invalidName
  return parsed.data === currentName ? copy.unchangedName : undefined
}

function SemanticRenameForm({
  copy,
  currentName,
  nameSchema,
  renderNameSuggestion,
  onPendingChange,
  onRename,
  onRenamed,
  pending,
}: {
  copy: SemanticRenameDialogCopy
  currentName: string
  nameSchema: z.ZodType<string>
  renderNameSuggestion?: RenderNameSuggestion | undefined
  onPendingChange: (pending: boolean) => void
  onRename: (name: string) => Promise<SemanticRenameResult>
  onRenamed: (name: string) => void
  pending: boolean
}) {
  const input = useRef<HTMLInputElement>(null)
  const compact = Boolean(copy.shortSave)
  const [manuallyEdited, setManuallyEdited] = useState(false)
  const [message, setMessage] = useState<string | null>(null)
  const form = useAppForm({
    defaultValues: { name: currentName },
    onSubmit: async ({ value }) => {
      const parsed = nameSchema.safeParse(value.name)
      if (!parsed.success || parsed.data === currentName) return

      setMessage(null)
      onPendingChange(true)
      let renamedName: string | null = null
      try {
        const result = await onRename(parsed.data)
        if (result.ok) {
          renamedName = parsed.data
        } else {
          setMessage(
            result.diagnostic.sourceCode === "stale-revision"
              ? copy.staleRevision
              : copy.saveFailed,
          )
        }
      } catch {
        setMessage(copy.saveFailed)
      } finally {
        onPendingChange(false)
      }

      if (renamedName) onRenamed(renamedName)
    },
  })

  return (
    <Form
      form={form}
      aria-label={copy.title}
      className="flex min-h-0 flex-1 flex-col overflow-hidden"
    >
      <DialogBody className={compact ? "py-2" : undefined}>
        <form.AppField
          name="name"
          validators={{
            onChange: ({ value }) => semanticNameIssue(value, currentName, nameSchema, copy),
          }}
        >
          {(field) => (
            <field.TextField
              autoFocus
              ref={input}
              onValueChange={() => setManuallyEdited(true)}
              required
              autoComplete="off"
              disabled={pending}
              label={copy.fieldLabel}
              description={compact ? undefined : copy.fieldDescription}
              className={
                compact
                  ? "grid-cols-1 [&>[data-slot=field-label]]:sr-only [&>[data-slot=field-error]]:col-start-1"
                  : ""
              }
            />
          )}
        </form.AppField>
        {message ? <Alert>{message}</Alert> : null}
      </DialogBody>
      <DialogFooter className={compact ? "border-0 bg-transparent pt-1 pb-4" : undefined}>
        {!pending && !manuallyEdited && renderNameSuggestion && (
          <form.Subscribe selector={(state) => state.values.name}>
            {(draft) =>
              renderNameSuggestion(draft, (name) => {
                if (form.state.values.name !== draft) return
                form.setFieldValue("name", name)
                input.current?.focus()
              })
            }
          </form.Subscribe>
        )}
        <DialogClose asChild>
          <Button type="button" variant="outline" disabled={pending}>
            {copy.cancel}
          </Button>
        </DialogClose>
        <form.SubmitButton aria-label={copy.save}>{copy.shortSave ?? copy.save}</form.SubmitButton>
      </DialogFooter>
    </Form>
  )
}

function RenameHeader({ copy }: { copy: SemanticRenameDialogCopy }) {
  return (
    <DialogHeader className={copy.shortSave ? "border-0 pl-4 pb-0" : undefined}>
      <DialogTitle>{copy.title}</DialogTitle>
      <DialogDescription className={copy.shortSave ? "sr-only" : undefined}>
        {copy.description}
      </DialogDescription>
    </DialogHeader>
  )
}

function selectName(event: Event) {
  if (!(event.target instanceof HTMLElement)) return
  event.target.querySelector<HTMLInputElement>('input[data-autofocus="true"]')?.select()
}

const compactContent = {
  className: "max-w-[26rem]",
  onOpenAutoFocus: selectName,
}

export function SemanticRenameDialog({
  copy,
  currentName,
  formKey,
  disabled = false,
  disabledTooltip,
  nameSchema,
  renderNameSuggestion,
  onOpenChange,
  onRename,
  onRenamed,
  open,
  triggerLabel,
  triggerTooltip,
  showTrigger = true,
  onCloseAutoFocus,
}: {
  copy: SemanticRenameDialogCopy
  formKey?: string
  currentName: string
  disabled?: boolean
  disabledTooltip?: string
  nameSchema: z.ZodType<string>
  renderNameSuggestion?: RenderNameSuggestion | undefined
  onOpenChange: (open: boolean) => void
  onRename: (name: string) => Promise<SemanticRenameResult>
  onRenamed?: ((name: string) => void) | undefined
  open: boolean
  triggerLabel: string
  triggerTooltip: string
  showTrigger?: boolean
  onCloseAutoFocus?: ComponentProps<typeof DialogContent>["onCloseAutoFocus"]
}) {
  const [pending, setPending] = useState(false)
  const content = copy.shortSave ? compactContent : {}
  const tooltip = disabled ? disabledTooltip : triggerTooltip
  const changeOpen = (nextOpen: boolean) => {
    if (!nextOpen && pending) return
    onOpenChange(nextOpen)
  }

  return (
    <Dialog open={open} onOpenChange={changeOpen}>
      {showTrigger ? (
        <Tooltip>
          <TooltipTrigger asChild>
            <DialogTrigger asChild>
              <Button
                type="button"
                size="icon-sm"
                variant="ghost"
                disabled={disabled}
                aria-label={triggerLabel}
              >
                <PenLine aria-hidden="true" />
              </Button>
            </DialogTrigger>
          </TooltipTrigger>
          <TooltipContent>{tooltip}</TooltipContent>
        </Tooltip>
      ) : null}
      <DialogContent
        {...content}
        closeLabel={copy.closeLabel}
        showCloseButton={!pending}
        onCloseAutoFocus={onCloseAutoFocus}
      >
        <RenameHeader copy={copy} />
        <SemanticRenameForm
          key={formKey}
          copy={copy}
          currentName={currentName}
          nameSchema={nameSchema}
          renderNameSuggestion={renderNameSuggestion}
          onPendingChange={setPending}
          onRename={onRename}
          onRenamed={(name) => {
            onOpenChange(false)
            onRenamed?.(name)
          }}
          pending={pending}
        />
      </DialogContent>
    </Dialog>
  )
}
