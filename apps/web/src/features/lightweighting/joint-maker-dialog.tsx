import { useTranslations } from "@vibeshape/i18n"
import { Button } from "@vibeshape/ui/components/button"
import { CompactFields } from "@vibeshape/ui/components/field"
import { SelectField, SelectOption } from "@vibeshape/ui/components/select-field"
import { TextField } from "@vibeshape/ui/components/text-field"
import { useContext, useEffect, useRef, useState } from "react"
import type { DocumentControllerState } from "../../document/document-controller"
import { NativeRecipeDialog } from "../design-recipes/native-recipe-dialog"
import {
  initialJoint,
  type JointMakerInput,
  jointMakerRecipe,
  jointMakerSchema,
} from "./joint-maker"
import { jointStudyFields } from "./joint-maker-study"
import {
  availableLightweightingParts,
  lightweightingSource,
  selectedLightweightingPart,
} from "./lightweighting-model"
import { SourcePickingActiveContext } from "./lightweighting-source-selector"
import type { useGenerativeDesignTask } from "./use-generative-design-task"

type GripDraft = { [K in keyof JointMakerInput["fixed"]]: string | number }
type AppliedJoint = { documentId: string; featureId: string; input: JointMakerInput; force: number }

function numeric(value: string | number) {
  return String(value).trim() === "" ? Number.NaN : Number(value)
}

function readGrip(values: GripDraft) {
  return Object.fromEntries(
    Object.entries(values).map(([key, value]) => [key, key === "profile" ? value : numeric(value)]),
  )
}

function GripControls({
  end,
  values,
  onChange,
}: {
  end: "fixed" | "loaded"
  values: GripDraft
  onChange: (next: GripDraft) => void
}) {
  const t = useTranslations("app.jointMaker")
  function field(key: Exclude<keyof GripDraft, "profile">) {
    return (
      <TextField
        key={key}
        type="number"
        step="any"
        label={key === "size" ? t(values.profile === "square" ? "side" : "diameter") : t(key)}
        description={key === "pin" ? t("pinHelp") : undefined}
        value={values[key]}
        onChange={(event) => onChange({ ...values, [key]: event.currentTarget.value })}
      />
    )
  }
  return (
    <fieldset className="grid min-w-0 content-start gap-2">
      <legend className="mb-2 text-sm font-medium">{t(end)}</legend>
      <SelectField
        label={t("profile")}
        value={String(values.profile)}
        onValueChange={(profile) => onChange({ ...values, profile })}
      >
        <SelectOption value="round">{t("round")}</SelectOption>
        <SelectOption value="square">{t("square")}</SelectOption>
      </SelectField>
      {(["size", "clearance", "length", "wall", "pin"] as const).map(field)}
      <details>
        <summary className="cursor-pointer text-xs font-medium">{t("placement")}</summary>
        <div className="mt-2 grid gap-2">
          {(["x", "y", "z", "rx", "ry", "rz"] as const).map(field)}
        </div>
      </details>
    </fieldset>
  )
}

function JointMakerDialog({
  controller,
  close,
  restoreFocus,
  onApplied,
}: {
  controller: DocumentControllerState
  close: () => void
  restoreFocus: () => void
  onApplied: (joint: AppliedJoint) => void
}) {
  const t = useTranslations("app.jointMaker")
  const [fixed, setFixed] = useState<GripDraft>(initialJoint.fixed)
  const [loaded, setLoaded] = useState<GripDraft>(initialJoint.loaded)
  const [other, setOther] = useState({
    width: String(initialJoint.width),
    thickness: String(initialJoint.thickness),
    force: "20",
  })
  const force = numeric(other.force)
  const parsed = jointMakerSchema.safeParse({
    fixed: readGrip(fixed),
    loaded: readGrip(loaded),
    width: numeric(other.width),
    thickness: numeric(other.thickness),
  })
  const input = force > 0 && force <= 1_000_000 ? parsed.data : undefined
  const issue = parsed.error?.issues[0]?.message
  return (
    <CompactFields value={false}>
      <NativeRecipeDialog
        controller={controller}
        onOpenChange={close}
        onCloseAutoFocus={(event) => {
          event.preventDefault()
          restoreFocus()
        }}
        title={t("title")}
        description={t("description")}
        inputKey={JSON.stringify([fixed, loaded, other])}
        create={input ? () => jointMakerRecipe(input) : null}
        onApplied={(documentId, featureId) => {
          if (input) onApplied({ documentId, featureId, input, force })
        }}
      >
        <div className="grid gap-4 sm:grid-cols-2">
          <GripControls end="fixed" values={fixed} onChange={setFixed} />
          <GripControls end="loaded" values={loaded} onChange={setLoaded} />
        </div>
        <div className="grid gap-2 border-t pt-3 sm:grid-cols-2">
          {(["width", "thickness", "force"] as const).map((key) => (
            <TextField
              key={key}
              label={t(key)}
              type="number"
              step="any"
              value={other[key]}
              onChange={(event) => setOther({ ...other, [key]: event.currentTarget.value })}
            />
          ))}
        </div>
        <p className="text-xs text-muted-foreground">{t("setup")}</p>
        {!input && (
          <p role="alert" className="text-sm text-destructive">
            {t(issue === "pin" ? "invalidPin" : issue === "collision" ? "collision" : "invalid")}
          </p>
        )}
      </NativeRecipeDialog>
    </CompactFields>
  )
}

export function JointMaker({
  controller,
  onOpen,
  state,
}: {
  controller: DocumentControllerState
  onOpen: () => void
  state: ReturnType<typeof useGenerativeDesignTask>
}) {
  const t = useTranslations("app.jointMaker")
  const l = useTranslations("app.lightweighting")
  const button = useRef<HTMLButtonElement>(null)
  const [open, setOpen] = useState(false)
  const picking = useContext(SourcePickingActiveContext)
  const [applied, setApplied] = useState<AppliedJoint | null>(null)
  const [notice, setNotice] = useState<{ kind: "manual" | "ready"; featureId: string } | null>(null)
  useEffect(() => {
    if (!applied) return
    setApplied(null)
    if (controller.authoredSnapshot?.id !== applied.documentId) return
    const { featureId, input, force } = applied
    const part = selectedLightweightingPart(availableLightweightingParts(controller), null, {
      featureId,
    })
    const source = part && lightweightingSource(controller, part.part.id)
    const fields =
      source && jointStudyFields(source, input, l("defaultCaseName", { index: 1 }), force)
    if (source) state.choosePart(source.partId)
    if (fields) state.changeFields(fields)
    setNotice({ kind: fields ? "ready" : "manual", featureId })
  }, [applied, controller, l, state])
  return (
    <>
      <Button
        ref={button}
        size="sm"
        variant="outline"
        type="button"
        disabled={state.activity !== "idle" || picking}
        onClick={() => {
          onOpen()
          setOpen(true)
        }}
      >
        {t("title")}
      </Button>
      {notice && (notice.kind === "manual" || state.source?.featureId === notice.featureId) && (
        <p role="status" className="text-xs text-muted-foreground">
          {t(notice.kind)}
        </p>
      )}
      {open && (
        <JointMakerDialog
          controller={controller}
          close={() => setOpen(false)}
          restoreFocus={() => button.current?.focus()}
          onApplied={setApplied}
        />
      )}
    </>
  )
}
