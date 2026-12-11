import "../../../../tests/unit/support/dom"
import { afterEach, expect, it, mock } from "bun:test"
import { cleanup, render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { Switch } from "./switch"

afterEach(cleanup)

it("toggles by keyboard and label with an uncontrolled default", async () => {
  const user = userEvent.setup()
  render(
    <label htmlFor="fast">
      Fast mode
      <Switch id="fast" defaultChecked />
    </label>,
  )
  const toggle = screen.getByRole("switch", { name: "Fast mode" })
  await user.tab()
  await user.keyboard(" ")
  expect(toggle.getAttribute("aria-checked")).toBe("false")
  await user.click(screen.getByText("Fast mode"))
  expect(toggle.getAttribute("aria-checked")).toBe("true")
})

it("waits for controlled changes and ignores input while disabled", async () => {
  const user = userEvent.setup()
  const change = mock(() => {})
  const view = render(<Switch aria-label="Fast mode" checked={false} onCheckedChange={change} />)
  const toggle = screen.getByRole("switch", { name: "Fast mode" })
  await user.click(toggle)
  expect(change).toHaveBeenCalledWith(true)
  expect(toggle.getAttribute("aria-checked")).toBe("false")
  view.rerender(<Switch aria-label="Fast mode" checked disabled onCheckedChange={change} />)
  await user.click(toggle)
  expect(change).toHaveBeenCalledTimes(1)
  expect(toggle.getAttribute("aria-checked")).toBe("true")
})
