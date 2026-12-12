import { useTranslations } from "@vibeshape/i18n"

/** The button's accessible name retains the operation or result. */
export function ApplyLabel() {
  const t = useTranslations("app.shell.taskPanel")
  return t("apply")
}
