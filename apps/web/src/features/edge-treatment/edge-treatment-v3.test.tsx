import "../../../../../tests/unit/support/dom"
import { afterEach, expect, it } from "bun:test"
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { createLengthQuantity, featureRecordSchema } from "@vibeshape/domain"
import {
  chamferFeatureParametersV3Schema,
  chamferFeatureTypeV2,
  chamferFeatureTypeV3,
} from "@vibeshape/domain/part-design"
import { I18nProvider } from "@vibeshape/i18n/provider"
import { vi } from "../../../../../tests/unit/support/bun-test"
import { i18n } from "../../i18n"
import {
  candidate,
  copy,
  defaultProps,
  geometry,
  option,
  otherId,
  sourceId,
  treatmentId,
} from "./edge-treatment.test-fixtures"
import { edgeTreatmentCreateTool } from "./edge-treatment-activation"
import { edgeTreatmentCandidates, legacyEdgeReference } from "./edge-treatment-candidates"
import { EdgeTreatmentForm, type EdgeTreatmentFormProps } from "./edge-treatment-form"

afterEach(cleanup)
function setup(overrides: Partial<EdgeTreatmentFormProps> = {}) {
  const onSave = vi.fn(async () => ({ ok: true as const }))
  const props = { ...defaultProps(), onSave, ...overrides }
  const view = render(
    <I18nProvider i18n={i18n} initialLocale="en">
      <EdgeTreatmentForm {...props} />
    </I18nProvider>,
  )
  return { ...view, props, onSave }
}
async function pick(label = "Body A · Edge 1") {
  const summary = screen.getByText("Keyboard choices", { selector: "summary" })
  if (!summary.closest("details")?.open) await userEvent.click(summary)
  await userEvent.click(screen.getByRole("button", { name: label }))
}

it("shows the failed fillet's tested-radius suggestion and keeps Apply disabled", () => {
  const message =
    "Fillet failed at radius 40 mm. Radius 5 mm built a valid single solid; this is not a maximum."
  const { onSave } = setup({
    operation: "fillet",
    previewStatus: "error",
    previewDiagnostic: message,
  })
  expect(screen.getByText(message)).toBeTruthy()
  expect((screen.getByRole("button", { name: copy.submit }) as HTMLButtonElement).disabled).toBe(
    true,
  )
  expect(onSave).not.toHaveBeenCalled()
})
async function mode(value: "two-distances" | "distance-angle" | "equal-distance") {
  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Chamfer mode" }), value)
}
async function chooseSide() {
  await userEvent.click(screen.getByRole("button", { name: "Pick side face for Edge 1" }))
  await pick("Body A · Face 1")
}
function saved(onSave: ReturnType<typeof vi.fn>) {
  return featureRecordSchema.parse(onSave.mock.calls.at(-1)?.[1])
}

it("transfers the primary expression and edge without directional settings or a save", async () => {
  const onSwitchOperation = vi.fn()
  const { onSave } = setup({ onSwitchOperation })
  await pick()
  await mode("two-distances")
  await chooseSide()
  fireEvent.change(screen.getByRole("combobox", { name: "Distance" }), {
    target: { value: "#unfinished +" },
  })
  await userEvent.click(screen.getByRole("button", { name: "Switch to Fillet" }))
  expect(onSave).not.toHaveBeenCalled()
  expect(onSwitchOperation).toHaveBeenCalledWith({
    targetFeatureId: sourceId,
    distance: "#unfinished +",
    scope: "selected",
    references: [expect.objectContaining({ kind: "edge", schemaVersion: 0 })],
    targets: [
      { kind: "edge", edge: expect.objectContaining({ kind: "edge", outputRole: "result" }) },
    ],
  })
})

it("defaults one picked edge to complete-contour propagation for a new chamfer", async () => {
  const { onSave } = setup()
  expect(
    screen.getByRole<HTMLInputElement>("checkbox", { name: "Propagate along tangent edges" })
      .checked,
  ).toBe(true)
  await pick()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave)).toMatchObject({
    type: chamferFeatureTypeV3.type,
    references: [],
    parameters: { tangentPropagation: true, targets: [{ kind: "edge" }] },
  })
  const targets = saved(onSave).parameters.targets
  expect(targets).toHaveLength(1)
})

it("opens a new chamfer without a selection error before anything is picked", async () => {
  setup()
  expect(screen.getByRole("status").textContent).toBe("No targets selected")
  expect(screen.queryByText(copy.missingEdge)).toBeNull()
  const pickEdges = screen.getByRole("button", { name: "Pick edges in viewport" })
  expect(pickEdges.getAttribute("aria-invalid")).toBeNull()
  await pick()
  await userEvent.click(screen.getByRole("button", { name: "Remove Edge 1" }))
  expect(screen.queryByText(copy.missingEdge)).toBeNull()
})

