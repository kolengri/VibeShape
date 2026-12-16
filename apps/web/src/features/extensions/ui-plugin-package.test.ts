import { describe, expect, it } from "bun:test"
import { createHash } from "node:crypto"
import {
  readUiPluginPackage,
  type UiPluginManifest,
  type UiPluginResult,
} from "./ui-plugin-package"
import { sampleUiPlugin } from "./ui-plugin-sample"

function accepted<T>(result: UiPluginResult<T>) {
  if (!result.ok) throw new Error(result.error)
  return result.value
}
const bytes = (value: unknown) => new TextEncoder().encode(JSON.stringify(value))

describe("declarative UI plugin packages", () => {
  it("validates a useful calculator and pins the original UTF-8 bytes", async () => {
    const original = bytes(sampleUiPlugin)
    const pkg = accepted(await readUiPluginPackage(original))
    expect(pkg.integrity).toBe(createHash("sha256").update(original).digest("hex"))
    expect(pkg.source).toBe(new TextDecoder().decode(original))
    expect(pkg.manifest.commands[0]).toMatchObject({ panelId: "fit" })
    const changed = accepted(await readUiPluginPackage(new TextEncoder().encode(`${pkg.source}\n`)))
    expect(changed.integrity).not.toBe(pkg.integrity)
  })

  it("rejects unsupported executable payloads and authority before installation", async () => {
    const variants = [
      { ...sampleUiPlugin, script: "alert(1)" },
      { ...sampleUiPlugin, html: "<script>parent.localStorage.clear()</script>" },
      { ...sampleUiPlugin, capabilities: ["ui.panel", "model.command"] },
      { ...sampleUiPlugin, profile: "workspace-javascript" },
      { ...sampleUiPlugin, schemaVersion: 2 },
      { ...sampleUiPlugin, commands: [{ id: "read-model", label: "Read", panelId: "missing" }] },
    ]
    for (const variant of variants)
      expect(await readUiPluginPackage(bytes(variant))).toEqual({
        ok: false,
        error: "invalid-package",
      })
  })

  it("rejects duplicate IDs, invalid numeric bounds, and unresolved formula inputs", async () => {
    const panel = sampleUiPlugin.panels[0]
    if (!panel) throw new Error("Missing sample panel")
    const field = panel.inputs[0]
    if (!field) throw new Error("Missing sample field")
    for (const invalid of [
      { ...panel, inputs: [field, field] },
      { ...panel, inputs: [{ ...field, default: 10001 }] },
      { ...panel, inputs: [{ ...field, step: 0 }] },
      {
        ...panel,
        outputs: [
          {
            id: "result",
            label: "Result",
            unit: "mm",
            constant: 0,
            terms: [{ inputId: "missing", coefficient: 1 }],
          },
        ],
      },
    ])
      expect(await readUiPluginPackage(bytes({ ...sampleUiPlugin, panels: [invalid] }))).toEqual({
        ok: false,
        error: "invalid-package",
      })
  })

  it("rejects malformed, oversized, non-UTF-8, and prototype-bearing packages", async () => {
    expect(await readUiPluginPackage(new Uint8Array(65537))).toEqual({
      ok: false,
      error: "package-too-large",
    })
    expect(await readUiPluginPackage(new Uint8Array([255]))).toEqual({
      ok: false,
      error: "invalid-utf8",
    })
    expect(await readUiPluginPackage(new TextEncoder().encode("{"))).toEqual({
      ok: false,
      error: "invalid-package",
    })
    const source = JSON.stringify(sampleUiPlugin).replace("{", '{"__proto__":{"polluted":true},')
    expect(await readUiPluginPackage(new TextEncoder().encode(source))).toEqual({
      ok: false,
      error: "invalid-package",
    })
    expect(Object.prototype).not.toHaveProperty("polluted")
  })
})

describe("design recipe plugins", () => {
  const command = { id: "make", label: "Make", source: "  export default {};\n" }
  const recipe: UiPluginManifest = {
    schemaVersion: 1,
    profile: "design-recipe",
    id: "org.example.test",
    name: "Test",
    version: "1.0.0",
    description: "",
    license: "MIT",
    capabilities: ["ui.command", "recipe.preview"],
    commands: [command, { ...command, id: "next", label: "Next" }],
  }

  it("preserves each command's reviewed source and rejects mixed profiles or ambiguous commands", async () => {
    const pkg = accepted(await readUiPluginPackage(bytes(recipe)))
    expect(pkg.manifest).toEqual(recipe)
    for (const invalid of [
      { capabilities: ["ui.command", "ui.panel"] },
      { capabilities: ["recipe.preview", "recipe.preview"] },
      { capabilities: ["ui.command", "model.command"] },
      { panels: [] },
      { commands: [] },
      { commands: [command, command] },
      { commands: [{ ...command, source: "  " }] },
      { commands: [{ ...command, panelId: "fit" }] },
      { commands: Array.from({ length: 5 }, (_, i) => ({ ...command, id: `cmd${i}` })) },
    ])
      expect(await readUiPluginPackage(bytes({ ...recipe, ...invalid }))).toEqual({
        ok: false,
        error: "invalid-package",
      })
  })
})
