import type { AssistantSnapshot } from "@vibeshape/automation-api/assistant"
import { useTranslations } from "@vibeshape/i18n"
import { useReportActivity } from "@vibeshape/ui/components/activity"
import { Alert } from "@vibeshape/ui/components/alert"
import { Button } from "@vibeshape/ui/components/button"
import { ChoiceField } from "@vibeshape/ui/components/choice-field"
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
} from "@vibeshape/ui/components/command"
import { ChevronDown, IndicatorCheckIcon } from "@vibeshape/ui/components/icons"
import { Label } from "@vibeshape/ui/components/label"
import { Popover, PopoverContent, PopoverTrigger } from "@vibeshape/ui/components/popover"
import { SelectField, SelectOption } from "@vibeshape/ui/components/select-field"
import { Switch } from "@vibeshape/ui/components/switch"
import { cn } from "@vibeshape/ui/lib/cn"
import { useRef, useState } from "react"
import { useReportApplicationError } from "../shell/application-notices"
import type { createNativeChatController } from "./native-chat-controller"

type Session = Pick<
  ReturnType<typeof createNativeChatController>,
  "setMode" | "setModel" | "setConfigOption"
>
type Setting = {
  key: string
  name: string
  category?: string | undefined
  description?: string | undefined
  currentValue: string | null
  options: AssistantSnapshot["models"]
  select: (value: string) => Promise<void>
}

function useSessionSettings(chat: Session, snapshot: AssistantSnapshot) {
  const t = useTranslations("app.assistant")
  const settings: Setting[] = snapshot.configOptions.map((option) => ({
    ...option,
    key: `config-${option.id}`,
    select: (value) => chat.setConfigOption(option.id, value),
  }))
  if (snapshot.models.length && !settings.some(({ category }) => category === "model")) {
    settings.push({
      key: "model",
      category: "model",
      name: t("model"),
      currentValue: snapshot.currentModelId,
      options: snapshot.models,
      select: chat.setModel,
    })
  }
  if (snapshot.modes.length && !settings.some(({ category }) => category === "mode")) {
    settings.push({
      key: "mode",
      category: "mode",
      name: t("mode"),
      currentValue: snapshot.currentModeId,
      options: snapshot.modes,
      select: chat.setMode,
    })
  }
  const model = settings.find((setting) => setting.category === "model")
  const effort = settings.find((setting) => setting.category === "thought_level")
  return {
    model,
    effort,
    other: settings.filter((setting) => setting !== model && setting !== effort),
  }
}

function selectedName(setting: Setting) {
  return (
    setting.options.find(({ id }) => id === setting.currentValue)?.name ??
    setting.currentValue ??
    "—"
  )
}

type ChoiceProps = {
  setting: Setting
  locked: boolean
  change: (setting: Setting, value: string) => Promise<void>
}

function ModelChoices({ setting, locked, change }: ChoiceProps) {
  const t = useTranslations("app.assistant")
  return (
    <Command label={setting.name} className="h-auto min-w-0 rounded-none">
      <CommandInput placeholder={t("searchModels")} aria-label={t("searchModels")} />
      <CommandList aria-label={setting.name} className="max-h-64 overscroll-contain p-1">
        <CommandEmpty>{t("noModels")}</CommandEmpty>
        {setting.options.map(({ id, name }) => (
          <CommandItem
            key={id}
            value={JSON.stringify(id)}
            keywords={[name, id]}
            disabled={locked}
            aria-current={id === setting.currentValue}
            onSelect={() => void change(setting, id)}
          >
            <span className="min-w-0 flex-1 wrap-anywhere">{name}</span>
            {id === setting.currentValue && <IndicatorCheckIcon aria-hidden="true" />}
          </CommandItem>
        ))}
      </CommandList>
      {setting.description && (
        <p className="px-3 py-2 text-xs wrap-anywhere text-muted-foreground">
          {setting.description}
        </p>
      )}
    </Command>
  )
}

function RadioChoices({ setting, locked, change }: ChoiceProps) {
  return (
    <ChoiceField
      label={setting.name}
      description={setting.description}
      value={setting.currentValue ?? ""}
      disabled={locked || !setting.options.length}
      className={
        setting.category === "thought_level"
          ? "p-3 [&_fieldset>div:last-child]:flex-col"
          : undefined
      }
      options={setting.options.map(({ id, name }) => ({
        value: id,
        label: (
          <span className="flex items-center gap-1">
            {name}
            {id === setting.currentValue && (
              <IndicatorCheckIcon aria-hidden="true" className="size-4 shrink-0" />
            )}
          </span>
        ),
      }))}
      onValueChange={(value) => void change(setting, value)}
    />
  )
}

function BinarySetting(props: ChoiceProps) {
  const { setting, locked, change } = props
  const { options, currentValue } = setting

  const on = options.find(({ id }) => id === "on" || id === "true")
  const off = options.find(({ id }) => id === "off" || id === "false")
  if (!on || !off || (currentValue !== on.id && currentValue !== off.id))
    return <RadioChoices {...props} />
  const checked = currentValue === on.id
  return (
    <Label className="flex min-h-8 min-w-0 cursor-pointer items-center justify-between gap-3 has-disabled:cursor-not-allowed">
      <span className="min-w-0 text-xs font-medium wrap-anywhere">
        {setting.name}
        {setting.description && (
          <span className="block font-normal text-muted-foreground">{setting.description}</span>
        )}
      </span>
      <Switch
        aria-label={setting.name}
        aria-description={setting.description}
        checked={checked}
        disabled={locked}
        onCheckedChange={(enabled) => void change(setting, enabled ? on.id : off.id)}
      />
    </Label>
  )
}