it("retains explicit V3 propagation opt-out for a newly created circular-rim chamfer", async () => {
  const options = [option(sourceId, "result", "Body A", [candidate("edge", 1, true)])]
  const { onSave } = setup({ options, topologyCandidates: geometry(options) })
  await userEvent.click(screen.getByRole("checkbox", { name: "Propagate along tangent edges" }))
  await pick()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave)).toMatchObject({
    type: chamferFeatureTypeV3.type,
    dependencies: [sourceId],
    references: [],
    parameters: {
      tangentPropagation: false,
      targets: [{ kind: "edge", edge: { signature: { geometryClass: "CIRCLE" } } }],
    },
  })
})

it("restores contour propagation when switching back from all edges to selected edges", async () => {
  const { onSave } = setup()
  await userEvent.click(screen.getByRole("radio", { name: "All edges" }))
  await userEvent.click(screen.getByRole("radio", { name: "Selected edges" }))
  expect(
    screen.getByRole<HTMLInputElement>("checkbox", { name: "Propagate along tangent edges" })
      .checked,
  ).toBe(true)
  await pick()
  await userEvent.click(screen.getByRole("checkbox", { name: "Propagate along tangent edges" }))
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave)).toMatchObject({
    type: chamferFeatureTypeV3.type,
    parameters: { tangentPropagation: false },
  })
})

it.each(["propagation", "mode", "measurement"] as const)(
  "preserves explicit propagation opt-out after entering selected scope through %s",
  async (control) => {
    const { onSave } = setup()
    await userEvent.click(screen.getByRole("radio", { name: "All edges" }))
    const propagation = screen.getByRole<HTMLInputElement>("checkbox", {
      name: "Propagate along tangent edges",
    })
    if (control === "propagation") {
      await userEvent.click(propagation)
      await userEvent.click(propagation)
    } else if (control === "mode") {
      await mode("two-distances")
      await mode("equal-distance")
    } else {
      const measurement = screen.getByRole("combobox", { name: "Measurement" })
      await userEvent.selectOptions(measurement, "tangent")
      await userEvent.selectOptions(measurement, "offset")
    }
    expect(propagation.checked).toBe(false)
    await pick()
    await userEvent.click(screen.getByRole("button", { name: copy.submit }))
    expect(saved(onSave)).toMatchObject({
      type: chamferFeatureTypeV3.type,
      references: [],
      parameters: { tangentPropagation: false, targets: [{ kind: "edge" }] },
    })
  },
)

it("authors a closed plane-cylinder rim on a named output with equal-distance Offset and retains unsupported-mode feedback", async () => {
  const rim = candidate("edge", 1, true)
  rim.signature.boundaryCount = 0
  const options = [option(sourceId, "pattern.instance.1", "Body A", [rim])]
  const { onSave } = setup({ options, topologyCandidates: geometry(options) })
  await pick()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave)).toMatchObject({
    type: chamferFeatureTypeV3.type,
    references: [],
    parameters: {
      targetBody: { featureId: sourceId, outputRole: "pattern.instance.1" },
      mode: "equal-distance",
      measurement: "offset",
      targets: [{ kind: "edge", edge: { signature: { geometryClass: "CIRCLE" } } }],
    },
  })
  onSave.mockClear()
  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Measurement" }), "tangent")
  expect(screen.getByText(/other curved supports are unsupported/)).toBeTruthy()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(onSave).not.toHaveBeenCalled()
  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Measurement" }), "offset")
  await mode("two-distances")
  expect(screen.getByText(/other curved supports are unsupported/)).toBeTruthy()
})

it("accepts an open circular corner arc for equal-distance Offset", async () => {
  const rim = candidate("edge", 1, true)
  rim.signature.boundaryCount = 2
  const options = [option(sourceId, "pattern.instance.1", "Body A", [rim])]
  const { onSave } = setup({ options, topologyCandidates: geometry(options) })
  await pick()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave)).toMatchObject({
    type: chamferFeatureTypeV3.type,
    parameters: {
      tangentPropagation: true,
      targets: [
        { kind: "edge", edge: { signature: { geometryClass: "CIRCLE", boundaryCount: 2 } } },
      ],
    },
  })
})

