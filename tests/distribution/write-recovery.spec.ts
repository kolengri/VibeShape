import { join, resolve } from "node:path"
import type { Page } from "@playwright/test"
import { createMcpTestClient } from "../../apps/mcp-server/test/client"
import { createSolids, saved, saveProject } from "../e2e/authored-parts-ui-support"
import { expect, test } from "../e2e/fixtures"

const distribution = resolve(process.env.VIBESHAPE_DISTRIBUTION_ROOT ?? "")
const hideBox = (page: Page) => page.getByRole("button", { name: "Hide part Box 1", exact: true })
const showBox = (page: Page) => page.getByRole("button", { name: "Show part Box 1", exact: true })

async function abortNextSnapshot(page: Page) {
  // Interrupt a real write after both journal and snapshot requests have succeeded.
  await page.evaluate(`(() => {
    const add = IDBObjectStore.prototype.add
    IDBObjectStore.prototype.add = function (...args) {
      const request = add.apply(this, args)
      if (this.name === "snapshotsV1" && this.transaction.db.name === "vibeshape-product-v0") {
        IDBObjectStore.prototype.add = add
        request.addEventListener("success", () => {
          this.transaction.abort()
          globalThis.snapshotWriteInterrupted = true
        })
      }
      return request
    }
  })()`)
}

async function commitVisibility(page: Page) {
  await hideBox(page).click()
  await expect(showBox(page)).toBeVisible()
  await saved(page)
  return (await saveProject(page)).project
}

test("the packaged editor recovers an interrupted commit and rejects an obsolete writer", async ({
  page,
  context,
}, testInfo) => {
  test.setTimeout(120_000)
  const local = await createMcpTestClient(44860 + testInfo.parallelIndex, {
    command: join(distribution, "vibeshape"),
    args: ["mcp"],
    cwd: distribution,
  })
  try {
    await page.goto(local.origin)
    await createSolids(page)
    const original = (await saveProject(page)).project

    await test.step("reload after abort and retry exactly once", async () => {
      await abortNextSnapshot(page)
      await hideBox(page).click()
      await expect(
        page.getByRole("alert").filter({ hasText: "Visibility for Box 1 could not be saved" }),
      ).toBeVisible()
      expect(await page.evaluate("globalThis.snapshotWriteInterrupted")).toBe(true)
      await page.reload()
      await saved(page)
      const restored = (await saveProject(page)).project
      expect(restored.snapshot).toEqual(original.snapshot)
      expect(restored.versionedEvents).toEqual(original.versionedEvents)

      const retry = await commitVisibility(page)
      expect(retry.snapshot.revision).toBe(original.snapshot.revision + 1)
      await page.reload()
      await saved(page)
      await expect(showBox(page)).toBeVisible()
      await page.getByRole("button", { name: "Undo", exact: true }).click()
      await saved(page)
      const undone = (await saveProject(page)).project
      expect(undone.snapshot.parts).toEqual(original.snapshot.parts)
      expect(undone.snapshot.revision).toBe(retry.snapshot.revision + 1)
    })

    await test.step("protect the new owner's revision after lease takeover", async () => {
      const owner = await context.newPage()
      await owner.goto(page.url())
      await saved(owner)
      await expect(hideBox(owner)).toBeDisabled()
      // Advance past the maximum writer lease without waiting for wall time.
      await context.clock.setFixedTime(Date.now() + 61_000)
      await owner.reload()
      await saved(owner)
      await expect(hideBox(owner)).toBeEnabled()
      const current = await commitVisibility(owner)
      await hideBox(page).click()
      await expect(
        page.getByRole("alert").filter({
          hasText: "Visibility for Box 1 was not changed. Open the document with write access",
        }),
      ).toBeVisible()
      await page.close()
      await owner.reload()
      await saved(owner)
      await expect(showBox(owner)).toBeVisible()
      const reopened = (await saveProject(owner)).project
      expect(reopened.snapshot).toEqual(current.snapshot)
      expect(reopened.versionedEvents).toEqual(current.versionedEvents)
      await owner.close()
    })
  } finally {
    await local.close()
  }
})
