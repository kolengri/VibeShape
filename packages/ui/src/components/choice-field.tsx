import * as React from "react"

import { CompactFields, Field, FieldError } from "#components/field"
import { FieldHelp } from "#components/field-help"
import { NativeSelectField } from "#components/native-select-field"
import { cn } from "#lib/cn"

export type ChoiceFieldOption = Readonly<{
  value: string
  label: React.ReactNode
  description?: React.ReactNode
  disabled?: boolean | undefined
}>

export type ChoiceFieldProps = Readonly<{
  options: readonly ChoiceFieldOption[]
  label: React.ReactNode
  onValueChange?: ((value: string) => void) | undefined
  onBlur?: React.FocusEventHandler<HTMLInputElement | HTMLSelectElement> | undefined
  description?: React.ReactNode
  error?: React.ReactNode
  id?: string | undefined
  name?: string | undefined
  disabled?: boolean | undefined
  required?: boolean | undefined
  className?: string | undefined
}> &
  (
    | { presentation: "auto"; value: string; defaultValue?: never }
    | { presentation?: "buttons"; value?: string | undefined; defaultValue?: string | undefined }
  )

function hasFieldContent(content: React.ReactNode) {
  return content !== undefined && content !== null && content !== ""
}

function fieldContent(id: string, description: React.ReactNode, error: React.ReactNode) {
  const hasDescription = hasFieldContent(description)
  const hasError = hasFieldContent(error)
  const describedBy = [hasDescription && `${id}-description`, hasError && `${id}-error`]
    .filter(Boolean)
    .join(" ")
  return { hasDescription, hasError, describedBy }
}

type ChoiceOptionProps = Pick<
  ChoiceFieldProps,
  "value" | "defaultValue" | "disabled" | "required" | "onValueChange" | "onBlur"
> & {
  id: string
  option: ChoiceFieldOption
  name: string
  compact: boolean
  hasError: boolean
  describedBy: string
}

function optionDescription(id: string, option: ChoiceFieldOption, describedBy: string) {
  return (
    [describedBy, option.description ? `${id}-description` : undefined].filter(Boolean).join(" ") ||
    undefined
  )
}

function ChoiceOption({
  id,
  option,
  compact,
  name,
  value,
  defaultValue,
  disabled,
  required,
  onValueChange,
  onBlur,
  hasError,
  describedBy,
}: ChoiceOptionProps) {
  return (
    <div
      className={cn(
        "relative flex min-w-0 max-w-full flex-auto cursor-pointer items-center gap-2 rounded-md border border-input px-2 py-1.5 text-sm",
        compact && segment,
        "has-checked:border-ring has-checked:bg-accent has-checked:text-accent-foreground",
        "has-focus-visible:border-ring has-focus-visible:ring-[3px] has-focus-visible:ring-ring/50",
        "forced-colors:has-checked:outline-2 forced-colors:has-checked:outline-solid forced-colors:has-checked:-outline-offset-3 forced-colors:has-checked:outline-[Highlight]",
        "forced-colors:has-focus-visible:outline-2 forced-colors:has-focus-visible:outline-dashed forced-colors:has-focus-visible:outline-offset-2 forced-colors:has-focus-visible:outline-[Highlight]",
        "has-disabled:cursor-not-allowed has-disabled:opacity-50",
        "[&>[data-slot=field-help]]:relative [&>[data-slot=field-help]]:z-10",
      )}
    >
      <label
        className={cn(
          "flex min-w-0 flex-1 cursor-pointer items-center gap-2",
          compact && "justify-center",
        )}
      >
        <input
          type="radio"
          id={id}
          name={name}
          value={option.value}
          checked={value === undefined ? undefined : value === option.value}
          defaultChecked={value === undefined ? defaultValue === option.value : undefined}
          disabled={disabled || option.disabled}
          required={required}
          aria-invalid={hasError || undefined}
          aria-labelledby={`${id}-label`}
          aria-describedby={optionDescription(id, option, describedBy)}
          onBlur={onBlur}
          onChange={(event) => {
            if (event.currentTarget.checked) onValueChange?.(event.currentTarget.value)
          }}
          className="absolute inset-0 size-full cursor-pointer opacity-0 disabled:cursor-not-allowed"
        />
        <span className="min-w-0 wrap-anywhere">
          <span id={`${id}-label`}>{option.label}</span>
        </span>
      </label>
      {option.description ? (
        <FieldHelp label={option.label} descriptionId={`${id}-description`}>
          {option.description}
        </FieldHelp>
      ) : null}
    </div>
  )
}

function choiceGrid(inline: boolean | undefined) {
  return cn(
    "flex min-w-0 w-full flex-wrap items-center gap-x-2 gap-y-1",
    inline !== undefined && "grid grid-cols-1",
    inline && "grid-cols-[minmax(0,2fr)_minmax(0,3fr)]",
  )
}