it.each(["invalid-boundary", "conical-support"])(
  "keeps the V3 circular Offset exception bounded for %s",
  async (unsupported) => {
    const rim = candidate("edge", 1, true)
    rim.signature.boundaryCount = unsupported === "invalid-boundary" ? 1 : 0
    if (unsupported === "conical-support")
      rim.signature.adjacentGeometryClasses = ["CONE", "CYLINDRE"]
    const options = [option(sourceId, "pattern.instance.1", "Body A", [rim])]
    const { onSave } = setup({ options, topologyCandidates: geometry(options) })
    await pick()
    expect(screen.getByText(/other curved supports are unsupported/)).toBeTruthy()
    await userEvent.click(screen.getByRole("button", { name: copy.submit }))
    expect(onSave).not.toHaveBeenCalled()
  },
)

function coneCylinderOption(extraEdges: ReturnType<typeof candidate>[] = []) {
  const rim = candidate("edge", 1, true)
  rim.signature.boundaryCount = 0
  rim.signature.adjacentGeometryClasses = ["CONE", "CYLINDRE"]
  return { ...option(sourceId, "result", "Body A", [rim, ...extraEdges]), legacy: true }
}

it.each([0.2, 0.7])(
  "preserves a new selected cone-cylinder chamfer at %s mm with native propagation",
  async (distance) => {
    const options = [coneCylinderOption()]
    const { onSave } = setup({ options, topologyCandidates: geometry(options) })
    await pick()
    fireEvent.change(screen.getByRole("combobox", { name: "Distance" }), {
      target: { value: `${distance} mm` },
    })
    await userEvent.click(screen.getByRole("button", { name: copy.submit }))
    expect(saved(onSave)).toMatchObject({
      type: chamferFeatureTypeV2.type,
      parameters: { distance: { value: distance } },
      references: [
        {
          schemaVersion: 0,
          featureId: sourceId,
          kind: "edge",
          signature: {
            geometryClass: "CIRCLE",
            boundaryCount: 0,
            adjacentGeometryClasses: ["CONE", "CYLINDRE"],
          },
        },
      ],
    })
    expect(saved(onSave).references).toHaveLength(1)
    expect(
      screen.getByRole<HTMLInputElement>("checkbox", { name: "Propagate along tangent edges" })
        .checked,
    ).toBe(true)
  },
)

it("preserves a preselected cone-cylinder rim and re-enters strict V3 on propagation opt-out", async () => {
  const options = [coneCylinderOption()]
  const selected = edgeTreatmentCandidates(options, geometry(options), (kind) => kind)[0]
  const body = options[0]?.body
  if (selected?.reference.schemaVersion !== 1 || !body)
    throw new Error("Missing cone-cylinder preselection.")
  const expected = legacyEdgeReference(selected.reference)
  if (!expected) throw new Error("The cone-cylinder rim requires an exact legacy edge.")
  const { onSave } = setup({
    options,
    topologyCandidates: geometry(options),
    mode: {
      kind: "create",
      createFeatureId: () => treatmentId,
      featureLabel: "Chamfer",
      edgeSelection: { targetBody: body, edges: [selected.reference] },
    },
  })
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave).type).toEqual(chamferFeatureTypeV2.type)
  expect(saved(onSave).references).toEqual([expected])
  onSave.mockClear()
  await userEvent.click(screen.getByRole("checkbox", { name: "Propagate along tangent edges" }))
  expect(screen.getByText(/supports only a plain chamfer/)).toBeTruthy()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(onSave).not.toHaveBeenCalled()
  await userEvent.click(screen.getByRole("checkbox", { name: "Propagate along tangent edges" }))
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave).type).toEqual(chamferFeatureTypeV2.type)
})

it("preserves every edge in a mixed cone-cylinder and planar selection", async () => {
  const options = [coneCylinderOption([candidate("edge", 2)])]
  const { onSave } = setup({ options, topologyCandidates: geometry(options) })
  await pick()
  await pick("Body A · Edge 2")
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave).type).toEqual(chamferFeatureTypeV2.type)
  expect(saved(onSave).references).toEqual(
    edgeTreatmentCandidates(options, geometry(options), (kind) => kind, "edge").map(
      ({ reference }) => {
        const legacy = legacyEdgeReference(reference)
        if (!legacy) throw new Error("The mixed selection requires exact legacy edges.")
        return legacy
      },
    ),
  )
})

