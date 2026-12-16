import { describe, expect, it } from "bun:test"
import {
  createModuleRegistry,
  documentCoreModule,
  featureCoreModule,
  partDesignModule,
} from "./modules"
import {
  booleanFeatureType,
  boxFeatureType,
  chamferFeatureTypeV3,
  extrusionFeatureTypeV6,
  extrusionFeatureTypeV7,
  extrusionFeatureTypeV8,
} from "./part-design"
import { fdmFeatureType } from "./part-design-fdm"
import { holeFeatureType, holeFeatureTypeV2, holeFeatureTypeV3 } from "./part-design-hole"
import { mirrorFeatureType, mirrorFeatureTypeV2, mirrorFeatureTypeV3 } from "./part-design-mirror"
import { threadFeatureTypeV2 } from "./part-design-thread"

function moduleDescriptor(
  id: string,
  dependencies: string[] = [],
  commandKind = `${id}.command.run`,
) {
  return {
    id,
    version: "1.0.0",
    dependencies,
    commands: [
      {
        kind: commandKind,
        schemaVersion: 1,
        ownerModuleId: id,
        confirmation: "review",
        automation: {
          exposure: "draft",
          readOnly: false,
          destructive: false,
          idempotent: false,
          openWorld: false,
        },
      },
    ],
    queries: [
      {
        kind: `${id}.query.summary`,
        schemaVersion: 1,
        ownerModuleId: id,
        classification: "semantic",
        automation: {
          exposure: "resource",
          pagination: "none",
        },
      },
    ],
  }
}

