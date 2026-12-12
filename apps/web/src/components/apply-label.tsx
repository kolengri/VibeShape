import { useTranslations } from "@vibeshape/i18n"

/** The button’s accessible name retains the complete operation or result. */
export function ApplyLabel({ editing = false }: { editing?: boolean }) {
  const t = useTranslations("app.shell.taskPanel")
  return t(editing ? "update" : "apply")
}