it.each([
  ["tangent", /supports only a plain chamfer/],
  ["directional", /supports only a plain chamfer/],
  ["face", /supports only a plain chamfer/],
  ["saved-v3", /other curved supports are unsupported/],
] as const)(
  "does not downgrade explicit %s intent on a cone-cylinder rim",
  async (intent, unsupported) => {
    const options = [coneCylinderOption()]
    const selected = edgeTreatmentCandidates(options, geometry(options), (kind) => kind)[0]
    const body = options[0]?.body
    if (selected?.reference.schemaVersion !== 1 || !body)
      throw new Error("Missing cone-cylinder target.")
    const feature = featureRecordSchema.parse({
      schemaVersion: 0,
      id: treatmentId,
      type: chamferFeatureTypeV3.type,
      label: "Chamfer",
      parameters: {
        targetBody: body,
        mode: "equal-distance",
        distance: createLengthQuantity(0.2),
        measurement: "offset",
        tangentPropagation: true,
        flip: false,
        directionOverrides: [],
        targets: [{ kind: "edge", edge: selected.reference }],
      },
      dependencies: [sourceId],
      references: [],
      suppressed: false,
    })
    const { onSave } = setup({
      options,
      topologyCandidates: geometry(options),
      ...(intent === "saved-v3" ? { mode: { kind: "edit" as const, feature } } : {}),
    })
    if (intent !== "saved-v3") await pick()
    if (intent === "tangent")
      await userEvent.selectOptions(
        screen.getByRole("combobox", { name: "Measurement" }),
        "tangent",
      )
    if (intent === "directional") await mode("two-distances")
    if (intent === "face") {
      await userEvent.click(screen.getByRole("button", { name: "Pick faces in viewport" }))
      await pick("Body A · Face 1")
    }
    expect(screen.getByText(unsupported)).toBeTruthy()
    await userEvent.click(screen.getByRole("button", { name: copy.submit }))
    expect(onSave).not.toHaveBeenCalled()
  },
)

it.each([
  ["countersink rim", ["CONE", "PLANE"], 0],
  ["split cone-cylinder arc", ["CONE", "CYLINDRE"], 2],
  ["spherical rim", ["PLANE", "SPHERE"], 0],
] as const)(
  "keeps a new plain chamfer on a %s on the legacy contour route",
  async (_name, adjacent, boundaryCount) => {
    const rim = candidate("edge", 1, true)
    rim.signature.boundaryCount = boundaryCount
    rim.signature.adjacentGeometryClasses = [...adjacent]
    const options = [{ ...option(sourceId, "result", "Body A", [rim]), legacy: true }]
    const { onSave } = setup({ options, topologyCandidates: geometry(options) })
    await pick()
    expect(screen.queryByText(/supports only a plain chamfer/)).toBeNull()
    const propagation = screen.getByRole("checkbox", { name: "Propagate along tangent edges" })
    await userEvent.click(propagation)
    expect(screen.getByText(/supports only a plain chamfer/)).toBeTruthy()
    await userEvent.click(propagation)
    await userEvent.click(screen.getByRole("button", { name: copy.submit }))
    expect(saved(onSave)).toMatchObject({
      type: chamferFeatureTypeV2.type,
      references: [
        {
          schemaVersion: 0,
          kind: "edge",
          signature: { boundaryCount, adjacentGeometryClasses: [...adjacent] },
        },
      ],
    })
    expect(saved(onSave).references).toHaveLength(1)
  },
)

it.each([false, undefined])(
  "requires verified whole-result compatibility instead of legacy eligibility %s",
  async (legacy) => {
    const { legacy: _verified, ...source } = coneCylinderOption()
    const options = [legacy === undefined ? source : { ...source, legacy }]
    const { onSave } = setup({ options, topologyCandidates: geometry(options) })
    await pick()
    expect(screen.getByText(/other curved supports are unsupported/)).toBeTruthy()
    await userEvent.click(screen.getByRole("button", { name: copy.submit }))
    expect(onSave).not.toHaveBeenCalled()
  },
)

function savedV2Chamfer() {
  const options = [option()]
  const selected = edgeTreatmentCandidates(options, geometry(options), (kind) => kind)[0]
  const reference = selected ? legacyEdgeReference(selected.reference) : null
  if (!reference) throw new Error("Missing legacy fixture reference.")
  const feature = featureRecordSchema.parse({
    schemaVersion: 0,
    id: treatmentId,
    type: chamferFeatureTypeV2.type,
    label: "Chamfer 1",
    parameters: { distance: createLengthQuantity(1) },
    dependencies: [sourceId],
    references: [reference],
    suppressed: false,
  })
  return { options, reference, feature }
}

