import { useTranslations } from "@vibeshape/i18n"
import { Alert } from "@vibeshape/ui/components/alert"
import { Form, useAppForm } from "@vibeshape/ui/integrations/tanstack-form"
import { useState } from "react"
import { recipePluginSchema, UI_PLUGIN_FILE_BYTES } from "./ui-plugin-package"
import { downloadPlugin } from "./ui-plugin-sample"

export function RecipePluginExport({ source, disabled }: { source: string; disabled: boolean }) {
  const t = useTranslations("app.extensions")
  const [error, setError] = useState<string | null>(null)
  const form = useAppForm({
    defaultValues: { name: "", id: "", version: "1.0.0", license: "All rights reserved" },
    onSubmit: ({ value }) => {
      if (disabled) return
      if (source.length > UI_PLUGIN_FILE_BYTES) {
        setError(t("errors.packageTooLarge"))
        return
      }
      const result = recipePluginSchema.safeParse({
        ...value,
        schemaVersion: 1,
        profile: "design-recipe",
        description: "",
        capabilities: ["ui.command", "recipe.preview"],
        commands: [{ id: "create", label: value.name, source }],
      })
      if (!result.success) {
        setError(t("invalidMetadata"))
        return
      }
      const json = JSON.stringify(result.data, null, 2)
      if (new TextEncoder().encode(json).length > UI_PLUGIN_FILE_BYTES) {
        setError(t("errors.packageTooLarge"))
        return
      }
      setError(null)
      downloadPlugin(`${result.data.id}-${result.data.version}`, json)
    },
  })
  return (
    <details className="rounded-md border p-2 text-sm">
      <summary className="cursor-pointer font-medium">{t("packageScript")}</summary>
      <p className="my-2 text-xs text-muted-foreground">{t("packageHelp")}</p>
      <Form
        form={form}
        aria-label={t("packageScript")}
        className="grid gap-2 sm:grid-cols-2"
        onChange={() => setError(null)}
      >
        {(["name", "id", "version", "license"] as const).map((name) => (
          <form.AppField key={name} name={name}>
            {(field) => (
              <field.TextField label={t(`metadata.${name}`)} required disabled={disabled} />
            )}
          </form.AppField>
        ))}
        {error && (
          <Alert role="alert" className="col-span-full">
            {error}
          </Alert>
        )}
        <form.SubmitButton disabled={disabled || !source.trim()}>
          {t("downloadPlugin")}
        </form.SubmitButton>
      </Form>
    </details>
  )
}