function ChoiceButtons({
  options,
  label,
  description,
  error,
  id: providedId,
  name,
  disabled,
  required,
  className,
  inline,
  presentation: _presentation,
  ...control
}: ChoiceFieldProps & { inline?: boolean }) {
  const generatedId = React.useId()
  const id = providedId ?? generatedId
  const { hasDescription, hasError, describedBy } = fieldContent(id, description, error)

  return (
    <Field
      data-component="choice-field"
      data-disabled={disabled || undefined}
      data-invalid={hasError || undefined}
      className={className}
      orientation="vertical"
    >
      <fieldset
        id={id}
        aria-labelledby={`${id}-label`}
        disabled={disabled}
        aria-describedby={describedBy || undefined}
        aria-invalid={hasError || undefined}
        className={choiceGrid(inline)}
      >
        <legend className="sr-only">{label}</legend>
        <div className="min-w-0 flex-1 basis-28 text-xs font-medium wrap-anywhere">
          <span data-slot="field-label-row" className="flex min-w-0 items-center gap-1">
            <span className="min-w-0">
              <span id={`${id}-label`}>{label}</span>
              <span hidden={!required} className="ml-0.5 text-destructive" aria-hidden="true">
                *
              </span>
            </span>
            {hasDescription ? (
              <FieldHelp label={label} descriptionId={`${id}-description`}>
                {description}
              </FieldHelp>
            ) : null}
          </span>
        </div>
        <div
          className={cn(
            "flex min-w-0 flex-[3_1_12rem] flex-wrap gap-1",
            inline !== undefined && segmentRow,
          )}
        >
          {options.map((option, index) => (
            <ChoiceOption
              key={option.value}
              id={`${id}-${index}`}
              compact={inline !== undefined}
              option={option}
              name={name ?? id}
              {...control}
              disabled={disabled}
              required={required}
              hasError={hasError}
              describedBy={describedBy}
            />
          ))}
        </div>
        <FieldError id={`${id}-error`} className="col-span-full basis-full">
          {error}
        </FieldError>
      </fieldset>
    </Field>
  )
}

const segmentRow = "flex gap-1 rounded-md border border-input bg-background p-0.5 dark:bg-input/30"
const segment =
  "flex-auto rounded-sm border border-transparent px-1.5 py-0.5 text-center text-xs font-medium leading-4"

function useChoiceFit() {
  const root = React.useRef<HTMLDivElement>(null)
  const probe = React.useRef<HTMLDivElement>(null)
  const [fit, setFit] = React.useState<"inline" | "stacked" | "dropdown" | null>(null)
  const measure = React.useCallback(() => {
    const field = root.current
    if (!field || field.contains(field.ownerDocument.activeElement)) return
    const width = field.getBoundingClientRect().width
    const needed = probe.current?.getBoundingClientRect().width
    if (!width || !needed) return
    // Match the horizontal Field grid's 2:3 columns and 8px gap.
    setFit(needed > width ? "dropdown" : needed <= (width - 8) * 0.6 ? "inline" : "stacked")
  }, [])
  React.useLayoutEffect(() => {
    measure()
    if (!root.current || !probe.current || typeof ResizeObserver === "undefined") return
    const resize = new ResizeObserver(measure)
    resize.observe(root.current)
    resize.observe(probe.current)
    return () => resize.disconnect()
  }, [measure])
  return { root, probe, fit, onBlurCapture: () => queueMicrotask(measure) }
}

function ChoiceDropdown({
  options,
  label,
  value,
  name,
  onValueChange,
  onBlur,
  ...props
}: ChoiceFieldProps) {
  return (
    <NativeSelectField
      label={label}
      id={props.id}
      className={props.className}
      name={name}
      value={value}
      required={props.required}
      disabled={props.disabled}
      description={props.description}
      error={props.error}
      onBlur={onBlur}
      onChange={(event) => onValueChange?.(event.currentTarget.value)}
    >
      {options.map((option) => (
        <option key={option.value} value={option.value} disabled={option.disabled}>
          {option.label}
        </option>
      ))}
    </NativeSelectField>
  )
}

function AdaptiveChoiceField(props: ChoiceFieldProps) {
  const { root, probe, fit, onBlurCapture } = useChoiceFit()
  const dropdown = fit === "dropdown" || (fit === null && props.presentation === "auto")
  return (
    <div
      ref={root}
      onBlurCapture={onBlurCapture}
      className="relative min-w-0"
      data-choice-layout={fit}
    >
      {dropdown ? (
        <ChoiceDropdown {...props} />
      ) : (
        <ChoiceButtons {...props} inline={fit === "inline"} />
      )}
      <div
        inert
        aria-hidden="true"
        className="pointer-events-none invisible absolute inset-0 overflow-hidden [contain:strict]"
      >
        <div ref={probe} className={cn(segmentRow, "w-max whitespace-nowrap")}>
          {props.options.map(({ value, label }) => (
            <span
              key={value}
              data-text={label}
              className={cn(segment, "before:content-[attr(data-text)]")}
            />
          ))}
        </div>
      </div>
    </div>
  )
}

export function ChoiceField(props: ChoiceFieldProps) {
  const compact = React.useContext(CompactFields)
  const adaptive = props.presentation ? props.presentation === "auto" : compact
  if (
    adaptive &&
    props.value !== undefined &&
    props.options.some((option) => option.value === props.value) &&
    props.options.every((option) => typeof option.label === "string" && !option.description)
  ) {
    return <AdaptiveChoiceField {...props} />
  }
  return <ChoiceButtons {...props} />
}