it.each(["mode", "measurement", "propagation", "scope"] as const)(
  "keeps an edited V2 chamfer on V2 after its %s is changed and restored",
  async (control) => {
    const { options, reference, feature } = savedV2Chamfer()
    const { onSave } = setup({
      options,
      topologyCandidates: geometry(options),
      mode: { kind: "edit", feature },
    })
    if (control === "mode") {
      await mode("two-distances")
      await mode("equal-distance")
    } else if (control === "measurement") {
      const measurement = screen.getByRole("combobox", { name: "Measurement" })
      await userEvent.selectOptions(measurement, "tangent")
      await userEvent.selectOptions(measurement, "offset")
    } else if (control === "propagation") {
      const propagation = screen.getByRole("checkbox", { name: "Propagate along tangent edges" })
      await userEvent.click(propagation)
      await userEvent.click(propagation)
    } else {
      await userEvent.click(screen.getByRole("radio", { name: "All edges" }))
      await userEvent.click(screen.getByRole("radio", { name: "Selected edges" }))
    }
    await userEvent.click(screen.getByRole("button", { name: copy.submit }))
    expect(saved(onSave).type).toEqual(chamferFeatureTypeV2.type)
    expect(saved(onSave).references).toEqual([reference])
  },
)

it.each(["create", "edit"] as const)(
  "restores %s selected-scope intent after a visit to all edges",
  async (kind) => {
    const options = [option()]
    const selected = edgeTreatmentCandidates(options, geometry(options), (name) => name)[0]
    const body = options[0]?.body
    if (selected?.reference.schemaVersion !== 1 || !body) throw new Error("Missing exact target.")
    const feature = featureRecordSchema.parse({
      schemaVersion: 0,
      id: treatmentId,
      type: chamferFeatureTypeV3.type,
      label: "Chamfer",
      parameters: {
        targetBody: body,
        mode: "equal-distance",
        distance: createLengthQuantity(1),
        measurement: "offset",
        tangentPropagation: false,
        flip: false,
        directionOverrides: [],
        targets: [{ kind: "edge", edge: selected.reference }],
      },
      dependencies: [sourceId],
      references: [],
      suppressed: false,
    })
    const { onSave } = setup({
      options,
      topologyCandidates: geometry(options),
      ...(kind === "edit" ? { mode: { kind, feature } } : {}),
    })
    const propagation = screen.getByRole<HTMLInputElement>("checkbox", {
      name: "Propagate along tangent edges",
    })
    if (kind === "create") {
      await pick()
      await userEvent.click(propagation)
    }
    await userEvent.click(screen.getByRole("radio", { name: "All edges" }))
    expect(screen.queryByRole("button", { name: "Remove Edge 1" })).toBeNull()
    await userEvent.click(screen.getByRole("radio", { name: "Selected edges" }))
    expect(propagation.checked).toBe(false)
    expect(screen.getByRole("button", { name: "Remove Edge 1" })).toBeTruthy()
    await userEvent.click(screen.getByRole("button", { name: copy.submit }))
    expect(saved(onSave)).toMatchObject({
      type: chamferFeatureTypeV3.type,
      references: [],
      parameters: { tangentPropagation: false, targets: [{ kind: "edge" }] },
    })
    expect(saved(onSave).parameters.targets).toHaveLength(1)
  },
)

it("promotes an edited V2 edge set into typed V3 targets only after advanced controls are requested", async () => {
  const { options, reference, feature } = savedV2Chamfer()
  const { onSave } = setup({
    options,
    topologyCandidates: geometry(options),
    mode: { kind: "edit", feature },
  })
  expect(screen.getByRole("button", { name: "Remove Edge 1" })).toBeTruthy()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave).type).toEqual(chamferFeatureTypeV2.type)
  expect(saved(onSave).references).toEqual([reference])
  onSave.mockClear()
  await mode("two-distances")
  expect(screen.getByRole("button", { name: "Remove Edge 1" })).toBeTruthy()
  await chooseSide()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave)).toMatchObject({
    id: treatmentId,
    type: chamferFeatureTypeV3.type,
    references: [],
    parameters: { targets: [{ kind: "edge", edge: { schemaVersion: 1, outputRole: "result" } }] },
  })
})

it("uses V3 for a result slot when its producer also has other exact bodies", async () => {
  const options = [
    { ...option(), legacy: false },
    option(sourceId, "pattern.instance.1", "Second output"),
  ]
  const { onSave } = setup({ options, topologyCandidates: geometry(options) })
  expect(screen.getByRole<HTMLInputElement>("radio", { name: "All edges" }).disabled).toBe(true)
  await pick()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave)).toMatchObject({
    type: chamferFeatureTypeV3.type,
    references: [],
    parameters: { targetBody: { featureId: sourceId, outputRole: "result" } },
  })
})

