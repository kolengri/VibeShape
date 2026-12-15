import {
  type AssistantBridge,
  type ProjectNameContext,
  projectNamePrompt,
  suggestedNameSchema,
} from "@vibeshape/automation-api/assistant"
import type { DocumentSnapshot } from "@vibeshape/domain/document"
import type { DocumentAuthoritySnapshot } from "@vibeshape/domain/document-v2"
import { getBrowserLocaleCandidates, useTranslations } from "@vibeshape/i18n"
import { Alert } from "@vibeshape/ui/components/alert"
import { Button } from "@vibeshape/ui/components/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@vibeshape/ui/components/dialog"
import { AssistantIcon, Settings } from "@vibeshape/ui/components/icons"
import { type ReactNode, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react"
import { getDesktopHost } from "../desktop/desktop-host"
import { getProjectRuntime } from "../document/document-controller"
import { useApiAssistantSettings } from "./api-assistant-provider"
import { requestApiCompletion } from "./api-chat-completions"
import { ApiConfigurationForm } from "./api-configuration-form"
import { ApiAssistantError } from "./api-errors"
import { getNativeAssistant } from "./native-assistant-bridge"
import { getNativeProjectChatController } from "./native-project-chat-registry"

type Project = {
  snapshot: DocumentSnapshot
  authority?: DocumentAuthoritySnapshot | null | undefined
}

function nameContext({ snapshot, authority }: Project): ProjectNameContext {
  const language =
    getDesktopHost()?.systemLanguage ||
    getBrowserLocaleCandidates()[0] ||
    Intl.DateTimeFormat().resolvedOptions().locale
  return {
    language,
    parts:
      authority && "parts" in authority
        ? authority.parts.slice(0, 8).map((part) => part.name.slice(0, 64))
        : [],
    features: snapshot.features.slice(0, 12).map((feature) => ({
      type: feature.type.typeId.slice(-64),
      label: feature.label?.slice(0, 64),
    })),
    sketches: snapshot.sketches.slice(0, 8).map((sketch) => sketch.label.slice(0, 64)),
    variables: snapshot.variables.slice(0, 8).map((variable) => variable.name.slice(0, 64)),
  }
}

type Props = Project & { draft: string; onSuggest: (name: string) => void }
type Connector = {
  label: string
  request: (context: ProjectNameContext, signal: AbortSignal) => Promise<string>
}

export function ProjectNameSuggestion(props: Props) {
  const bridge = getNativeAssistant()
  return bridge ? <ConnectedSuggestion {...props} bridge={bridge} /> : <Suggestion {...props} />
}

function ConnectedSuggestion({ bridge, ...props }: Props & { bridge: AssistantBridge }) {
  const agent = useTranslations("app.assistant.agents")
  const projectId = props.snapshot.id
  const chat = getNativeProjectChatController(bridge, projectId)
  const state = useSyncExternalStore(chat.subscribe, chat.getSnapshot)
  const { snapshot, agentId } = state
  const suggest = bridge.suggestProjectName
  if (!agentId || agentId === "choose") return <Suggestion {...props} />
  if (!suggest || snapshot?.status !== "ready" || !state.projectAccessReady || state.controlBusy)
    return null
  if (!snapshot.modes.some((mode) => mode.id === "read-only")) return <Suggestion {...props} />
  const { sessionToken } = snapshot

  const request = async (context: ProjectNameContext, signal: AbortSignal) => {
    const scope = { projectId, sessionToken, requestId: crypto.randomUUID() }
    const cancel = () => {
      void bridge.cancelProjectName?.(scope).catch(() => {})
    }
    signal.addEventListener("abort", cancel, { once: true })
    try {
      const result = await suggest({ ...scope, context })
      if (
        !result.ok ||
        !result.suggestedName ||
        result.value.sessionToken !== sessionToken ||
        result.value.projectId !== projectId
      )
        throw new Error("Missing project name from the connected agent.")
      return result.suggestedName
    } finally {
      signal.removeEventListener("abort", cancel)
    }
  }

  return <Suggestion key={sessionToken} {...props} connector={{ label: agent(agentId), request }} />
}

function useNamingEligibility(projectId: DocumentSnapshot["id"]) {
  const [eligible, setEligible] = useState(false)
  const lifetime = useRef<AbortController | null>(null)
  useLayoutEffect(() => {
    const owner = new AbortController()
    lifetime.current = owner
    const runtime = getProjectRuntime(projectId)
    void runtime?.canSuggestProjectName(owner.signal).then(
      (available) => {
        if (!owner.signal.aborted) setEligible(available)
      },
      () => {},
    )
    return () => owner.abort()
  }, [projectId])

  async function stillEligible(signal: AbortSignal) {
    const current = await getProjectRuntime(projectId)?.canSuggestProjectName(signal)
    if (signal.aborted) return false
    if (!current) setEligible(false)
    return current
  }

  return { eligible, lifetime, stillEligible }
}

function Suggestion({
  snapshot,
  authority,
  draft,
  onSuggest,
  connector,
}: Props & { connector?: Connector }) {
  const t = useTranslations("app.projectRename")
  const apiError = useTranslations("app.assistant.api.errors")
  const [generating, setGenerating] = useState(false)
  const { configuration } = useApiAssistantSettings()
  const [error, setError] = useState("")
  const { eligible, lifetime, stillEligible } = useNamingEligibility(snapshot.id)
  if (!eligible) return null

  const request = connector?.request ?? requestApiName
  const again = draft !== snapshot.name

  async function generate() {
    const signal = lifetime.current?.signal
    if (!signal || signal.aborted) return
    setGenerating(true)
    setError("")
    try {
      if (!(await stillEligible(signal))) return
      const context = nameContext({ snapshot, authority })
      const title = await request(context, signal)
      if (!(await stillEligible(signal))) return
      acceptTitle(title)
    } catch (reason) {
      if (!signal.aborted)
        setError(reason instanceof ApiAssistantError ? apiError(reason.code) : t("suggestFailed"))
    } finally {
      setGenerating(false)
    }
  }

  function acceptTitle(title: string) {
    const name = suggestedNameSchema.refine((value) => value !== snapshot.name).parse(title)
    if (name === draft) setError(t("sameSuggestion"))
    else onSuggest(name)
  }

  async function requestApiName(context: ProjectNameContext, signal: AbortSignal) {
    const reply = await requestApiCompletion({
      configuration,
      messages: [{ role: "user", content: projectNamePrompt(context) }],
      signal,
      textOnly: true,
      onText: () => {},
    })
    return reply.content
  }

  const errorMessage = error && <Alert className="w-full">{error}</Alert>
  const button = <SuggestButton agent={connector?.label} again={again} generate={generate} />
  return (
    <>
      {errorMessage}
      {connector ? (
        <div className="mr-auto">{button}</div>
      ) : (
        <ApiNamingActions generating={generating}>{button}</ApiNamingActions>
      )}
    </>
  )
}

function ApiNamingActions({ children, generating }: { children: ReactNode; generating: boolean }) {
  const t = useTranslations("app.projectRename")
  const { configuration } = useApiAssistantSettings()
  const configured = Boolean(configuration.model && configuration.endpoint)
  return (
    <>
      {configured && (
        <p className="w-full wrap-anywhere text-xs text-muted-foreground">
          {t("recipient", { origin: new URL(configuration.endpoint).origin })}
        </p>
      )}
      <div className="mr-auto flex items-center gap-1">
        {configured && children}
        <NamingSettings configured={configured} disabled={generating} />
      </div>
    </>
  )
}

function SuggestButton({
  agent,
  again,
  generate,
}: {
  agent: string | undefined
  again: boolean
  generate: () => Promise<void>
}) {
  const t = useTranslations("app.projectRename")
  return (
    <Button
      type="button"
      size="xs"
      variant="ghost"
      aria-label={agent || again ? undefined : t("suggest")}
      onClick={generate}
    >
      <AssistantIcon aria-hidden="true" />
      {agent
        ? t(again ? "suggestAgainWith" : "suggestWith", { agent })
        : t(again ? "suggestAgain" : "suggestShort")}
    </Button>
  )
}

function NamingSettings({ configured, disabled }: { configured: boolean; disabled: boolean }) {
  const t = useTranslations("app.projectRename")
  const [settingsOpen, setSettingsOpen] = useState(false)
  return (
    <Dialog open={settingsOpen} onOpenChange={setSettingsOpen}>
      <DialogTrigger asChild>
        <Button
          type="button"
          size={configured ? "icon-xs" : "xs"}
          variant="ghost"
          disabled={disabled}
          aria-label={t(configured ? "modelSettings" : "setupNaming")}
        >
          {configured ? (
            <Settings aria-hidden="true" />
          ) : (
            <>
              <AssistantIcon aria-hidden="true" />
              {t("setupShort")}
            </>
          )}
        </Button>
      </DialogTrigger>
      <DialogContent closeLabel={t("closeSettings")}>
        <DialogHeader>
          <DialogTitle>{t("modelSettings")}</DialogTitle>
          <DialogDescription>{t("modelDescription")}</DialogDescription>
        </DialogHeader>
        <ApiConfigurationForm onConfigured={() => setSettingsOpen(false)} />
      </DialogContent>
    </Dialog>
  )
}