function AdditionalSetting(props: ChoiceProps) {
  const { setting, locked, change } = props
  const { options, currentValue } = setting
  if (options.length === 2) return <BinarySetting {...props} />
  if (options.length < 3 || !options.some(({ id }) => id === currentValue))
    return (
      <SelectField
        label={setting.name}
        value={currentValue ?? ""}
        menuLabel={setting.name}
        menuDescription={setting.description}
        disabled={locked || !options.length}
        onValueChange={(value) => void change(setting, value)}
      >
        {options.map(({ id, name }) => (
          <SelectOption key={id} value={id}>
            {name}
          </SelectOption>
        ))}
      </SelectField>
    )
  return (
    <ChoiceField
      presentation="auto"
      label={setting.name}
      description={setting.description}
      disabled={locked}
      options={options.map(({ id, name }) => ({ value: id, label: name }))}
      value={currentValue ?? ""}
      onValueChange={(value) => void change(setting, value)}
    />
  )
}

function useSessionSummary(model: Setting | undefined, effort: Setting | undefined) {
  const t = useTranslations("app.assistant")
  if (model && effort)
    return t("modelAndEffort", { model: selectedName(model), effort: selectedName(effort) })
  const primary = model ?? effort
  return primary ? selectedName(primary) : t("sessionOptions")
}

function useSessionChange(locked: boolean) {
  const t = useTranslations("app.assistant")
  const [pending, setPending] = useState(false)
  const [failed, setFailed] = useState(false)
  const failure = failed ? t("errors.request-failed") : null
  const centralized = useReportApplicationError(failure)
  const changing = useRef(false)
  useReportActivity(pending)
  const change = async (setting: Setting, value: string) => {
    if (changing.current || locked || setting.currentValue === value) return
    changing.current = true
    setPending(true)
    setFailed(false)
    try {
      await setting.select(value)
    } catch {
      setFailed(true)
    } finally {
      changing.current = false
      setPending(false)
    }
  }
  return { change, pending, feedback: failure && !centralized ? <Alert>{failure}</Alert> : null }
}

function SessionFields({
  settings,
  locked,
  change,
}: Omit<ChoiceProps, "setting"> & { settings: ReturnType<typeof useSessionSettings> }) {
  const { model, effort, other } = settings
  return (
    <>
      <div
        className={cn(
          "grid divide-y",
          model && effort && "sm:grid-cols-[3fr_2fr] sm:divide-x sm:divide-y-0",
        )}
      >
        {model && <ModelChoices setting={model} locked={locked} change={change} />}
        {effort && <RadioChoices setting={effort} locked={locked} change={change} />}
      </div>
      {other.length > 0 && (
        <div className="grid gap-2 border-t bg-muted/30 p-3">
          {other.map((setting) => (
            <AdditionalSetting
              key={setting.key}
              setting={setting}
              locked={locked}
              change={change}
            />
          ))}
        </div>
      )}
    </>
  )
}

function SessionChoices({
  chat,
  snapshot,
  busy,
}: {
  chat: Session
  snapshot: AssistantSnapshot
  busy: boolean
}) {
  const t = useTranslations("app.assistant")
  const settings = useSessionSettings(chat, snapshot)
  const { model, effort, other } = settings
  const summary = useSessionSummary(model, effort)
  const unavailable = busy || snapshot.status !== "ready"
  const { change, pending, feedback } = useSessionChange(unavailable)
  const locked = unavailable || pending
  if (!model && !effort && !other.length) return null
  return (
    <div className="flex min-w-0 justify-end" aria-busy={pending || undefined}>
      {feedback}
      <Popover>
        <PopoverTrigger asChild>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            disabled={unavailable}
            aria-disabled={pending || undefined}
            onClick={(event) => {
              if (pending) event.preventDefault()
            }}
            className="w-full min-w-0 justify-end"
            aria-label={t("sessionOptions")}
            aria-description={summary}
            title={summary}
          >
            <span className="truncate">{summary}</span>
            <ChevronDown aria-hidden="true" />
          </Button>
        </PopoverTrigger>
        <PopoverContent
          side="top"
          align="end"
          collisionPadding={8}
          aria-label={t("sessionOptions")}
          aria-busy={pending || undefined}
          className="max-h-(--radix-popover-content-available-height) w-xl max-w-[calc(100vw-1rem)] overflow-y-auto overscroll-contain rounded-xl"
        >
          <SessionFields settings={settings} locked={locked} change={change} />
        </PopoverContent>
      </Popover>
    </div>
  )
}

export function NativeSessionControls({
  chat,
  snapshot,
  busy,
}: {
  chat: Session
  snapshot: AssistantSnapshot | null
  busy: boolean
}) {
  if (!snapshot || snapshot.status === "error") return null
  return <SessionChoices key={snapshot.sessionToken} chat={chat} snapshot={snapshot} busy={busy} />
}