it("requires an explicit side face, then submits actual two-distance V3 intent and edge direction", async () => {
  const { onSave } = setup()
  await pick()
  await mode("two-distances")
  expect(screen.queryByRole("combobox", { name: "Angle" })).toBeNull()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(onSave).not.toHaveBeenCalled()
  expect(
    screen.getAllByText("Pick an explicit side face for each directional edge.").length,
  ).toBeGreaterThan(0)
  await chooseSide()
  fireEvent.change(screen.getByRole("combobox", { name: "Distance" }), {
    target: { value: "2 mm" },
  })
  fireEvent.change(screen.getByRole("combobox", { name: "Second distance" }), {
    target: { value: "3 mm" },
  })
  await userEvent.click(screen.getByRole("checkbox", { name: "Flip direction" }))
  await userEvent.click(screen.getByRole("checkbox", { name: "Reverse Edge 1" }))
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave)).toMatchObject({
    type: chamferFeatureTypeV3.type,
    references: [],
    dependencies: [sourceId],
    parameters: {
      targetBody: { featureId: sourceId, outputRole: "result" },
      mode: "two-distances",
      distance: { value: 2 },
      secondDistance: { value: 3 },
      flip: true,
      measurement: "offset",
      tangentPropagation: true,
      targets: [
        {
          kind: "edge",
          edge: { schemaVersion: 1, outputRole: "result" },
          sideFace: { schemaVersion: 1, kind: "face", outputRole: "result" },
        },
      ],
      directionOverrides: [{ schemaVersion: 1, kind: "edge", outputRole: "result" }],
    },
  })
  expect(saved(onSave).parameters).not.toHaveProperty("angle")
  expect(JSON.stringify(saved(onSave))).not.toContain("candidateId")
  expect(JSON.stringify(saved(onSave))).not.toContain("meshFaceId")
})

it("stores a bounded angle in radians only in distance-angle mode and clears direction in equal mode", async () => {
  const { onSave } = setup()
  await pick()
  await mode("distance-angle")
  await chooseSide()
  expect(screen.queryByRole("combobox", { name: "Second distance" })).toBeNull()
  fireEvent.change(screen.getByRole("combobox", { name: "Angle" }), { target: { value: "90 deg" } })
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(onSave).not.toHaveBeenCalled()
  expect(screen.getByText("Use an angle greater than 0 and less than 90 degrees.")).toBeTruthy()
  fireEvent.change(screen.getByRole("combobox", { name: "Angle" }), { target: { value: "30 deg" } })
  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Measurement" }), "tangent")
  expect(
    screen.getByRole<HTMLInputElement>("checkbox", { name: "Propagate along tangent edges" })
      .checked,
  ).toBe(true)
  await userEvent.click(screen.getByRole("checkbox", { name: "Reverse Edge 1" }))
  await userEvent.click(screen.getByRole("checkbox", { name: "Flip direction" }))
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave).parameters).toMatchObject({
    mode: "distance-angle",
    angle: { dimension: "angle", value: Math.PI / 6 },
    measurement: "tangent",
    tangentPropagation: true,
  })
  expect(saved(onSave).parameters).not.toHaveProperty("secondDistance")
  await mode("equal-distance")
  expect(screen.getByRole<HTMLInputElement>("checkbox", { name: "Flip direction" }).disabled).toBe(
    true,
  )
  expect(screen.getByRole<HTMLInputElement>("checkbox", { name: "Flip direction" }).checked).toBe(
    false,
  )
  expect(screen.queryByRole("checkbox", { name: "Reverse Edge 1" })).toBeNull()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave).parameters).toMatchObject({
    mode: "equal-distance",
    flip: false,
    directionOverrides: [],
  })
  expect(saved(onSave).parameters).not.toHaveProperty("angle")
})

it("persists an exact face target on the named second output with one dependency and no generic references", async () => {
  const options = [
    option(sourceId, "pattern.instance.0", "First output"),
    option(sourceId, "pattern.instance.1", "Second output"),
  ]
  const { onSave } = setup({ options, topologyCandidates: geometry(options) })
  await userEvent.click(screen.getByRole("button", { name: "Pick faces in viewport" }))
  await pick("Second output · Face 1")
  expect(screen.queryByRole("combobox", { name: copy.target })).toBeNull()
  expect(screen.getByText(options[1]?.label ?? "", { exact: true })).toBeTruthy()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave)).toMatchObject({
    type: chamferFeatureTypeV3.type,
    dependencies: [sourceId],
    references: [],
    parameters: {
      targetBody: { featureId: sourceId, outputRole: "pattern.instance.1" },
      targets: [
        {
          kind: "face",
          face: { schemaVersion: 1, kind: "face", outputRole: "pattern.instance.1" },
        },
      ],
    },
  })
})

