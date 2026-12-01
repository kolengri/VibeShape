import { openApplicationMenuItem } from "./application-menu-support"
import { expect, test } from "./fixtures"

test.use({ locale: "de-DE" })

test("generates a localized project name on demand and keeps it after reload", async ({ page }) => {
  let requests = 0
  await page.route("https://api.openai.com/v1/chat/completions", async (route) => {
    requests += 1
    const body = route.request().postDataJSON()
    expect(body.model).toBe("fixture-model")
    expect(body.messages[0].content).toContain("de-DE")
    expect(body.tools).toBeUndefined()
    await route.fulfill({
      json: { choices: [{ message: { content: "Werkstück" }, finish_reason: "stop" }] },
    })
  })

  await page.goto("/")
  await openApplicationMenuItem(page, "Rename project")
  const rename = page.getByRole("dialog", { name: "Rename project", exact: true })
  await rename.getByRole("button", { name: "Set up AI name suggestions" }).click()
  const settings = page.getByRole("dialog", { name: "Naming model", exact: true })
  await settings.getByRole("combobox", { name: "Provider", exact: true }).click()
  await page.getByRole("option", { name: "OpenAI", exact: true }).click()
  await settings.getByRole("textbox", { name: "API model" }).fill("fixture-model")
  await settings.getByRole("textbox", { name: "API model" }).press("Enter")
  await expect(settings).toHaveCount(0)
  await expect(
    rename.getByText("Project labels will be sent to https://api.openai.com."),
  ).toBeVisible()
  expect(requests).toBe(0)
  const name = rename.getByRole("textbox", { name: "Project name" })
  await rename.getByRole("button", { name: "Suggest a name with AI" }).click()
  await expect(name).toHaveValue("Werkstück")
  await name.fill("Mein Werkstück")
  await rename.getByRole("button", { name: "Rename project", exact: true }).click()
  await expect(rename).toHaveCount(0)
  await page.reload()
  await openApplicationMenuItem(page, "Rename project")
  await expect(name).toHaveValue("Mein Werkstück")
  await expect(rename.getByRole("button", { name: "Suggest a name with AI" })).toHaveCount(0)
  expect(requests).toBe(1)
})