describe("module registry", () => {
  it("registers the first-party document module and exposes contribution metadata", () => {
    const result = createModuleRegistry([documentCoreModule])

    expect(result.ok).toBe(true)
    if (result.ok) {
      expect(result.registry.getModule("org.vibeshape.core.document")).toEqual(documentCoreModule)
      expect(result.registry.getCommand("org.vibeshape.document.rename")).toMatchObject({
        ownerModuleId: "org.vibeshape.core.document",
        automation: { exposure: "draft", idempotent: false },
      })
      expect(result.registry.getCommand("org.vibeshape.document.set-display-units")).toMatchObject({
        ownerModuleId: "org.vibeshape.core.document",
        automation: { exposure: "draft", destructive: false },
      })
      expect(result.registry.getCommand("org.vibeshape.unknown")).toBeUndefined()
      expect(result.registry.getQuery("org.vibeshape.document.summary")).toMatchObject({
        ownerModuleId: "org.vibeshape.core.document",
        classification: "semantic",
        automation: { exposure: "resource", pagination: "none" },
      })
      expect(result.registry.getQuery("org.vibeshape.variable.list")).toMatchObject({
        ownerModuleId: "org.vibeshape.core.document",
        classification: "semantic",
        automation: { exposure: "resource", pagination: "cursor" },
      })
      expect(result.registry.getQuery("org.vibeshape.model.body-measurements")).toMatchObject({
        ownerModuleId: "org.vibeshape.core.document",
        classification: "derived",
        automation: { exposure: "resource", pagination: "cursor" },
      })
      expect(result.registry.getQuery("org.vibeshape.unknown")).toBeUndefined()
    }
  })

  it("registers feature mutations as a cohesive module over the document kernel", () => {
    const result = createModuleRegistry([featureCoreModule, documentCoreModule])

    expect(result.ok).toBe(true)
    if (result.ok) {
      expect(result.registry.getModule(featureCoreModule.id)).toEqual(featureCoreModule)
      expect(result.registry.getCommand("org.vibeshape.feature.add")).toMatchObject({
        ownerModuleId: featureCoreModule.id,
        confirmation: "review",
        automation: { exposure: "draft", openWorld: true },
      })
      expect(result.registry.getCommand("org.vibeshape.feature.remove")).toMatchObject({
        confirmation: "destructive",
        automation: { exposure: "draft", destructive: true, openWorld: false },
      })
      expect(
        result.registry.getCommand(
          "org.vibeshape.feature.remove-preserving-model-reference-intent",
        ),
      ).toMatchObject({
        confirmation: "destructive",
        automation: { exposure: "draft", destructive: true, openWorld: false },
      })
      expect(result.registry.getCommand("org.vibeshape.feature.set-suppressed")).toMatchObject({
        automation: { exposure: "draft", openWorld: false },
      })
    }
  })

  it("registers first-party feature type descriptors in deterministic identity order", () => {
    const result = createModuleRegistry([partDesignModule, featureCoreModule, documentCoreModule])

    expect(result.ok).toBe(true)
    if (result.ok) {
      expect(result.registry.getModule(partDesignModule.id)).toEqual(partDesignModule)
      expect(result.registry.getFeatureType(boxFeatureType.type)).toEqual(boxFeatureType)
      expect(result.registry.getFeatureType(booleanFeatureType.type)).toEqual(booleanFeatureType)
      expect(result.registry.getFeatureType(fdmFeatureType.type)).toEqual(fdmFeatureType)
      expect(result.registry.getFeatureType(holeFeatureType.type)).toEqual(holeFeatureType)
      expect(result.registry.getFeatureType(holeFeatureTypeV2.type)).toEqual(holeFeatureTypeV2)
      expect(result.registry.getFeatureType(mirrorFeatureType.type)).toEqual(mirrorFeatureType)
      expect(result.registry.getFeatureType(mirrorFeatureTypeV2.type)).toEqual(mirrorFeatureTypeV2)
      expect(result.registry.getFeatureType(mirrorFeatureTypeV3.type)).toEqual(mirrorFeatureTypeV3)
      expect(
        result.registry.featureTypes
          .filter(({ type }) => type.typeId === "org.vibeshape.feature.part-design.mirror")
          .map(({ type }) => type.schemaVersion),
      ).toEqual([1, 2, 3])
      expect(result.registry.getFeatureType(holeFeatureTypeV3.type)).toEqual(holeFeatureTypeV3)
      expect(result.registry.getFeatureType(threadFeatureTypeV2.type)).toEqual(threadFeatureTypeV2)
      expect(result.registry.getFeatureType(extrusionFeatureTypeV6.type)).toEqual(
        extrusionFeatureTypeV6,
      )
      expect(result.registry.getFeatureType(extrusionFeatureTypeV7.type)).toEqual(
        extrusionFeatureTypeV7,
      )
      expect(result.registry.getFeatureType(extrusionFeatureTypeV8.type)).toEqual(
        extrusionFeatureTypeV8,
      )
      expect(result.registry.getFeatureType(chamferFeatureTypeV3.type)).toEqual(
        chamferFeatureTypeV3,
      )
      expect(
        result.registry.featureTypes
          .filter(({ type }) => type.typeId === chamferFeatureTypeV3.type.typeId)
          .map(({ type }) => type.schemaVersion),
      ).toEqual([1, 2, 3])
      expect(result.registry.featureTypes.map(({ type }) => type.typeId)).toEqual([
        "org.vibeshape.feature.part-design.boolean",
        "org.vibeshape.feature.part-design.boolean",
        "org.vibeshape.feature.part-design.boolean",
        "org.vibeshape.feature.part-design.box",
        "org.vibeshape.feature.part-design.chamfer",
        "org.vibeshape.feature.part-design.chamfer",
        "org.vibeshape.feature.part-design.chamfer",
        "org.vibeshape.feature.part-design.coil",
        "org.vibeshape.feature.part-design.compound",
        "org.vibeshape.feature.part-design.compound",
        "org.vibeshape.feature.part-design.cone",
        "org.vibeshape.feature.part-design.cone",
        "org.vibeshape.feature.part-design.connect-mounts",
        "org.vibeshape.feature.part-design.cylinder",
        "org.vibeshape.feature.part-design.draft",
        "org.vibeshape.feature.part-design.extrusion",
        "org.vibeshape.feature.part-design.extrusion",
        "org.vibeshape.feature.part-design.extrusion",
        "org.vibeshape.feature.part-design.extrusion",
        "org.vibeshape.feature.part-design.extrusion",
        "org.vibeshape.feature.part-design.extrusion",
        "org.vibeshape.feature.part-design.extrusion",
        "org.vibeshape.feature.part-design.extrusion",
        "org.vibeshape.feature.part-design.fdm",
        "org.vibeshape.feature.part-design.fillet",
        "org.vibeshape.feature.part-design.fillet",
        "org.vibeshape.feature.part-design.fillet",
        "org.vibeshape.feature.part-design.hole",
        "org.vibeshape.feature.part-design.hole",
        "org.vibeshape.feature.part-design.hole",
        "org.vibeshape.feature.part-design.hole",
        "org.vibeshape.feature.part-design.hole",
        "org.vibeshape.feature.part-design.imported-mesh",
        "org.vibeshape.feature.part-design.imported",
        "org.vibeshape.feature.part-design.loft",
        "org.vibeshape.feature.part-design.loft",
        "org.vibeshape.feature.part-design.loft",
        "org.vibeshape.feature.part-design.mirror",
        "org.vibeshape.feature.part-design.mirror",
        "org.vibeshape.feature.part-design.mirror",
        "org.vibeshape.feature.part-design.pattern",
        "org.vibeshape.feature.part-design.pattern",
        "org.vibeshape.feature.part-design.pattern",
        "org.vibeshape.feature.part-design.placement",
        "org.vibeshape.feature.part-design.press-pull",
        "org.vibeshape.feature.part-design.press-pull",
        "org.vibeshape.feature.part-design.pyramid",
        "org.vibeshape.feature.part-design.revolve",
        "org.vibeshape.feature.part-design.revolve",
        "org.vibeshape.feature.part-design.revolve",
        "org.vibeshape.feature.part-design.revolve",
        "org.vibeshape.feature.part-design.revolve",
        "org.vibeshape.feature.part-design.revolve",
        "org.vibeshape.feature.part-design.revolve",
        "org.vibeshape.feature.part-design.revolve",
        "org.vibeshape.feature.part-design.scale",
        "org.vibeshape.feature.part-design.shell",
        "org.vibeshape.feature.part-design.shell",
        "org.vibeshape.feature.part-design.sphere",
        "org.vibeshape.feature.part-design.split",
        "org.vibeshape.feature.part-design.split",
        "org.vibeshape.feature.part-design.sweep",
        "org.vibeshape.feature.part-design.sweep",
        "org.vibeshape.feature.part-design.thicken",
        "org.vibeshape.feature.part-design.thread",
        "org.vibeshape.feature.part-design.thread",
        "org.vibeshape.feature.part-design.torus",
        "org.vibeshape.feature.part-design.union",
        "org.vibeshape.feature.part-design.union",
      ])
    }
  })

  it("returns contributions in deterministic identifier order", () => {
    const beta = moduleDescriptor("org.example.beta")
    const alpha = moduleDescriptor("org.example.alpha")
    const result = createModuleRegistry([beta, alpha])

    expect(result.ok).toBe(true)
    if (result.ok) {
      expect(result.registry.modules.map((module) => module.id)).toEqual<unknown>([
        "org.example.alpha",
        "org.example.beta",
      ])
      expect(result.registry.commands.map((command) => command.kind)).toEqual([
        "org.example.alpha.command.run",
        "org.example.beta.command.run",
      ])
      expect(result.registry.queries.map((query) => query.kind)).toEqual([
        "org.example.alpha.query.summary",
        "org.example.beta.query.summary",
      ])
    }
  })

  it("rejects invalid and duplicate modules", () => {
    expect(createModuleRegistry([{ id: "invalid" }])).toMatchObject({
      ok: false,
      diagnostic: { code: "invalid-module" },
    })
    expect(createModuleRegistry([documentCoreModule, documentCoreModule])).toMatchObject({
      ok: false,
      diagnostic: { code: "duplicate-module" },
    })
  })

  it("rejects duplicate commands and owner mismatches", () => {
    const alpha = moduleDescriptor("org.example.alpha", [], "org.example.shared.run")
    const beta = moduleDescriptor("org.example.beta", [], "org.example.shared.run")
    const wrongOwner = {
      ...alpha,
      commands: [{ ...alpha.commands[0], ownerModuleId: "org.example.beta" }],
    }

    expect(createModuleRegistry([alpha, beta])).toMatchObject({
      ok: false,
      diagnostic: { code: "duplicate-command" },
    })
    expect(createModuleRegistry([wrongOwner])).toMatchObject({
      ok: false,
      diagnostic: { code: "command-owner-mismatch" },
    })
  })

  it("rejects duplicate queries and owner mismatches", () => {
    const alpha = moduleDescriptor("org.example.alpha")
    const beta = moduleDescriptor("org.example.beta")
    const alphaQuery = alpha.queries[0]
    const betaQuery = beta.queries[0]

    if (!alphaQuery || !betaQuery) {
      throw new Error("Module fixtures must expose query descriptors.")
    }

    const duplicate = {
      ...beta,
      queries: [{ ...betaQuery, kind: alphaQuery.kind }],
    }
    const wrongOwner = {
      ...alpha,
      queries: [{ ...alphaQuery, ownerModuleId: "org.example.beta" }],
    }

    expect(createModuleRegistry([alpha, duplicate])).toMatchObject({
      ok: false,
      diagnostic: { code: "duplicate-query" },
    })
    expect(createModuleRegistry([wrongOwner])).toMatchObject({
      ok: false,
      diagnostic: { code: "query-owner-mismatch" },
    })
  })

  it("rejects duplicate feature types and feature ownership or version drift", () => {
    const duplicate = {
      ...partDesignModule,
      featureTypes: [...partDesignModule.featureTypes, boxFeatureType],
    }
    const wrongOwner = {
      ...partDesignModule,
      featureTypes: [
        {
          ...boxFeatureType,
          type: { ...boxFeatureType.type, moduleId: "org.example.part-design" },
        },
      ],
    }
    const wrongVersion = {
      ...partDesignModule,
      featureTypes: [
        {
          ...boxFeatureType,
          type: { ...boxFeatureType.type, moduleVersion: "0.2.0" },
        },
      ],
    }

    expect(createModuleRegistry([duplicate, featureCoreModule, documentCoreModule])).toMatchObject({
      ok: false,
      diagnostic: { code: "duplicate-feature-type" },
    })
    expect(createModuleRegistry([wrongOwner, featureCoreModule, documentCoreModule])).toMatchObject(
      { ok: false, diagnostic: { code: "feature-type-owner-mismatch" } },
    )
    expect(
      createModuleRegistry([wrongVersion, featureCoreModule, documentCoreModule]),
    ).toMatchObject({ ok: false, diagnostic: { code: "feature-type-version-mismatch" } })
  })

  it("rejects missing dependencies and dependency cycles", () => {
    expect(
      createModuleRegistry([moduleDescriptor("org.example.alpha", ["org.example.beta"])]),
    ).toMatchObject({
      ok: false,
      diagnostic: { code: "missing-module-dependency" },
    })

    const alpha = moduleDescriptor("org.example.alpha", ["org.example.beta"])
    const beta = moduleDescriptor("org.example.beta", ["org.example.alpha"])

    expect(createModuleRegistry([alpha, beta])).toMatchObject({
      ok: false,
      diagnostic: { code: "module-dependency-cycle" },
    })
  })
})