it("switches bodies from a new graphical edge request and clears incompatible side and override intent", async () => {
  const options = [option(), option(otherId, "result", "Body B")]
  const props = { ...defaultProps(options), onSave: vi.fn(async () => ({ ok: true as const })) }
  const { rerender } = setup(props)
  await pick()
  await mode("two-distances")
  await chooseSide()
  await userEvent.click(screen.getByRole("checkbox", { name: "Reverse Edge 1" }))
  const other = edgeTreatmentCandidates(
    options,
    geometry(options),
    (kind, ordinal) => `${kind} ${ordinal}`,
  ).find((entry) => entry.optionId === otherId && entry.reference.kind === "edge")
  if (!other) throw new Error("Missing second body edge.")
  rerender(
    <I18nProvider i18n={i18n} initialLocale="en">
      <EdgeTreatmentForm
        {...props}
        pickingRequest={{
          sequence: 7,
          featureId: treatmentId,
          optionId: other.optionId,
          reference: other.reference,
          pick: { kind: "edges" },
        }}
      />
    </I18nProvider>,
  )
  await waitFor(() => expect(screen.getByText("Body B", { exact: true })).toBeTruthy())
  expect(screen.getByRole<HTMLInputElement>("checkbox", { name: "Reverse Edge 1" }).checked).toBe(
    false,
  )
  expect(screen.getByRole("button", { name: "Pick side face for Edge 1" }).textContent).toContain(
    "Pick an explicit side face",
  )
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(props.onSave).not.toHaveBeenCalled()
})

it("reports unsupported advanced curved supports while keeping the normal rim path available", async () => {
  const options = [option(sourceId, "result", "Body A", [candidate("edge", 1, true)])]
  const { onSave } = setup({ options, topologyCandidates: geometry(options) })
  await pick()
  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Measurement" }), "tangent")
  expect(screen.getByText(/Advanced Chamfer supports planar face pairs/)).toBeTruthy()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(onSave).not.toHaveBeenCalled()
  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Measurement" }), "offset")
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave).type).toEqual(chamferFeatureTypeV3.type)
})

it("exposes bounded keyboard fallback for missing display curves and cancels active picking with focus restoration", async () => {
  const options = [option()]
  const onCancel = vi.fn(),
    onPickingContextChange = vi.fn()
  const { onSave } = setup({
    options,
    topologyCandidates: geometry(options, false),
    onCancel,
    onPickingContextChange,
  })
  expect(screen.getByText(/1 edge has no viewport display curve/)).toBeTruthy()
  const field = screen.getByRole("button", { name: "Pick edges in viewport" })
  expect(document.activeElement).toBe(field)
  await userEvent.click(field)
  await userEvent.click(field)
  await userEvent.keyboard("{Escape}")
  expect(field.getAttribute("aria-pressed")).toBe("false")
  expect(document.activeElement).toBe(field)
  expect(onCancel).not.toHaveBeenCalled()
  expect(onPickingContextChange).toHaveBeenLastCalledWith(expect.objectContaining({ pick: null }))
  await pick()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave).type).toEqual(chamferFeatureTypeV3.type)
})

it("refuses an ambiguous catalogue candidate visibly and never fabricates its reference", async () => {
  const first = candidate("edge")
  const options = [
    option(sourceId, "result", "Body A", [first, { ...first, candidateId: "edge-copy" }]),
  ]
  const { onSave } = setup({ options, topologyCandidates: geometry(options) })
  await userEvent.click(screen.getByText("Keyboard choices", { selector: "summary" }))
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Body A · Edge 1" }).disabled).toBe(
    true,
  )
  expect(screen.getAllByText(copy.ambiguousEdge).length).toBeGreaterThan(0)
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(onSave).not.toHaveBeenCalled()
})

it("bounds keyboard choices to 32 rows per page while retaining all exact candidates", async () => {
  const options = [
    option(
      sourceId,
      "result",
      "Body A",
      Array.from({ length: 65 }, (_, index) => candidate("edge", index + 1)),
    ),
  ]
  const { onSave } = setup({ options, topologyCandidates: geometry(options, false) })
  await userEvent.click(screen.getByText("Keyboard choices", { selector: "summary" }))
  expect(screen.getAllByRole("button", { name: /^Body A · Edge / })).toHaveLength(32)
  await userEvent.click(screen.getByRole("button", { name: "Next" }))
  expect(screen.getByText("Page 2 of 3")).toBeTruthy()
  expect(screen.getAllByRole("button", { name: /^Body A · Edge / })).toHaveLength(32)
  await userEvent.click(screen.getByRole("button", { name: "Next" }))
  expect(screen.getAllByRole("button", { name: /^Body A · Edge / })).toHaveLength(1)
  await pick("Body A · Edge 65")
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave)).toMatchObject({
    references: [],
    parameters: { targets: [{ kind: "edge", edge: { signature: { centroid: [650, 0, 0] } } }] },
  })
})

it("seeds exact idle edge preselection through activation and rejects a foreign output role", async () => {
  const options = [
    option(sourceId, "pattern.instance.0", "First output"),
    option(sourceId, "pattern.instance.1", "Second output"),
  ]
  const selected = edgeTreatmentCandidates(options, geometry(options), (kind) => kind).find(
    (entry) => entry.optionId === options[1]?.id && entry.reference.kind === "edge",
  )
  const body = options[1]?.body
  if (selected?.reference.schemaVersion !== 1 || !body)
    throw new Error("Missing exact preselection fixture.")
  const tool = edgeTreatmentCreateTool("create-chamfer", null, [], {
    targetBody: body,
    edges: [selected.reference],
  })
  const { onSave } = setup({
    options,
    topologyCandidates: geometry(options),
    mode: {
      kind: "create",
      createFeatureId: () => treatmentId,
      featureLabel: "Chamfer",
      targetFeatureId: tool.targetFeatureId,
      edgeSelection: tool.edgeSelection,
    },
  })
  expect(screen.queryByRole("combobox", { name: copy.target })).toBeNull()
  expect(screen.getByText(options[1]?.label ?? "", { exact: true })).toBeTruthy()
  await userEvent.click(screen.getByRole("button", { name: copy.submit }))
  expect(saved(onSave).parameters).toMatchObject({
    targetBody: body,
    targets: [{ edge: { outputRole: "pattern.instance.1" } }],
  })
  expect(
    edgeTreatmentCreateTool("create-chamfer", null, [{ id: sourceId }], {
      targetBody: body,
      edges: [{ ...selected.reference, outputRole: "pattern.instance.0" }],
    }).edgeSelection,
  ).toBeUndefined()
})

it.each(["fillet", "chamfer"] as const)(
  "keeps a picked thin circular rim distinct from its nearby partner for %s",
  async (operation) => {
    const lower = candidate("edge", 1, true)
    const upper = {
      ...lower,
      candidateId: "upper",
      signature: {
        ...lower.signature,
        centroid: [10, 0, 0.5] as [number, number, number],
        bounds: {
          min: [10, 0, 0.5] as [number, number, number],
          max: [20, 0, 0.5] as [number, number, number],
        },
      },
    }
    const options = [option(sourceId, "result", "Thin cylinder", [lower, upper])]
    const models = geometry(options)
    const picked = edgeTreatmentCandidates(options, models, (kind) => kind, "edge")[1]
    if (!picked) throw new Error("The upper exact rim must be available.")
    const { onSave } = setup({
      operation,
      options,
      topologyCandidates: models,
      pickingRequest: {
        featureId: treatmentId,
        sequence: 1,
        reference: picked.reference,
        optionId: picked.optionId,
      },
    })
    expect(await screen.findByRole("button", { name: "Remove Edge 2" })).toBeTruthy()
    expect(screen.queryByRole("button", { name: "Remove Edge 1" })).toBeNull()
    expect(
      screen.getByText(operation === "chamfer" ? "1 target selected" : "1 targets selected"),
    ).toBeTruthy()
    await userEvent.click(screen.getByRole("button", { name: copy.submit }))
    const feature = saved(onSave)
    const references =
      operation === "chamfer"
        ? chamferFeatureParametersV3Schema
            .parse(feature.parameters)
            .targets.flatMap((target) => (target.kind === "edge" ? [target.edge] : []))
        : feature.references
    expect(references).toHaveLength(1)
    expect(references[0]?.signature).toEqual(upper.signature)
  },
)

it("wraps the side-face prompt inside the row instead of widening the target list", async () => {
  setup()
  await pick()
  await mode("two-distances")
  const button = screen.getByRole("button", { name: "Pick side face for Edge 1" })
  expect(button.textContent).toContain("Pick an explicit side face")
  // jsdom has no layout: assert the flex contract that lets the prompt shrink and wrap.
  const classes = button.className.split(/\s+/)
  expect(classes).toEqual(
    expect.arrayContaining(["min-w-0", "flex-1", "shrink", "whitespace-normal"]),
  )
  expect(classes).not.toContain("shrink-0")
  expect(classes).not.toContain("whitespace-nowrap")
  expect(button.parentElement?.className).toContain("min-w-0")
})
