import "../../../../../tests/unit/support/dom"

import { afterEach, describe, expect, it, mock } from "bun:test"
import type { SketchEntity, SketchEntityId, SketchRecord } from "@vibeshape/domain"
import type { ViewerSketchPlaneProjection } from "@vibeshape/viewer/three-viewport"
import { vi } from "../../../../../tests/unit/support/bun-test"
import type {
  ActiveSketchSolveResult,
  DocumentControllerState,
} from "../../document/document-controller"

import type { SketchProjection } from "./sketch-projection-store"

const sketchInferenceIndexBuilds = (() => vi.fn())()

class ResizeObserverMock {
  observe() {}
  unobserve() {}
  disconnect() {}
}

vi.stubGlobal("ResizeObserver", ResizeObserverMock)

const originalModule1 = { ...(await import("@vibeshape/domain")) }
mock.module("@vibeshape/domain", () => {
  const domain = originalModule1
  return {
    ...domain,
    createSketchInferenceCandidateQuery: (
      input: Parameters<typeof domain.createSketchInferenceCandidateQuery>[0],
    ) => {
      sketchInferenceIndexBuilds()
      return domain.createSketchInferenceCandidateQuery(input)
    },
  }
})

const { act, cleanup, fireEvent, render, screen, waitFor, within } = await import(
  "@testing-library/react"
)
const { default: userEvent } = await import("@testing-library/user-event")
const {
  appendSketchArc,
  appendSketchCircle,
  appendSketchEllipse,
  appendSketchEllipticalArc,
  appendSketchLine,
  appendSketchRectangle,
  createLengthQuantity,
  createRectangleSketch,
  documentSnapshotSchema,
  featureIdSchema,
  moveSketchPoint,
  sketchConstraintIdSchema,
  sketchEntityIdSchema,
  sketchExternalReferenceIdSchema,
  sketchIdSchema,
  sketchRecordSchema,
  variableIdSchema,
} = await import("@vibeshape/domain")
const { I18nProvider } = await import("@vibeshape/i18n/provider")
const { DOCUMENT_PROTOCOL_VERSION } = await import("@vibeshape/protocol")
const { ActivityProvider, useReportBlockingActivity } = await import(
  "@vibeshape/ui/components/activity"
)
const { TooltipProvider } = await import("@vibeshape/ui/components/tooltip")
const ReactRuntime = await import("react")
const { Suspense, useEffect, useState } = ReactRuntime
const { DocumentDisplayUnitsProvider } = await import("../../document/document-display-units")
const { i18n } = await import("../../i18n")
const { externalSketchContextGeometry } = await import("./external-sketch-points")
const { SketchProjectionProvider, useSketchProjectionStoreApi } = await import(
  "./sketch-projection-store"
)
const { SketchViewport } = await import("./sketch-viewport")

const sketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3201")

function sequentialIdFactory<Value>(parse: (value: string) => Value, group: string) {
  let index = 0
  return () => {
    index += 1
    return parse(`0195b5ac-${group}-7a2c-8c33-${index.toString(16).padStart(12, "0")}`)
  }
}

function sketchEntitiesOfType<Type extends SketchEntity["type"]>(sketch: SketchRecord, type: Type) {
  return sketch.entities.filter(
    (entity): entity is Extract<SketchEntity, { type: Type }> => entity.type === type,
  )
}

function requiredSketchEntity<Type extends SketchEntity["type"]>(
  sketch: SketchRecord,
  type: Type,
  id?: string,
) {
  const entity = sketchEntitiesOfType(sketch, type).find(
    (candidate) => candidate.id === (id ?? candidate.id),
  )
  if (!entity) throw new Error(`The fixture requires a ${type} entity.`)
  return entity
}

const rectangleFixture = createRectangleSketch({
  id: sketchId,
  label: "Sketch 1",
  plane: "xy",
  width: createLengthQuantity(30),
  height: createLengthQuantity(12),
  createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b241"),
  createConstraintId: sequentialIdFactory((value) => sketchConstraintIdSchema.parse(value), "b242"),
})
// The viewport drag fixtures use a freely translatable rectangle.
const sketch: SketchRecord = {
  ...rectangleFixture,
  constraints: rectangleFixture.constraints.filter((c) => c.type !== "fixed"),
}
const pointEntities = sketch.entities.filter((entity) => entity.type === "point")
const controller = {
  status: "ready",
  report: {
    snapshot: { revision: 7, sketches: [sketch] },
    rebuild: { ok: true },
  },
} as unknown as DocumentControllerState

function solveResult(
  pointOverrides: ReadonlyMap<SketchEntityId, Readonly<{ x: number; y: number }>> = new Map(),
): ActiveSketchSolveResult {
  const authoredPointIds = new Set(pointEntities.map(({ id }) => id))
  return {
    ok: true,
    response: {
      protocolVersion: DOCUMENT_PROTOCOL_VERSION,
      requestId: "0195b5ac-b220-7a2c-8c33-67a36a7f32ff",
      documentId: "0195b5ac-b220-7a2c-8c33-67a36a7f32fe",
      revision: 7,
      generation: 1,
      type: "sketchSolved",
      solution: {
        schemaVersion: 0,
        sketchId,
        sourceRevision: 7,
        status: "fully-constrained",
        degreesOfFreedom: 0,
        maximumResidual: 0,
        points: pointEntities
          .map(({ id, x, y }) => ({
            entityId: id,
            ...(pointOverrides.get(id) ?? { x, y }),
          }))
          .concat(
            [...pointOverrides].flatMap(([entityId, point]) =>
              authoredPointIds.has(entityId) ? [] : [{ entityId, ...point }],
            ),
          ),
        circles: [],
        failedConstraintIds: [],
        profileResult: {
          schemaVersion: 0,
          loops: [
            {
              loopIndex: 0,
              parentLoopIndex: null,
              depth: 0,
              signedArea: 360,
              perimeter: 84,
              bounds: { minX: 0, minY: 0, maxX: 30, maxY: 12 },
              sourceEntityIds: sketch.entities
                .filter((entity) => entity.type === "line")
                .map(({ id }) => id),
              segments: sketch.entities
                .filter((entity) => entity.type === "line")
                .map(({ id }) => ({ entityId: id, type: "line" as const, reversed: false })),
            },
          ],
          profiles: [
            {
              profileIndex: 0,
              outerLoopIndex: 0,
              holeLoopIndices: [],
              area: 360,
              perimeter: 84,
              bounds: { minX: 0, minY: 0, maxX: 30, maxY: 12 },
            },
          ],
          diagnostics: [],
        },
        heapCapacityBytes: 1_048_576,
        solverBuild: {
          schemaVersion: 0,
          solver: "SolveSpace",
          solverVersion: "3.2",
          sourceRevision: "27b6a080c8b669421bd4d444650c3b8eddec5687",
          abiVersion: 1,
          moduleSha256: "0".repeat(64),
          wasmSha256: "0".repeat(64),
        },
      },
    },
  }
}

const noOperation = () => undefined

type SketchViewportTestProps = Readonly<{
  blocking?: boolean
  otherBlocking?: boolean
  interactive?: boolean
  overlay?: boolean
  spatial?: boolean
  cameraProjection?: ViewerSketchPlaneProjection
  controller?: React.ComponentProps<typeof SketchViewport>["state"]["controller"]
  draft?: React.ComponentProps<typeof SketchViewport>["state"]["draft"]
  editorTool?: React.ComponentProps<typeof SketchViewport>["state"]["editorTool"]
  externalContextGeometry?: React.ComponentProps<
    typeof SketchViewport
  >["state"]["externalContextGeometry"]
  externalModelCandidates?: React.ComponentProps<
    typeof SketchViewport
  >["state"]["externalModelCandidates"]
  externalPointCandidates?: React.ComponentProps<
    typeof SketchViewport
  >["state"]["externalPointCandidates"]
  originPlaneVisibility?: React.ComponentProps<
    typeof SketchViewport
  >["state"]["originPlaneVisibility"]
  pierceCandidateCount?: React.ComponentProps<
    typeof SketchViewport
  >["state"]["pierceCandidateCount"]
  onDraftChange?: React.ComponentProps<typeof SketchViewport>["actions"]["onDraftChange"]
  onDisplayChange?: React.ComponentProps<typeof SketchViewport>["actions"]["onDisplayChange"]
  onEditorToolChange?: React.ComponentProps<typeof SketchViewport>["actions"]["onEditorToolChange"]
  onConstraintSelectionChange?: React.ComponentProps<
    typeof SketchViewport
  >["actions"]["onConstraintSelectionChange"]
  onProfileSelect?: React.ComponentProps<typeof SketchViewport>["actions"]["onProfileSelect"]
  onProfilesChange?: React.ComponentProps<typeof SketchViewport>["actions"]["onProfilesChange"]
  onReferenceDimensionLabelsChange?: React.ComponentProps<
    typeof SketchViewport
  >["actions"]["onReferenceDimensionLabelsChange"]
  onSelectionChange?: React.ComponentProps<typeof SketchViewport>["actions"]["onSelectionChange"]
  selectedConstraintId?: React.ComponentProps<
    typeof SketchViewport
  >["state"]["selectedConstraintId"]
  selectedEntityIds?: React.ComponentProps<typeof SketchViewport>["state"]["selectedEntityIds"]
  sketch: React.ComponentProps<typeof SketchViewport>["state"]["sketch"]
  solveSketch: NonNullable<React.ComponentProps<typeof SketchViewport>["solveSketch"]>
  displayUnits?: React.ComponentProps<typeof DocumentDisplayUnitsProvider>["displayUnits"]
  onProjectionChange?: (projection: SketchProjection | null) => void
  projectionFrame?: React.ComponentProps<typeof SketchViewport>["state"]["projectionFrame"]
  repairReferenceId?: React.ComponentProps<typeof SketchViewport>["state"]["repairReferenceId"]
}>

function valueOr<Value>(value: Value | undefined, fallback: Value): Value {
  return value === undefined ? fallback : value
}

function viewportState(props: SketchViewportTestProps) {
  return {
    construction: false,
    controller: valueOr(props.controller, controller),
    draft: valueOr(props.draft, null),
    editorTool: valueOr(props.editorTool, "select"),
    externalContextGeometry: valueOr(
      props.externalContextGeometry,
      valueOr(props.externalPointCandidates, []),
    ),
    externalModelCandidates: valueOr(props.externalModelCandidates, []),
    externalPointCandidates: valueOr(props.externalPointCandidates, []),
    originPlaneVisibility: valueOr(props.originPlaneVisibility, { xy: true, xz: true, yz: true }),
    pierceCandidateCount: valueOr(props.pierceCandidateCount, 0),
    repairReferenceId: valueOr(props.repairReferenceId, null),
    selectedConstraintId: valueOr(props.selectedConstraintId, null),
    selectedEntityIds: valueOr(props.selectedEntityIds, []),
    selectedProfile: null,
    sketch: props.sketch,
    supportFeatures: valueOr(props.controller?.report?.snapshot.features, []),
    projectionFrame: valueOr(props.projectionFrame, null),
  } satisfies React.ComponentProps<typeof SketchViewport>["state"]
}

function ProjectionProbe({
  cameraProjection,
  onChange,
}: Readonly<{
  cameraProjection?: ViewerSketchPlaneProjection
  onChange?: (projection: SketchProjection | null) => void
}>) {
  const store = useSketchProjectionStoreApi()
  useEffect(() => {
    if (cameraProjection) store?.getState().publishCameraProjection(cameraProjection)
  }, [cameraProjection, store])
  useEffect(() => {
    if (!store || !onChange) return
    onChange(store.getState().projection)
    return store.subscribe((state) => onChange(state.projection))
  }, [onChange, store])
  return null
}

function viewportActions(props: SketchViewportTestProps) {
  return {
    onDisplayChange: valueOr(props.onDisplayChange, noOperation),
    onDraftChange: valueOr(props.onDraftChange, noOperation),
    onEditorToolChange: valueOr(props.onEditorToolChange, noOperation),
    onConstraintSelectionChange: valueOr(props.onConstraintSelectionChange, noOperation),
    onFailedConstraintsChange: noOperation,
    onProfileSelect: valueOr(props.onProfileSelect, noOperation),
    onProfilesChange: valueOr(props.onProfilesChange, noOperation),
    onReferenceDimensionLabelsChange: valueOr(props.onReferenceDimensionLabelsChange, noOperation),
    onRedo: noOperation,
    onSelectionChange: valueOr(props.onSelectionChange, noOperation),
    onUndo: noOperation,
  } satisfies React.ComponentProps<typeof SketchViewport>["actions"]
}

function BlockingOwner({ active }: { active: boolean }) {
  useReportBlockingActivity(active, "Working")
  return null
}

function viewportElement(props: SketchViewportTestProps) {
  return (
    <ActivityProvider>
      <BlockingOwner active={props.blocking ?? false} />
      <BlockingOwner active={props.otherBlocking ?? false} />
      <SketchProjectionProvider>
        <ProjectionProbe
          {...(props.cameraProjection ? { cameraProjection: props.cameraProjection } : {})}
          {...(props.onProjectionChange ? { onChange: props.onProjectionChange } : {})}
        />
        <I18nProvider i18n={i18n} initialLocale="en">
          <DocumentDisplayUnitsProvider
            displayUnits={props.displayUnits ?? { length: "mm", angle: "deg" }}
          >
            <TooltipProvider delayDuration={0}>
              <SketchViewport
                {...(props.interactive === undefined ? {} : { interactive: props.interactive })}
                {...(props.overlay === undefined ? {} : { overlay: props.overlay })}
                {...(props.spatial === undefined ? {} : { spatial: props.spatial })}
                solveSketch={props.solveSketch}
                state={viewportState(props)}
                actions={viewportActions(props)}
              />
            </TooltipProvider>
          </DocumentDisplayUnitsProvider>
        </I18nProvider>
      </SketchProjectionProvider>
    </ActivityProvider>
  )
}

function renderViewport(props: SketchViewportTestProps) {
  return render(viewportElement(props))
}

async function openCreationPrecisionEditor() {
  expect(screen.queryByRole("form", { name: "Exact geometry value" })).toBeNull()
  const trigger = await screen.findByRole("button", { name: /^Set exact / })
  fireEvent.click(trigger)
  return screen.findByRole("combobox", { name: "Exact geometry expression" })
}

function lineSketchFixture(
  group: string,
  segments: readonly Readonly<{ end: { x: number; y: number }; start: { x: number; y: number } }>[],
) {
  const createEntityId = sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), group)
  let result: SketchRecord = { ...sketch, constraints: [], entities: [] }
  for (const segment of segments) {
    result = appendSketchLine(result, {
      construction: false,
      createEntityId,
      end: { kind: "new", point: segment.end },
      start: { kind: "new", point: segment.start },
    }).sketch
  }
  return result
}

function denseRectangleSketchFixture(rectangleCount = 24) {
  const createEntityId = sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b261")
  const createConstraintId = sequentialIdFactory(
    (value) => sketchConstraintIdSchema.parse(value),
    "b262",
  )
  let result = sketch
  for (let index = 0; index < rectangleCount; index += 1) {
    const column = index % 6
    const row = Math.floor(index / 6)
    result = appendSketchRectangle(result, {
      createConstraintId,
      createEntityId,
      firstCorner: { x: 40 + column * 12, y: row * 10 },
      oppositeCorner: { x: 48 + column * 12, y: 6 + row * 10 },
    }).sketch
  }
  return result
}

function mockDrawingRectangle(drawing: HTMLElement) {
  vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
    left: 0,
    top: 0,
    width: 800,
    height: 600,
    right: 800,
    bottom: 600,
    x: 0,
    y: 0,
    toJSON: () => ({}),
  })
}

function clientPointForSketch(drawing: HTMLElement, point: Readonly<{ x: number; y: number }>) {
  const [minX, svgMinY, width, height] = (drawing.getAttribute("viewBox") ?? "")
    .split(" ")
    .map(Number)
  if (
    minX === undefined ||
    svgMinY === undefined ||
    width === undefined ||
    height === undefined ||
    ![minX, svgMinY, width, height].every(Number.isFinite)
  ) {
    throw new Error("The sketch drawing requires a finite viewBox.")
  }
  const maximumY = -svgMinY
  return {
    clientX: ((point.x - minX) / width) * 800,
    clientY: ((maximumY - point.y) / height) * 600,
  }
}

function StatefulSketchViewport(
  props: Omit<SketchViewportTestProps, "draft" | "sketch"> & {
    onDraftChange?: NonNullable<SketchViewportTestProps["onDraftChange"]>
  },
) {
  const [draft, setDraft] = useState(sketch)
  return viewportElement({
    ...props,
    draft,
    sketch,
    onDraftChange: (nextDraft, mode) => {
      setDraft(nextDraft)
      props.onDraftChange?.(nextDraft, mode)
    },
  })
}

function coplanarModelCircleCandidate(featureIdValue: string) {
  const featureId = featureIdSchema.parse(featureIdValue)
  return {
    candidateId: "coplanar-circular-edge",
    coplanar: true,
    featureId,
    kind: "model-curve" as const,
    label: "Cylinder 1 · Circular edge 1",
    passiveEligible: true,
    points: [
      { world: [5, 0, 0] as const, x: 5, y: 0 },
      { world: [0, 5, 0] as const, x: 0, y: 5 },
      { world: [-5, 0, 0] as const, x: -5, y: 0 },
      { world: [0, -5, 0] as const, x: 0, y: -5 },
      { world: [5, 0, 0] as const, x: 5, y: 0 },
    ],
    projectedGeometry: { points: [{ x: 0, y: 0 }], radius: 5, type: "circle" as const },
    projectedType: "circle" as const,
    reference: {
      schemaVersion: 0 as const,
      featureId,
      kind: "edge" as const,
      semanticRole: "primitive.cylinder.edge.start",
      signature: {
        kind: "edge" as const,
        geometryClass: "CIRCLE" as const,
        measure: Math.PI * 10,
        centroid: [0, 0, 0] as [number, number, number],
        bounds: {
          min: [-5, -5, 0] as [number, number, number],
          max: [5, 5, 0] as [number, number, number],
        },
        boundaryCount: 0,
        adjacentGeometryClasses: ["CYLINDRE", "PLANE"],
      },
    },
    sourceType: "circle" as const,
  }
}

function renderModelCurveCenterWakeup(
  editorTool: "line" | "point",
  featureIdValue: string,
  sketchIdValue: string,
) {
  const target: SketchRecord = {
    ...sketch,
    id: sketchIdSchema.parse(sketchIdValue),
    entities: [],
    constraints: [],
    externalReferences: [],
  }
  const candidate = coplanarModelCircleCandidate(featureIdValue)
  const onDraftChange = vi.fn()
  renderViewport({
    draft: target,
    editorTool,
    externalModelCandidates: [candidate],
    onDraftChange,
    sketch: target,
    solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
  })
  const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
  mockDrawingRectangle(drawing)
  return { candidate, drawing, onDraftChange }
}

function expectModelCurveCenterRelation(
  updated: SketchRecord,
  candidate: ReturnType<typeof coplanarModelCircleCandidate>,
  localPointId: SketchEntityId,
) {
  const reference = updated.externalReferences?.find(({ kind }) => kind === "model-curve")
  expect(reference).toMatchObject({ kind: "model-curve", reference: candidate.reference })
  if (reference?.kind !== "model-curve") {
    throw new Error("Model-curve center inference must persist one stable curve reference.")
  }
  expect(updated.constraints).toContainEqual(
    expect.objectContaining({
      type: "coincident",
      firstPointId: localPointId,
      secondPointId: reference.projectedPointIds[0],
    }),
  )
  expect(updated.constraints).not.toContainEqual(
    expect.objectContaining({ type: "point-on-curve" }),
  )
}

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.restoreAllMocks()
})

describe("SketchViewport", () => {
  it.each(["distance", "radius"] as const)(
    "cancels an active %s annotation drag when overlapping blockers begin",
    (kind) => {
      vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
        left: 0,
        top: 0,
        width: 800,
        height: 600,
        right: 800,
        bottom: 600,
        x: 0,
        y: 0,
        toJSON: () => ({}),
      })
      const fixture = lineSketchFixture("b395", [{ start: { x: 0, y: 0 }, end: { x: 30, y: 0 } }])
      const line = requiredSketchEntity(fixture, "line")
      const withCircle = appendSketchCircle(fixture, {
        center: { kind: "new", point: { x: 5, y: 4 } },
        perimeterPoint: { x: 15, y: 4 },
        construction: false,
        createEntityId: sequentialIdFactory(sketchEntityIdSchema.parse, "b396"),
      }).sketch
      const circle = requiredSketchEntity(withCircle, "circle")
      const target = sketchRecordSchema.parse({
        ...withCircle,
        constraints: [
          {
            schemaVersion: 0,
            id: sketchConstraintIdSchema.parse("0195b5ac-b397-7a2c-8c33-000000000001"),
            ...(kind === "distance"
              ? {
                  type: kind,
                  firstPointId: line.startPointId,
                  secondPointId: line.endPointId,
                  value: createLengthQuantity(30),
                }
              : { type: kind, curveId: circle.id, value: createLengthQuantity(10) }),
          },
        ],
      })
      const onDraftChange = vi.fn()
      const props = {
        draft: target,
        sketch: target,
        onDraftChange,
        solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      }
      const view = renderViewport(props)
      const label = screen.getByRole("button", {
        name: kind === "distance" ? "Edit dimension 30 mm" : "Edit dimension 10 mm",
      })
      const release = vi.fn()
      Object.assign(label, {
        setPointerCapture: vi.fn(),
        hasPointerCapture: () => true,
        releasePointerCapture: release,
      })
      const original = label.getAttribute("style")
      fireEvent.pointerDown(label, { button: 0, pointerId: 9, clientX: 400, clientY: 300 })
      fireEvent.pointerMove(window, { pointerId: 9, clientX: 424, clientY: 270 })
      expect(label.getAttribute("style")).not.toBe(original)
      view.rerender(viewportElement({ ...props, blocking: true, otherBlocking: true }))
      expect(release).toHaveBeenCalledWith(9)
      expect(label.style.translate).toBe("")
      const cancelled = label.getAttribute("style")
      fireEvent.pointerMove(window, { pointerId: 9, clientX: 500, clientY: 200 })
      fireEvent.pointerUp(window, { pointerId: 9, clientX: 500, clientY: 200 })
      expect(label.getAttribute("style")).toBe(cancelled)
      view.rerender(viewportElement({ ...props, otherBlocking: true }))
      fireEvent.pointerMove(window, { pointerId: 9, clientX: 600, clientY: 100 })
      expect(label.getAttribute("style")).toBe(cancelled)
      view.rerender(viewportElement(props))
      fireEvent.pointerDown(label, { button: 0, pointerId: 10, clientX: 400, clientY: 300 })
      fireEvent.pointerMove(window, { pointerId: 10, clientX: 424, clientY: 270 })
      fireEvent.pointerUp(window, { pointerId: 10, clientX: 424, clientY: 270 })
      expect(label.getAttribute("style")).not.toBe(cancelled)
      expect(onDraftChange).not.toHaveBeenCalled()
    },
  )

  it("discards queued point-drag work when blocking begins without committing it", () => {
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    const cancelFrame = vi.spyOn(window, "cancelAnimationFrame")
    const onDraftChange = vi.fn()
    const props = {
      draft: sketch,
      sketch,
      onDraftChange,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    }
    const view = renderViewport(props)
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const point = document.querySelector(`circle[data-sketch-entity-id="${pointEntities[0]?.id}"]`)
    if (!point) throw new Error("The drag fixture requires a point.")
    fireEvent.pointerDown(point, { pointerId: 1 })
    fireEvent.pointerMove(drawing, { pointerId: 1, clientX: 600, clientY: 180 })
    expect(frames).toHaveLength(1)
    view.rerender(viewportElement({ ...props, blocking: true }))
    expect(cancelFrame).toHaveBeenCalled()
    expect(drawing.getAttribute("data-sketch-dragging-point-id")).toBeNull()
    act(() => {
      for (const frame of frames.splice(0)) frame(0)
    })
    fireEvent.pointerUp(drawing, { pointerId: 1 })
    expect(onDraftChange).not.toHaveBeenCalled()
    expect(document.querySelector("[data-sketch-drag-overlay]")).toBeNull()
    view.rerender(viewportElement(props))
    fireEvent.pointerDown(point, { pointerId: 2 })
    fireEvent.pointerMove(drawing, { pointerId: 2, clientX: 600, clientY: 180 })
    fireEvent.pointerUp(drawing, { pointerId: 2 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
  })

  it("discards a cancelled point drag's pending solve and continuation", async () => {
    let resolveDrag: ((result: ActiveSketchSolveResult) => void) | undefined
    const solveSketch = vi
      .fn(async () => solveResult())
      .mockImplementationOnce(async () => solveResult())
      .mockImplementationOnce(
        () =>
          new Promise<ActiveSketchSolveResult>((resolve) => {
            resolveDrag = resolve
          }),
      )
    const onDraftChange = vi.fn()
    const props = { draft: sketch, sketch, onDraftChange, solveSketch }
    const view = renderViewport(props)
    await screen.findByText("Fully constrained")
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const point = pointEntities[0]
    if (!point) throw new Error("The cancellation fixture requires a point.")
    const selector = `circle[data-sketch-entity-id="${point.id}"]`
    const element = document.querySelector(selector)
    if (!element) throw new Error("The dragged point must be rendered.")
    const originalX = element.getAttribute("cx")
    const originalY = element.getAttribute("cy")
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    fireEvent.pointerDown(element, { pointerId: 1 })
    fireEvent.pointerMove(drawing, { pointerId: 1, clientX: 600, clientY: 180 })
    const frame = frames.shift()
    if (!frame) throw new Error("The point drag must queue its preview frame.")
    act(() => frame(0))
    expect(document.querySelector("[data-sketch-drag-overlay]")).toBeTruthy()
    await waitFor(() => expect(solveSketch).toHaveBeenCalledTimes(2))

    view.rerender(viewportElement({ ...props, blocking: true }))
    expect(document.querySelector("[data-sketch-drag-overlay]")).toBeNull()
    expect(document.querySelector(selector)?.getAttribute("cx")).toBe(originalX)
    expect(document.querySelector(selector)?.getAttribute("cy")).toBe(originalY)
    await act(async () => resolveDrag?.(solveResult(new Map([[point.id, { x: 99, y: 99 }]]))))
    await waitFor(() => expect(solveSketch).toHaveBeenCalledTimes(3))
    expect(document.querySelector("[data-sketch-drag-overlay]")).toBeNull()
    expect(document.querySelector(selector)?.getAttribute("cx")).toBe(originalX)
    expect(document.querySelector(selector)?.getAttribute("cy")).toBe(originalY)
    expect(solveSketch).toHaveBeenLastCalledWith(
      7,
      expect.anything(),
      expect.objectContaining({
        draggedPoints: [],
        continuation: expect.objectContaining({
          points: expect.arrayContaining([
            expect.objectContaining({ entityId: point.id, x: point.x, y: point.y }),
          ]),
        }),
      }),
    )
    fireEvent.pointerUp(drawing, { pointerId: 1 })
    expect(onDraftChange).not.toHaveBeenCalled()
  })

  it("clears a shared drag transition overtaken by blocking activity", async () => {
    const solveSketch = vi.fn(async () => solveResult())
    const onDraftChange = vi.fn()
    const props = { draft: sketch, sketch, onDraftChange, solveSketch }
    let holdTransition = () => {}
    let release: (() => void) | undefined
    let held = true
    const pending = new Promise<void>((resolve) => {
      release = resolve
    })
    const suspended = vi.fn()
    function Barrier() {
      suspended()
      if (held) throw pending
      return <span>Transition resumed</span>
    }
    function Harness({ blocking = false }: { blocking?: boolean }) {
      const [hold, setHold] = useState(false)
      useEffect(() => {
        holdTransition = () => setHold(true)
      }, [])
      return (
        <Suspense fallback={<span>Pending transition</span>}>
          {hold ? <Barrier /> : null}
          {viewportElement({ ...props, blocking })}
        </Suspense>
      )
    }
    const view = render(<Harness />)
    await screen.findByText("Fully constrained")
    const originalStartTransition = ReactRuntime.startTransition
    vi.spyOn(ReactRuntime, "startTransition").mockImplementation((scope) =>
      originalStartTransition(() => {
        holdTransition()
        return scope()
      }),
    )
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const element = document.querySelector(
      `circle[data-sketch-entity-id="${pointEntities[0]?.id}"]`,
    )
    if (!element) throw new Error("The transition fixture requires a point.")
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    fireEvent.pointerDown(element, { pointerId: 1 })
    fireEvent.pointerMove(drawing, { pointerId: 1, clientX: 600, clientY: 180 })
    const frame = frames.shift()
    if (!frame) throw new Error("The point drag must queue its preview frame.")
    act(() => frame(0))
    await waitFor(() => expect(suspended).toHaveBeenCalled())
    expect(solveSketch).toHaveBeenCalledTimes(1)
    expect(document.querySelector("[data-sketch-drag-overlay]")).toBeTruthy()
    view.rerender(<Harness blocking />)
    expect(document.querySelector("[data-sketch-drag-overlay]")).toBeNull()
    await act(async () => {
      held = false
      release?.()
    })
    await screen.findByText("Transition resumed")
    expect(solveSketch).toHaveBeenCalledTimes(1)
    expect(document.querySelector("[data-sketch-drag-overlay]")).toBeNull()
    expect(onDraftChange).not.toHaveBeenCalled()
  })

  it("rejects a cancellation baseline from an older authored draft", async () => {
    const point = pointEntities[0]
    if (!point) throw new Error("The authored-baseline fixture requires a point.")
    let resolveEdited: ((result: ActiveSketchSolveResult) => void) | undefined
    const editedPosition = { x: 10, y: 12 }
    const edited = moveSketchPoint(sketch, point.id, editedPosition)
    const solveSketch = vi
      .fn(async () => solveResult(new Map([[point.id, editedPosition]])))
      .mockImplementationOnce(async () => solveResult())
      .mockImplementationOnce(
        () =>
          new Promise<ActiveSketchSolveResult>((resolve) => {
            resolveEdited = resolve
          }),
      )
    const onDraftChange = vi.fn()
    const props = { draft: sketch, sketch, onDraftChange, solveSketch }
    const view = renderViewport(props)
    await screen.findByText("Fully constrained")
    const editedProps = { ...props, draft: edited }
    view.rerender(viewportElement(editedProps))
    await waitFor(() => expect(solveSketch).toHaveBeenCalledTimes(2))
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const selector = `circle[data-sketch-entity-id="${point.id}"]`
    const element = document.querySelector(selector)
    if (!element) throw new Error("The edited point must be rendered.")
    expect(element.getAttribute("cx")).toBe("10")
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    const liveTimer = vi.spyOn(window, "setTimeout")
    fireEvent.pointerDown(element, { pointerId: 1 })
    fireEvent.pointerMove(drawing, { pointerId: 1, clientX: 600, clientY: 180 })
    const frame = frames.shift()
    if (!frame) throw new Error("The edited point drag must queue its preview frame.")
    act(() => frame(0))
    const liveIndex = liveTimer.mock.calls.findIndex(([, delay]) => delay === 32)
    const liveSolve = liveTimer.mock.calls[liveIndex]?.[0]
    if (typeof liveSolve !== "function")
      throw new Error("The point drag must schedule its live solve.")
    const liveTimerId = liveTimer.mock.results[liveIndex]?.value
    if (typeof liveTimerId !== "number")
      throw new Error("The browser live-solve timer must have a numeric identifier.")
    window.clearTimeout(liveTimerId)
    act(() => {
      liveSolve()
    })
    expect(document.querySelector("[data-sketch-drag-overlay]")).toBeTruthy()
    view.rerender(viewportElement({ ...editedProps, blocking: true }))
    expect(document.querySelector("[data-sketch-drag-overlay]")).toBeNull()
    expect(document.querySelector(selector)?.getAttribute("cx")).toBe("10")
    await act(async () => resolveEdited?.(solveResult(new Map([[point.id, { x: 99, y: 99 }]]))))
    await waitFor(() => expect(solveSketch).toHaveBeenCalledTimes(3))
    expect(solveSketch).toHaveBeenLastCalledWith(
      7,
      edited,
      expect.objectContaining({ continuation: null, draggedPoints: [] }),
    )
    expect(document.querySelector(selector)?.getAttribute("cx")).toBe("10")
    expect(document.querySelector("[data-sketch-drag-overlay]")).toBeNull()
    expect(onDraftChange).not.toHaveBeenCalled()
  })

  it("cancels active trim work when blocking begins and permits a subsequent gesture", () => {
    const fixture = lineSketchFixture("b398", [
      { start: { x: -10, y: 0 }, end: { x: 10, y: 0 } },
      { start: { x: -3, y: -10 }, end: { x: -3, y: 10 } },
      { start: { x: 3, y: -10 }, end: { x: 3, y: 10 } },
    ])
    const line = requiredSketchEntity(fixture, "line")
    const onDraftChange = vi.fn()
    const props = {
      draft: fixture,
      sketch: fixture,
      onDraftChange,
      editorTool: "trim" as const,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    }
    const view = renderViewport(props)
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const target = document.querySelector(`[data-sketch-entity-id="${line.id}"]`)
    if (!target) throw new Error("The trim fixture requires a line.")
    fireEvent.pointerDown(target, { clientX: 400, clientY: 300, pointerId: 3 })
    expect(drawing.getAttribute("data-sketch-trim-gesture")).toBe("active")
    view.rerender(viewportElement({ ...props, blocking: true }))
    fireEvent.pointerUp(drawing, { pointerId: 3 })
    expect(onDraftChange).not.toHaveBeenCalled()
    expect(drawing.getAttribute("data-sketch-trim-gesture")).toBeNull()
    expect(document.querySelectorAll('[data-sketch-entity-type="line"]')).toHaveLength(3)
    view.rerender(viewportElement(props))
    fireEvent.pointerDown(target, { clientX: 400, clientY: 300, pointerId: 4 })
    fireEvent.pointerUp(drawing, { pointerId: 4 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
  })

  it("cancels a transform preview and canvas pan when blocking begins", () => {
    const fixture = lineSketchFixture("b399", [{ start: { x: -10, y: 0 }, end: { x: 10, y: 0 } }])
    const line = requiredSketchEntity(fixture, "line")
    const onDraftChange = vi.fn()
    const props = {
      draft: fixture,
      sketch: fixture,
      onDraftChange,
      editorTool: "transform" as const,
      selectedEntityIds: [line.id],
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    }
    const view = renderViewport(props)
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const handle = document.querySelector('[data-sketch-transform-handle="move-x"]')
    if (!handle) throw new Error("The transform fixture requires its horizontal handle.")
    fireEvent.pointerDown(handle, { clientX: 400, clientY: 300, pointerId: 1 })
    fireEvent.pointerMove(drawing, { clientX: 480, clientY: 300, pointerId: 1 })
    expect(document.querySelector("[data-sketch-transform-preview]")).toBeTruthy()
    view.rerender(viewportElement({ ...props, blocking: true }))
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 300, pointerId: 1 })
    fireEvent.pointerUp(drawing, { pointerId: 1 })
    expect(document.querySelector("[data-sketch-transform-preview]")).toBeNull()
    expect(onDraftChange).not.toHaveBeenCalled()
    view.rerender(viewportElement(props))
    fireEvent.pointerDown(drawing, { button: 2, clientX: 400, clientY: 300, pointerId: 2 })
    fireEvent.pointerMove(drawing, { buttons: 2, clientX: 440, clientY: 340, pointerId: 2 })
    const panned = drawing.getAttribute("viewBox")
    view.rerender(viewportElement({ ...props, blocking: true }))
    fireEvent.pointerMove(drawing, { buttons: 2, clientX: 540, clientY: 440, pointerId: 2 })
    expect(drawing.getAttribute("viewBox")).toBe(panned)
  })

  it.each([false, true])("places a circle at the origin with Shift suppression %s", (shiftKey) => {
    const empty = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: empty,
      sketch: empty,
      editorTool: "circle",
      onDraftChange,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const center = { ...clientPointForSketch(drawing, { x: 0.2, y: -0.2 }), shiftKey }
    fireEvent.pointerMove(drawing, center)
    expect(Boolean(document.querySelector('[data-sketch-inference="coincident"]'))).toBe(!shiftKey)
    fireEvent.pointerDown(drawing, center)
    expect(onDraftChange).not.toHaveBeenCalled()
    fireEvent.pointerDown(drawing, clientPointForSketch(drawing, { x: 8, y: 0 }))
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const next: SketchRecord = onDraftChange.mock.calls[0]?.[0]
    const circle = requiredSketchEntity(next, "circle")
    const point = requiredSketchEntity(next, "point", circle.centerPointId)
    expect(point.x).toBeCloseTo(shiftKey ? 0.2 : 0)
    expect(point.y).toBeCloseTo(shiftKey ? -0.2 : 0)
    expect(next.constraints.filter(({ type }) => type === "fixed")).toEqual(
      shiftKey ? [] : [expect.objectContaining({ type: "fixed", pointId: point.id })],
    )
  })

  it.each([
    ["center-rectangle", [{ x: 8, y: 6 }]],
    [
      "centered-aligned-rectangle",
      [
        { x: 8, y: 0 },
        { x: 8, y: 6 },
      ],
    ],
    ["midpoint-line", [{ x: 8, y: 0 }]],
    [
      "centered-slot",
      [
        { x: 8, y: 0 },
        { x: 8, y: 3 },
      ],
    ],
    [
      "arc",
      [
        { x: 8, y: 0 },
        { x: 0, y: 6 },
      ],
    ],
    [
      "ellipse",
      [
        { x: 8, y: 0 },
        { x: 0, y: 6 },
      ],
    ],
    [
      "elliptical-arc",
      [
        { x: 8, y: 0 },
        { x: 4, y: 4 },
        { x: -8, y: 0 },
      ],
    ],
    [
      "circumscribed-polygon",
      [
        { x: 8, y: 0 },
        { x: 4, y: 6 },
      ],
    ],
    [
      "inscribed-polygon",
      [
        { x: 8, y: 0 },
        { x: 4, y: 6 },
      ],
    ],
  ] as const)("fixes the first-click center of %s to the sketch origin", (editorTool, clicks) => {
    const empty = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: empty,
      sketch: empty,
      editorTool,
      onDraftChange,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const center = clientPointForSketch(drawing, { x: 0.2, y: -0.2 })
    fireEvent.pointerMove(drawing, { ...center, shiftKey: true })
    expect(document.querySelector('[data-sketch-inference="coincident"]')).toBeNull()
    fireEvent.pointerMove(drawing, center)
    expect(document.querySelector('[data-sketch-inference="coincident"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, center)
    for (const click of clicks) {
      expect(onDraftChange).not.toHaveBeenCalled()
      fireEvent.pointerDown(drawing, clientPointForSketch(drawing, click))
    }
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const next: SketchRecord = onDraftChange.mock.calls[0]?.[0]
    const fixed = next.constraints.filter((constraint) => constraint.type === "fixed")
    expect(fixed).toHaveLength(1)
    expect(requiredSketchEntity(next, "point", fixed[0]?.pointId)).toMatchObject({ x: 0, y: 0 })
  })

  it.each([true, false])(
    "retains both rectangle corner snaps with origin first %s",
    async (originFirst) => {
      const fixture = lineSketchFixture("b301", [{ start: { x: 0, y: 8 }, end: { x: 20, y: 16 } }])
      const endpointId = requiredSketchEntity(fixture, "line").startPointId
      const onDraftChange = vi.fn()
      renderViewport({
        draft: fixture,
        sketch: fixture,
        editorTool: "rectangle",
        onDraftChange,
        solveSketch: vi.fn(async () => solveResult(new Map([[endpointId, { x: 12, y: 8 }]]))),
      })
      const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
      mockDrawingRectangle(drawing)
      const marker = drawing.querySelector(`circle[data-sketch-entity-id="${endpointId}"]`)
      if (!marker) throw new Error("Missing endpoint marker.")
      await waitFor(() => expect(marker.getAttribute("cx")).toBe("12"))
      const origin = { x: 0.2, y: -0.2 }
      const endpoint = { x: 12.2, y: 8.2 }
      for (const pick of originFirst ? [origin, endpoint] : [endpoint, origin]) {
        fireEvent.pointerDown(
          pick === endpoint ? marker : drawing,
          clientPointForSketch(drawing, pick),
        )
      }
      expect(onDraftChange).toHaveBeenCalledTimes(1)
      const draft: SketchRecord = onDraftChange.mock.calls[0]?.[0]
      const fixed = draft.constraints.find((c) => c.type === "fixed")
      const coincident = draft.constraints.find((c) => c.type === "coincident")
      if (!fixed || !coincident) throw new Error("Both rectangle corners must retain their snaps.")
      expect(requiredSketchEntity(draft, "point", fixed.pointId)).toMatchObject({ x: 0, y: 0 })
      expect(requiredSketchEntity(draft, "point", coincident.firstPointId)).toMatchObject({
        x: 12,
        y: 8,
      })
      expect(coincident.secondPointId).toBe(requiredSketchEntity(fixture, "line").startPointId)
    },
  )

  it.each([
    [false, 0.9, 1],
    [true, 0.9, 0.9],
    [false, 0.2, 0],
  ] as const)(
    "resolves a center pick on an overlapping point marker with Shift %s at x=%s",
    (shiftKey, cursorX, expectedX) => {
      const fixture = lineSketchFixture("b301", [{ start: { x: 1, y: 0 }, end: { x: 20, y: 16 } }])
      const onDraftChange = vi.fn()
      renderViewport({
        draft: fixture,
        sketch: fixture,
        editorTool: "center-rectangle",
        onDraftChange,
        solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      })
      const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
      mockDrawingRectangle(drawing)
      const endpoint = requiredSketchEntity(fixture, "line").startPointId
      const marker = drawing.querySelector(`circle[data-sketch-entity-id="${endpoint}"]`)
      if (!marker) throw new Error("The authored endpoint must have a hit target.")
      fireEvent.pointerDown(marker, {
        ...clientPointForSketch(drawing, { x: cursorX, y: 0 }),
        shiftKey,
      })
      fireEvent.pointerDown(drawing, clientPointForSketch(drawing, { x: 24, y: 20 }))
      expect(onDraftChange).toHaveBeenCalledTimes(1)
      const next: SketchRecord = onDraftChange.mock.calls[0]?.[0]
      const spoke = sketchEntitiesOfType(next, "line").find((line) => line.construction)
      if (!spoke) throw new Error("The center rectangle must have construction spokes.")
      const center = requiredSketchEntity(next, "point", spoke.startPointId)
      expect(center.id === endpoint).toBe(expectedX === 1)
      expect(center.x).toBeCloseTo(expectedX)
      expect(center.y).toBeCloseTo(0)
      expect(next.constraints.filter((c) => c.type === "fixed")).toHaveLength(
        expectedX === 0 ? 1 : 0,
      )
    },
  )

  it.each(["point", "line"] as const)(
    "keeps the nearer origin pick through a point marker with %s",
    (editorTool) => {
      const draft = lineSketchFixture("b301", [{ start: { x: 1, y: 0 }, end: { x: 20, y: 16 } }])
      const onDraftChange = vi.fn()
      renderViewport({
        draft,
        sketch: draft,
        editorTool,
        onDraftChange,
        solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      })
      const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
      mockDrawingRectangle(drawing)
      const marker = drawing.querySelector(
        `circle[data-sketch-entity-id="${requiredSketchEntity(draft, "line").startPointId}"]`,
      )
      if (!marker) throw new Error("Missing overlapping marker.")
      fireEvent.pointerDown(marker, clientPointForSketch(drawing, { x: 0.2, y: 0 }))
      if (editorTool === "line")
        fireEvent.pointerDown(drawing, clientPointForSketch(drawing, { x: 10, y: 12 }))
      expect(onDraftChange).toHaveBeenCalledTimes(1)
      const next: SketchRecord = onDraftChange.mock.calls[0]?.[0]
      const fixed = next.constraints.find((c) => c.type === "fixed")
      if (!fixed) throw new Error("Expected an origin snap.")
      expect(requiredSketchEntity(next, "point", fixed.pointId)).toMatchObject({ x: 0, y: 0 })
    },
  )

  it("previews and builds a center rectangle around the solved shared center without rewriting it", async () => {
    const draft = lineSketchFixture("b301", [{ start: { x: 0, y: 8 }, end: { x: 20, y: 16 } }])
    const centerId = requiredSketchEntity(draft, "line").startPointId
    const onDraftChange = vi.fn()
    renderViewport({
      draft,
      sketch: draft,
      editorTool: "center-rectangle",
      onDraftChange,
      solveSketch: vi.fn(async () => solveResult(new Map([[centerId, { x: 12, y: 8 }]]))),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const marker = drawing.querySelector(`circle[data-sketch-entity-id="${centerId}"]`)
    if (!marker) throw new Error("Missing shared center marker.")
    await waitFor(() => expect(marker.getAttribute("cx")).toBe("12"))
    fireEvent.pointerDown(marker, clientPointForSketch(drawing, { x: 12, y: 8 }))
    const corner = clientPointForSketch(drawing, { x: 0, y: 16 })
    fireEvent.pointerMove(drawing, corner)
    const preview = drawing.querySelector('[data-sketch-preview-tool="center-rectangle"] rect')
    expect(Number(preview?.getAttribute("width"))).toBeCloseTo(24)
    expect(Number(preview?.getAttribute("height"))).toBeCloseTo(16)
    fireEvent.pointerDown(drawing, corner)
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const next: SketchRecord = onDraftChange.mock.calls[0]?.[0]
    expect(requiredSketchEntity(next, "point", centerId)).toEqual(
      requiredSketchEntity(draft, "point", centerId),
    )
    const spokes = sketchEntitiesOfType(next, "line").filter((line) => line.construction)
    expect(spokes.map((line) => line.startPointId)).toEqual(Array(4).fill(centerId))
    const corners = spokes.map((line) => requiredSketchEntity(next, "point", line.endPointId))
    expect(corners.map((p) => [p.x, p.y])).toEqual(
      expect.arrayContaining([
        [expect.closeTo(0), expect.closeTo(0)],
        [expect.closeTo(24), expect.closeTo(0)],
        [expect.closeTo(0), expect.closeTo(16)],
        [expect.closeTo(24), expect.closeTo(16)],
      ]),
    )
  })

  it("uses solved start and end markers to place a center-point arc", async () => {
    const draft = lineSketchFixture("b301", [{ start: { x: 0, y: 0 }, end: { x: 0, y: -8 } }])
    const line = requiredSketchEntity(draft, "line")
    const positions = new Map([
      [line.startPointId, { x: 12, y: 0 }],
      [line.endPointId, { x: 0, y: 12 }],
    ])
    const onDraftChange = vi.fn()
    renderViewport({
      draft,
      sketch: draft,
      editorTool: "arc",
      onDraftChange,
      solveSketch: vi.fn(async () => solveResult(positions)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const start = drawing.querySelector(`circle[data-sketch-entity-id="${line.startPointId}"]`)
    const end = drawing.querySelector(`circle[data-sketch-entity-id="${line.endPointId}"]`)
    if (!start || !end) throw new Error("Missing arc pick markers.")
    await waitFor(() => expect(start.getAttribute("cx")).toBe("12"))
    fireEvent.pointerDown(drawing, clientPointForSketch(drawing, { x: 0, y: 0 }))
    fireEvent.pointerDown(start, clientPointForSketch(drawing, { x: 12, y: 0 }))
    fireEvent.pointerDown(end, clientPointForSketch(drawing, { x: 0, y: 12 }))
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const next: SketchRecord = onDraftChange.mock.calls[0]?.[0]
    const arc = requiredSketchEntity(next, "arc")
    expect(requiredSketchEntity(next, "point", arc.startPointId)).toMatchObject({ x: 12, y: 0 })
    expect(requiredSketchEntity(next, "point", arc.endPointId)).toMatchObject({
      x: 0,
      y: expect.closeTo(12),
    })
  })

  it("anchors a dragged circle center to the origin in one draft edit", async () => {
    const fixture = appendSketchCircle(
      { ...sketch, entities: [], constraints: [] },
      {
        center: { kind: "new", point: { x: 5, y: 4 } },
        perimeterPoint: { x: 13, y: 4 },
        construction: false,
        createEntityId: sequentialIdFactory(sketchEntityIdSchema.parse, "b280"),
      },
    ).sketch
    const center = requiredSketchEntity(fixture, "point")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      sketch: fixture,
      editorTool: "select",
      onDraftChange,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const target = document.querySelector(`[data-sketch-entity-id="${center.id}"]`)
    if (!target) throw new Error("The circle center must be rendered.")
    fireEvent.pointerDown(target, { ...clientPointForSketch(drawing, center), pointerId: 12 })
    const end = { ...clientPointForSketch(drawing, { x: 0.2, y: -0.2 }), pointerId: 12 }
    fireEvent.pointerMove(drawing, end)
    fireEvent.pointerUp(drawing, end)
    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(1))
    const next: SketchRecord = onDraftChange.mock.calls[0]?.[0]
    expect(requiredSketchEntity(next, "point", center.id)).toMatchObject({ x: 0, y: 0 })
    expect(next.constraints).toEqual([
      expect.objectContaining({ type: "fixed", pointId: center.id }),
    ])
  })

  it.each(["circle", "rectangle"])("selects a fixed %s point without relocating it", (shape) => {
    const fixture =
      shape === "rectangle"
        ? rectangleFixture
        : appendSketchCircle(
            { ...sketch, entities: [], constraints: [] },
            {
              center: { kind: "new", point: { x: 0, y: 0 } },
              perimeterPoint: { x: 8, y: 0 },
              construction: false,
              createEntityId: sequentialIdFactory(sketchEntityIdSchema.parse, "b281"),
            },
          ).sketch
    const center = requiredSketchEntity(fixture, "point")
    const fixed: SketchRecord = {
      ...fixture,
      constraints: [
        {
          schemaVersion: 0,
          id: sketchConstraintIdSchema.parse("0195b5ac-b282-7a2c-8c33-000000000001"),
          type: "fixed",
          pointId: center.id,
        },
      ],
    }
    const onDraftChange = vi.fn()
    const onSelectionChange = vi.fn()
    renderViewport({
      draft: fixed,
      sketch: fixed,
      editorTool: "select",
      onDraftChange,
      onSelectionChange,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const target = document.querySelector(`[data-sketch-entity-id="${center.id}"]`)
    if (!target) throw new Error("The fixed point must remain selectable.")
    fireEvent.pointerDown(target, { ...clientPointForSketch(drawing, center), pointerId: 13 })
    const end = { ...clientPointForSketch(drawing, { x: 5, y: 4 }), pointerId: 13 }
    fireEvent.pointerMove(drawing, end)
    fireEvent.pointerUp(drawing, end)
    expect(onSelectionChange).toHaveBeenCalledWith([center.id])
    expect(onDraftChange).not.toHaveBeenCalled()
    expect(drawing.hasAttribute("data-sketch-dragging-point-id")).toBe(false)
  })

  it("publishes the live sketch view bounds for the aligned 3D projection", async () => {
    const onProjectionChange = vi.fn<(projection: SketchProjection | null) => void>()
    const frame = {
      origin: [10, 20, 30],
      xAxis: [1, 0, 0],
      yAxis: [0, 1, 0],
      normal: [0, 0, 1],
    } as const
    renderViewport({
      onProjectionChange,
      projectionFrame: frame,
      sketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    await waitFor(() =>
      expect(onProjectionChange).toHaveBeenLastCalledWith({
        frame,
        bounds: { minX: -85, minY: -69, width: 200, height: 150 },
      }),
    )
    const drawing = screen.getByRole("img")
    mockDrawingRectangle(drawing)

    fireEvent.wheel(drawing, { clientX: 400, clientY: 300, deltaY: 100 })

    await waitFor(() => {
      const projection = onProjectionChange.mock.lastCall?.[0]
      expect(projection?.frame).toBe(frame)
      expect(projection?.bounds.width).toBeGreaterThan(200)
      expect(projection?.bounds.height).toBeGreaterThan(150)
    })
  })

  it("uses a transparent surface in overlay mode", () => {
    const view = renderViewport({
      overlay: true,
      sketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const viewport = view.getByRole("region", { name: "2D sketch workspace" })
    expect(viewport.getAttribute("data-overlay")).toBe("true")
    expect(viewport.className).toContain("bg-transparent")
    expect(viewport.className).not.toContain("bg-viewport-background")
  })

  it("keeps the drawing mounted but inert while the 3D context owns navigation", () => {
    const view = renderViewport({
      interactive: false,
      overlay: true,
      sketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const viewport = view.container.querySelector<HTMLElement>("[data-interactive='false']")
    expect(viewport).not.toBeNull()
    if (!viewport) return
    expect(viewport.getAttribute("aria-hidden")).toBe("true")
    expect(viewport.hasAttribute("inert")).toBe(true)
    expect(viewport.className).toContain("pointer-events-none")
    expect(viewport.className).toContain("opacity-0")
    expect(viewport.querySelector("svg[role='img']")).toBeTruthy()
    expect(view.queryByRole("region", { name: "2D sketch workspace" })).toBeNull()
  })

  it("publishes the solved draft as world-space display geometry only in orbit mode", async () => {
    const onDisplayChange = vi.fn()
    const view = renderViewport({
      interactive: false,
      onDisplayChange,
      overlay: true,
      sketch,
      solveSketch: vi.fn(async () => solveResult()),
    })

    await waitFor(() =>
      expect(onDisplayChange).toHaveBeenLastCalledWith(
        expect.objectContaining({
          sketchId,
          curvePositions: expect.any(Float32Array),
        }),
      ),
    )
    const published = onDisplayChange.mock.lastCall?.[0]
    expect(published?.curvePositions.length).toBeGreaterThan(0)

    view.rerender(
      viewportElement({
        interactive: true,
        onDisplayChange,
        overlay: true,
        sketch,
        solveSketch: vi.fn(async () => solveResult()),
      }),
    )
    await waitFor(() => expect(onDisplayChange).toHaveBeenLastCalledWith(null))
  })

  it("keeps earlier sketch geometry visible and directly selectable before Use", () => {
    const sourcePoint = pointEntities[0]
    if (!sourcePoint) throw new Error("The source sketch fixture must contain a point.")
    const target = { ...sketch, id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3208") }
    const externalPointCandidates = [
      {
        kind: "point" as const,
        label: "Source sketch · Point",
        sourceSketchId: sketch.id,
        sourcePointId: sourcePoint.id,
        world: [sourcePoint.x, sourcePoint.y, 0] as const,
        x: sourcePoint.x,
        y: sourcePoint.y,
      },
    ]
    const view = renderViewport({
      draft: target,
      editorTool: "select",
      externalPointCandidates,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    expect(document.querySelector("[data-sketch-context-geometry-count='1']")).toBeTruthy()
    expect(
      document.querySelector("[data-sketch-available-external-geometry-count='1']"),
    ).toBeTruthy()
    const directCandidate = screen.getByRole("button", { name: "Source sketch · Point" })
    fireEvent.pointerEnter(directCandidate, { clientX: 120, clientY: 160 })
    expect(screen.getByText("Use reference: Source sketch · Point")).toBeTruthy()

    view.rerender(
      viewportElement({
        draft: target,
        editorTool: "use",
        externalPointCandidates,
        sketch: target,
        solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      }),
    )

    expect(document.querySelector("[data-sketch-context-geometry-count='1']")).toBeTruthy()
    expect(
      document.querySelector("[data-sketch-available-external-geometry-count='1']"),
    ).toBeTruthy()
    const candidate = document.querySelector("[data-sketch-available-external-geometry-id]")
    expect(candidate?.querySelector("circle.opacity-0")).toBeTruthy()
  })

  it("distinguishes regular and construction geometry in earlier sketch context", () => {
    const target = { ...sketch, id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3267") }
    const regularLineId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3268")
    const constructionLineId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3269")
    const projectedPoint = (x: number, y: number) => ({ world: [x, y, 0] as const, x, y })
    const line = (sourceLineId: typeof regularLineId, construction: boolean, y: number) => ({
      construction,
      kind: "line" as const,
      label: construction ? "Layout · Construction line" : "Layout · Line",
      sourceEndPointId: sketchEntityIdSchema.parse(
        construction
          ? "0195b5ac-b220-7a2c-8c33-67a36a7f3270"
          : "0195b5ac-b220-7a2c-8c33-67a36a7f3271",
      ),
      sourceLineId,
      sourceSketchId: sketch.id,
      sourceStartPointId: sketchEntityIdSchema.parse(
        construction
          ? "0195b5ac-b220-7a2c-8c33-67a36a7f3272"
          : "0195b5ac-b220-7a2c-8c33-67a36a7f3273",
      ),
      start: projectedPoint(0, y),
      end: projectedPoint(10, y),
    })
    renderViewport({
      draft: target,
      externalContextGeometry: [line(regularLineId, false, 0), line(constructionLineId, true, 5)],
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    const regular = document.querySelector(`[data-sketch-context-entity-id="${regularLineId}"]`)
    const construction = document.querySelector(
      `[data-sketch-context-entity-id="${constructionLineId}"]`,
    )
    expect(regular?.getAttribute("stroke-dasharray")).toBe("5 4")
    expect(regular?.classList.contains("stroke-sketch-reference-context")).toBe(true)
    expect(construction?.getAttribute("stroke-dasharray")).toBe("8 5")
    expect(construction?.classList.contains("stroke-sketch-reference-context/75")).toBe(true)
    expect(screen.getByRole("group", { name: "Reference context" }).textContent).toContain(
      "Sketch 1 · 2 entities",
    )
  })

  it("renders projected construction geometry from a saved source as dashed", () => {
    const sourceLine = requiredSketchEntity(sketch, "line")
    const source = {
      ...sketch,
      entities: sketch.entities.map((entity) =>
        entity.id === sourceLine.id ? { ...entity, construction: true } : entity,
      ),
    }
    const target = sketchRecordSchema.parse({
      schemaVersion: 0,
      id: "0195b5ac-b220-7a2c-8c33-67a36a7f3274",
      label: "Projected context target",
      plane: "xy",
      entities: [],
      constraints: [],
    })
    const snapshot = documentSnapshotSchema.parse({
      schemaVersion: 0,
      id: "0195b5ac-b220-7a2c-8c33-67a36a7f3275",
      revision: 1,
      name: "Projected construction context",
      sketches: [source, target],
      features: [],
      createdAt: "2026-08-26T00:00:00.000Z",
      updatedAt: "2026-08-26T00:00:00.000Z",
    })
    const geometry = externalSketchContextGeometry(snapshot, target, {
      curve: (sourceLabel, kind, ordinal) => `${sourceLabel} · ${kind} ${ordinal}`,
      line: (sourceLabel, ordinal) => `${sourceLabel} · Line ${ordinal}`,
      point: (sourceLabel, ordinal) => `${sourceLabel} · Point ${ordinal}`,
    })

    renderViewport({
      draft: target,
      externalContextGeometry: geometry,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    const construction = document.querySelector(
      `[data-sketch-context-entity-id="${sourceLine.id}"]`,
    )
    expect(construction?.getAttribute("data-sketch-context-construction")).toBe("true")
    expect(construction?.getAttribute("stroke-dasharray")).toBe("8 5")
  })

  it("keeps unsupported prior curves visible as passive context while Use is active", () => {
    const target = { ...sketch, id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3209") }
    const curveId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3210")
    renderViewport({
      draft: target,
      editorTool: "use",
      externalContextGeometry: [
        {
          closed: true,
          kind: "curve",
          label: "Source sketch · Circle 1",
          points: [
            { world: [5, 0, 0], x: 5, y: 0 },
            { world: [0, 5, 0], x: 0, y: 5 },
            { world: [-5, 0, 0], x: -5, y: 0 },
            { world: [0, -5, 0], x: 0, y: -5 },
            { world: [5, 0, 0], x: 5, y: 0 },
          ],
          sourceEntityId: curveId,
          sourceSketchId: sketch.id,
          sourceType: "circle",
          projectedType: null,
        },
      ],
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    const contextCircle = document.querySelector('[data-sketch-context-curve-type="circle"]')
    expect(contextCircle?.getAttribute("stroke-dasharray")).toBe("5 4")
    expect(contextCircle?.classList.contains("stroke-sketch-reference-context")).toBe(true)
    expect(document.querySelector("[data-sketch-available-external-geometry-count]")).toBeNull()
  })

  it("renders circular centers as crosshairs instead of duplicate circles", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const fixture = appendSketchCircle(emptySketch, {
      center: { kind: "new", point: { x: 0, y: 0 } },
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b253"),
      perimeterPoint: { x: 5, y: 0 },
    }).sketch
    renderViewport({
      draft: fixture,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    const centerMarker = document.querySelector('[data-sketch-point-role="center"]')
    expect(centerMarker?.tagName.toLowerCase()).toBe("g")
    expect(centerMarker?.querySelectorAll("line")).toHaveLength(2)
    expect(document.querySelectorAll('[data-sketch-entity-type="circle"]')).toHaveLength(1)
  })

  it("places a point on an authored circle quadrant with curve and center intent", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const fixture = appendSketchCircle(emptySketch, {
      center: { kind: "new", point: { x: 0, y: 0 } },
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b257"),
      perimeterPoint: { x: 5, y: 0 },
    }).sketch
    const circle = requiredSketchEntity(fixture, "circle")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "point",
      onDraftChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: 5.2, y: 0.3 })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="quadrant"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const localPoint = sketchEntitiesOfType(updated, "point").find(
      ({ id }) => id !== circle.centerPointId,
    )
    if (!localPoint) throw new Error("Quadrant inference must create one perimeter point.")
    expect(localPoint).toMatchObject({ x: 5, y: 0 })
    expect(updated.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "point-on-curve",
          pointId: localPoint.id,
          curveId: circle.id,
        }),
        expect.objectContaining({
          type: "horizontal-points",
          firstPointId: localPoint.id,
          secondPointId: circle.centerPointId,
        }),
      ]),
    )
  })

  it("uses an earlier coplanar sketch point directly from the drawing", () => {
    const sourcePoint = pointEntities[0]
    if (!sourcePoint) throw new Error("The source sketch fixture must contain a point.")
    const target = { ...sketch, id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3202") }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "use",
      externalPointCandidates: [
        {
          kind: "point",
          label: "Source sketch · Point",
          sourceSketchId: sketch.id,
          sourcePointId: sourcePoint.id,
          world: [sourcePoint.x, sourcePoint.y, 0],
          x: sourcePoint.x,
          y: sourcePoint.y,
        },
      ],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const sourcePointElement = document.querySelector(
      `[data-sketch-available-external-geometry-id="${sourcePoint.id}"]`,
    )
    if (!sourcePointElement) throw new Error("The source point must be selectable on the drawing.")

    fireEvent.pointerDown(sourcePointElement)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        externalReferences: [
          expect.objectContaining({ sourceSketchId: sketch.id, sourcePointId: sourcePoint.id }),
        ],
      }),
    )
  })

  it("chooses a specific source when external geometry overlaps", () => {
    const firstSourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3260")
    const secondSourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3261")
    const firstSourcePointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3262")
    const secondSourcePointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3263")
    const target = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3264"),
      entities: [],
      constraints: [],
    }
    const firstCandidate = {
      kind: "point" as const,
      label: "Layout A · Point 1",
      sourceSketchId: firstSourceSketchId,
      sourcePointId: firstSourcePointId,
      world: [5, 6, 0] as const,
      x: 5,
      y: 6,
    }
    const secondCandidate = {
      ...firstCandidate,
      label: "Layout B · Point 1",
      sourceSketchId: secondSourceSketchId,
      sourcePointId: secondSourcePointId,
    }
    const thirdCandidate = {
      ...firstCandidate,
      label: "Layout C · Point 1",
      sourceSketchId: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3265"),
      sourcePointId: sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3266"),
      x: 20,
      y: 20,
      world: [20, 20, 0] as const,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "use",
      externalPointCandidates: [firstCandidate, secondCandidate, thirdCandidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, firstCandidate)

    const primaryChoiceTrigger = screen.getByRole("button", { name: firstCandidate.label })
    const thirdChoiceTrigger = screen.getByRole("button", { name: thirdCandidate.label })
    fireEvent.focus(primaryChoiceTrigger)
    expect(screen.getByText(`Use reference: ${firstCandidate.label}`)).toBeTruthy()
    fireEvent.pointerEnter(thirdChoiceTrigger, { clientX: 120, clientY: 160 })
    expect(screen.getByText(`Use reference: ${thirdCandidate.label}`)).toBeTruthy()
    expect(screen.queryByText(`Use reference: ${firstCandidate.label}`)).toBeNull()
    fireEvent.pointerLeave(thirdChoiceTrigger)
    expect(screen.getByText(`Use reference: ${firstCandidate.label}`)).toBeTruthy()
    fireEvent.pointerDown(primaryChoiceTrigger, pointer)

    expect(onDraftChange).not.toHaveBeenCalled()
    const chooser = screen.getByRole("dialog", { name: "Choose overlapping geometry" })
    const choices = within(chooser).getAllByRole("button")
    expect(choices.map(({ textContent }) => textContent)).toEqual([
      firstCandidate.label,
      secondCandidate.label,
    ])
    expect(choices[0]?.getAttribute("data-sketch-external-overlap-active")).toBe("true")
    expect(screen.getByText(`Use reference: ${firstCandidate.label}`)).toBeTruthy()

    fireEvent.keyDown(document, { code: "Backquote", key: "`" })

    expect(choices[1]?.getAttribute("data-sketch-external-overlap-active")).toBe("true")
    expect(screen.getByText(`Use reference: ${secondCandidate.label}`)).toBeTruthy()

    fireEvent.keyDown(document, { code: "Backquote", key: "~", shiftKey: true })

    expect(choices[0]?.getAttribute("data-sketch-external-overlap-active")).toBe("true")
    expect(screen.getByText(`Use reference: ${firstCandidate.label}`)).toBeTruthy()

    fireEvent.keyDown(document, { key: "Escape" })

    expect(screen.queryByRole("dialog", { name: "Choose overlapping geometry" })).toBeNull()
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(primaryChoiceTrigger, pointer)
    fireEvent.pointerDown(screen.getByRole("button", { name: thirdCandidate.label }))

    expect(screen.queryByRole("dialog", { name: "Choose overlapping geometry" })).toBeNull()
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(primaryChoiceTrigger, pointer)
    const reopenedChooser = screen.getByRole("dialog", { name: "Choose overlapping geometry" })

    fireEvent.click(within(reopenedChooser).getByRole("button", { name: secondCandidate.label }))

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    expect(document.activeElement).toBe(drawing)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    expect(updated.externalReferences).toEqual([
      expect.objectContaining({
        sourcePointId: secondSourcePointId,
        sourceSketchId: secondSourceSketchId,
      }),
    ])
  })

  it("uses an earlier sketch line directly from Select without activating Use", () => {
    const sourceLine = sketch.entities.find((entity) => entity.type === "line")
    if (!sourceLine) throw new Error("The source sketch fixture must contain a line.")
    const target = { ...sketch, id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3212") }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "select",
      externalPointCandidates: [
        {
          kind: "line",
          label: "Source sketch · Line",
          sourceSketchId: sketch.id,
          sourceLineId: sourceLine.id,
          sourceStartPointId: sourceLine.startPointId,
          sourceEndPointId: sourceLine.endPointId,
          start: { world: [0, 0, 0], x: 0, y: 0 },
          end: { world: [20, 0, 0], x: 20, y: 0 },
        },
      ],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const sourceLineElement = document.querySelector(
      `[data-sketch-available-external-geometry-id="${sourceLine.id}"]`,
    )
    if (!sourceLineElement) throw new Error("The source line must be selectable on the drawing.")

    fireEvent.pointerDown(sourceLineElement)

    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        externalReferences: [
          expect.objectContaining({
            kind: "line",
            sourceSketchId: sketch.id,
            sourceLineId: sourceLine.id,
          }),
        ],
      }),
    )
  })

  it("wakes an earlier sketch point and commits one associative coincidence", () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3232")
    const collidingSourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3231")
    const sourcePointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3233")
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3234"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const candidate = {
      kind: "point" as const,
      label: "Layout · Point 1",
      sourceSketchId,
      sourcePointId,
      world: [5, 6, 0] as const,
      x: 5,
      y: 6,
    }
    const collidingCandidate = {
      ...candidate,
      label: "Other layout · Point 1",
      sourceSketchId: collidingSourceSketchId,
      world: [50, 60, 0] as const,
      x: 50,
      y: 60,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalContextGeometry: [candidate, collidingCandidate],
      externalPointCandidates: [candidate, collidingCandidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, candidate)

    fireEvent.pointerMove(drawing, { ...pointer, shiftKey: true })

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(document.querySelector("[data-sketch-inference]")).toBeNull()
    expect(document.querySelector("[data-sketch-external-inference-label]")).toBeNull()

    fireEvent.pointerMove(drawing, pointer)

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(document.querySelector('[data-sketch-inference="coincident"]')).toBeTruthy()
    expect(
      document.querySelector('[data-sketch-external-inference-source="Layout · Point 1"]'),
    ).toBeTruthy()
    expect(document.querySelector("[data-sketch-external-inference-label]")?.textContent).toBe(
      "External inference · Layout · Point 1",
    )

    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const localPoint = updated.entities.find((entity) => entity.type === "point")
    expect(reference?.kind).toBe("point")
    if (reference?.kind !== "point" || !localPoint) {
      throw new Error("Wake-up must create one point reference and one local point.")
    }
    expect(reference.sourceSketchId).toBe(sourceSketchId)
    expect(localPoint.id).not.toBe(reference.projectedPointId)
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "coincident",
        firstPointId: localPoint.id,
        secondPointId: reference.projectedPointId,
      }),
    )
  })

  it("highlights the reusable authored point for coincident inference", () => {
    const sourcePoint = sketchEntitiesOfType(sketch, "point")[0]
    if (!sourcePoint) throw new Error("The coincident fixture requires a point.")
    const target: SketchRecord = {
      ...sketch,
      entities: [sourcePoint],
      constraints: [],
      externalReferences: [],
    }
    renderViewport({
      draft: target,
      editorTool: "point",
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)

    fireEvent.pointerMove(drawing, clientPointForSketch(drawing, sourcePoint))

    expect(document.querySelector('[data-sketch-inference="coincident"]')).toBeTruthy()
    expect(
      document.querySelector(`[data-sketch-inference-source="${sourcePoint.id}"]`),
    ).toBeTruthy()
  })

  it("previews and persists point-to-point horizontal alignment", () => {
    const sourcePoint = sketchEntitiesOfType(sketch, "point")[0]
    if (!sourcePoint) throw new Error("The alignment fixture requires a point.")
    const target: SketchRecord = {
      ...sketch,
      entities: [sourcePoint],
      constraints: [],
      externalReferences: [],
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: sourcePoint.x + 20, y: sourcePoint.y + 0.2 })

    fireEvent.pointerMove(drawing, { ...pointer, shiftKey: true })
    expect(document.querySelector('[data-sketch-inference="horizontal-alignment"]')).toBeNull()
    expect(document.querySelector("[data-sketch-inference-source]")).toBeNull()
    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="horizontal-alignment"]')).toBeTruthy()
    expect(
      document.querySelector(`[data-sketch-inference-source="${sourcePoint.id}"]`),
    ).toBeTruthy()
    expect(
      document.querySelector('[data-sketch-inference-guide="horizontal-alignment"]'),
    ).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const createdPoint = sketchEntitiesOfType(updated, "point").find(
      (entity) => entity.id !== sourcePoint.id,
    )
    if (!createdPoint) throw new Error("Point alignment must create a new point.")
    expect(createdPoint.y).toBe(sourcePoint.y)
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "horizontal-points",
        firstPointId: createdPoint.id,
        secondPointId: sourcePoint.id,
      }),
    )
  })

  it("wakes an earlier sketch line and commits one associative point-on-line relation", () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3235")
    const collidingSourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3230")
    const sourceLineId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3236")
    const sourceStartPointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3237")
    const sourceEndPointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3238")
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3239"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const candidate = {
      kind: "line" as const,
      label: "Layout · Line 1",
      sourceSketchId,
      sourceLineId,
      sourceStartPointId,
      sourceEndPointId,
      start: { world: [0, 4, 0] as const, x: 0, y: 4 },
      end: { world: [20, 4, 0] as const, x: 20, y: 4 },
    }
    const collidingCandidate = {
      ...candidate,
      label: "Other layout · Line 1",
      sourceSketchId: collidingSourceSketchId,
      start: { world: [0, 40, 0] as const, x: 0, y: 40 },
      end: { world: [20, 40, 0] as const, x: 20, y: 40 },
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalContextGeometry: [candidate, collidingCandidate],
      externalPointCandidates: [candidate, collidingCandidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: 4, y: 4 })

    fireEvent.pointerMove(drawing, pointer)

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(document.querySelector('[data-sketch-inference="point-on-line"]')).toBeTruthy()
    expect(
      document.querySelector('[data-sketch-external-inference-source="Layout · Line 1"]'),
    ).toBeTruthy()

    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const localPoint = updated.entities.find((entity) => entity.type === "point")
    expect(reference?.kind).toBe("line")
    if (reference?.kind !== "line" || !localPoint) {
      throw new Error("Wake-up must create one line reference and one local point.")
    }
    expect(reference.sourceSketchId).toBe(sourceSketchId)
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "point-on-line",
        pointId: localPoint.id,
        lineId: reference.projectedLineId,
      }),
    )
  })

  it("wakes an earlier sketch circle without duplicating it before point placement", () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3276")
    const sourceCircleId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3277")
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3278"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const candidate = {
      closed: true,
      kind: "curve" as const,
      label: "Layout · Circle 1",
      points: [
        { world: [5, 0, 0] as const, x: 5, y: 0 },
        { world: [0, 5, 0] as const, x: 0, y: 5 },
        { world: [-5, 0, 0] as const, x: -5, y: 0 },
        { world: [0, -5, 0] as const, x: 0, y: -5 },
        { world: [5, 0, 0] as const, x: 5, y: 0 },
      ],
      projectedGeometry: { points: [{ x: 0, y: 0 }], radius: 5, type: "circle" as const },
      projectedType: "circle" as const,
      sourceEntityId: sourceCircleId,
      sourceSketchId,
      sourceType: "circle" as const,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalContextGeometry: [candidate],
      externalPointCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: 4.8, y: 1.4 })

    fireEvent.pointerMove(drawing, { ...pointer, shiftKey: true })
    expect(document.querySelector("[data-sketch-inference]")).toBeNull()
    fireEvent.pointerMove(drawing, pointer)

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(document.querySelector('[data-sketch-inference="quadrant"]')).toBeTruthy()
    expect(
      document.querySelector('[data-sketch-external-inference-source="Layout · Circle 1"]'),
    ).toBeTruthy()
    expect(document.querySelectorAll('[data-sketch-context-curve-type="circle"]')).toHaveLength(1)

    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const localPoint = updated.entities.find((entity) => entity.type === "point")
    expect(updated.externalReferences).toHaveLength(1)
    expect(reference?.kind).toBe("curve")
    if (reference?.kind !== "curve" || !localPoint) {
      throw new Error("Curve wake-up must create one curve reference and one local point.")
    }
    expect(reference.sourceSketchId).toBe(sourceSketchId)
    expect(reference.sourceEntityId).toBe(sourceCircleId)
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "point-on-curve",
        pointId: localPoint.id,
        curveId: reference.projectedEntityId,
      }),
    )
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "horizontal-points",
        firstPointId: localPoint.id,
        secondPointId: reference.projectedPointIds[0],
      }),
    )
  })

  it("wakes an earlier sketch ellipse quadrant as one stable reference", () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32a1")
    const sourceEllipseId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32a2")
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32a3"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const candidate = {
      closed: true,
      kind: "curve" as const,
      label: "Layout · Ellipse 1",
      points: [
        { world: [8, 0, 0] as const, x: 8, y: 0 },
        { world: [0, 4, 0] as const, x: 0, y: 4 },
        { world: [-8, 0, 0] as const, x: -8, y: 0 },
        { world: [0, -4, 0] as const, x: 0, y: -4 },
      ],
      projectedGeometry: {
        points: [
          { x: 0, y: 0 },
          { x: 8, y: 0 },
          { x: 0, y: 4 },
        ],
        type: "ellipse" as const,
      },
      projectedType: "ellipse" as const,
      sourceEntityId: sourceEllipseId,
      sourceSketchId,
      sourceType: "ellipse" as const,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalContextGeometry: [candidate],
      externalPointCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: -8.2, y: 0.1 })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="quadrant"]')).toBeTruthy()
    expect(
      document.querySelector('[data-sketch-external-inference-source="Layout · Ellipse 1"]'),
    ).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const localPoint = updated.entities.find((entity) => entity.type === "point")
    expect(updated.externalReferences).toHaveLength(1)
    expect(reference).toMatchObject({
      kind: "curve",
      projectedType: "ellipse",
      sourceEntityId: sourceEllipseId,
      sourceSketchId,
    })
    if (reference?.kind !== "curve" || !localPoint) {
      throw new Error("Ellipse wake-up must create one curve reference and one local point.")
    }
    expect(updated.constraints).toEqual([
      expect.objectContaining({
        type: "ellipse-quadrant",
        pointId: localPoint.id,
        ellipseId: reference.projectedEntityId,
        axis: "primary",
        side: "negative",
      }),
    ])
  })

  it("wakes an earlier sketch ellipse perimeter as one exact associative relation", () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32b1")
    const sourceEllipseId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32b2")
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32b3"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const candidate = {
      closed: true,
      kind: "curve" as const,
      label: "Layout · Ellipse 1",
      points: [
        { world: [8, 0, 0] as const, x: 8, y: 0 },
        { world: [0, 4, 0] as const, x: 0, y: 4 },
        { world: [-8, 0, 0] as const, x: -8, y: 0 },
        { world: [0, -4, 0] as const, x: 0, y: -4 },
      ],
      projectedGeometry: {
        points: [
          { x: 0, y: 0 },
          { x: 8, y: 0 },
          { x: 0, y: 4 },
        ],
        type: "ellipse" as const,
      },
      projectedType: "ellipse" as const,
      sourceEntityId: sourceEllipseId,
      sourceSketchId,
      sourceType: "ellipse" as const,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalContextGeometry: [candidate],
      externalPointCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, {
      x: 8 / Math.sqrt(2),
      y: 4 / Math.sqrt(2),
    })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="point-on-curve"]')).toBeTruthy()
    expect(
      document.querySelector('[data-sketch-external-inference-source="Layout · Ellipse 1"]'),
    ).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const localPoint = updated.entities.find((entity) => entity.type === "point")
    expect(updated.externalReferences).toHaveLength(1)
    if (reference?.kind !== "curve" || !localPoint) {
      throw new Error("Ellipse wake-up must create one curve reference and one local point.")
    }
    expect(updated.constraints).toEqual([
      expect.objectContaining({
        type: "point-on-ellipse",
        pointId: localPoint.id,
        ellipseId: reference.projectedEntityId,
      }),
    ])
  })

  it("wakes only the bounded sweep of an earlier sketch elliptical arc", () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32c1")
    const sourceArcId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32c2")
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32c3"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const candidate = {
      closed: false,
      kind: "curve" as const,
      label: "Layout · Elliptical arc 1",
      points: [
        { x: 10, y: 0 },
        { x: 10 / Math.sqrt(2), y: 5 / Math.sqrt(2) },
        { x: 0, y: 5 },
      ].map((point) => ({ ...point, world: [point.x, point.y, 0] as const })),
      projectedGeometry: {
        points: [
          { x: 0, y: 0 },
          { x: 10, y: 0 },
          { x: 0, y: 5 },
          { x: 10, y: 0 },
          { x: 0, y: 5 },
        ],
        type: "elliptical-arc" as const,
      },
      projectedType: "elliptical-arc" as const,
      sourceEntityId: sourceArcId,
      sourceSketchId,
      sourceType: "elliptical-arc" as const,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalContextGeometry: [candidate],
      externalPointCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const outside = clientPointForSketch(drawing, { x: -10, y: 0 })
    fireEvent.pointerMove(drawing, outside)
    expect(document.querySelector('[data-sketch-inference="point-on-curve"]')).toBeNull()

    const inside = clientPointForSketch(drawing, {
      x: 10 / Math.sqrt(2),
      y: 5 / Math.sqrt(2),
    })
    fireEvent.pointerMove(drawing, inside)
    expect(document.querySelector('[data-sketch-inference="point-on-curve"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, inside)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const localPoint = updated.entities.find((entity) => entity.type === "point")
    expect(reference).toMatchObject({
      kind: "curve",
      projectedType: "elliptical-arc",
      sourceEntityId: sourceArcId,
      sourceSketchId,
    })
    if (reference?.kind !== "curve" || !localPoint) {
      throw new Error("Elliptical-arc wake-up must create one reference and one local point.")
    }
    expect(reference.projectedPointIds).toHaveLength(5)
    expect(updated.constraints).toEqual([
      expect.objectContaining({
        type: "point-on-elliptical-arc",
        pointId: localPoint.id,
        ellipticalArcId: reference.projectedEntityId,
      }),
    ])
  })

  it("wakes only the bounded positive sweep of an earlier sketch arc", () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3282")
    const sourceArcId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3283")
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3284"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const anglePoint = (degrees: number) => {
      const radians = (degrees * Math.PI) / 180
      return { x: Math.cos(radians) * 10, y: Math.sin(radians) * 10 }
    }
    const start = anglePoint(350)
    const middle = anglePoint(0)
    const end = anglePoint(10)
    const candidate = {
      closed: false,
      kind: "curve" as const,
      label: "Layout · Arc 1",
      points: [start, middle, end].map((point) => ({
        ...point,
        world: [point.x, point.y, 0] as const,
      })),
      projectedGeometry: { points: [{ x: 0, y: 0 }, start, end], type: "arc" as const },
      projectedType: "arc" as const,
      sourceEntityId: sourceArcId,
      sourceSketchId,
      sourceType: "arc" as const,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalContextGeometry: [candidate],
      externalPointCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)

    fireEvent.pointerMove(drawing, clientPointForSketch(drawing, { x: 0, y: 10 }))
    expect(document.querySelector('[data-sketch-inference="point-on-curve"]')).toBeNull()

    const pointer = clientPointForSketch(drawing, { x: 10.4, y: 0.2 })
    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="midpoint"]')).toBeTruthy()
    expect(
      document.querySelector('[data-sketch-external-inference-source="Layout · Arc 1"]'),
    ).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const localPoint = updated.entities.find((entity) => entity.type === "point")
    expect(reference).toMatchObject({
      kind: "curve",
      projectedType: "arc",
      sourceEntityId: sourceArcId,
      sourceSketchId,
    })
    if (reference?.kind !== "curve" || !localPoint) {
      throw new Error("Arc wake-up must create one curve reference and one local point.")
    }
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "arc-midpoint",
        pointId: localPoint.id,
        arcId: reference.projectedEntityId,
      }),
    )
  })

  it("defers circle wake-up materialization until a line placement commits", () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3279")
    const sourceCircleId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3280")
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3281"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const candidate = {
      closed: true,
      kind: "curve" as const,
      label: "Layout · Circle 1",
      points: [
        { world: [5, 0, 0] as const, x: 5, y: 0 },
        { world: [0, 5, 0] as const, x: 0, y: 5 },
        { world: [-5, 0, 0] as const, x: -5, y: 0 },
        { world: [0, -5, 0] as const, x: 0, y: -5 },
        { world: [5, 0, 0] as const, x: 5, y: 0 },
      ],
      projectedGeometry: { points: [{ x: 0, y: 0 }], radius: 5, type: "circle" as const },
      projectedType: "circle" as const,
      sourceEntityId: sourceCircleId,
      sourceSketchId,
      sourceType: "circle" as const,
    }
    const endCandidate = {
      ...candidate,
      label: "Layout · Circle 2",
      points: [
        { world: [24, 8, 0] as const, x: 24, y: 8 },
        { world: [20, 12, 0] as const, x: 20, y: 12 },
        { world: [16, 8, 0] as const, x: 16, y: 8 },
        { world: [20, 4, 0] as const, x: 20, y: 4 },
        { world: [24, 8, 0] as const, x: 24, y: 8 },
      ],
      projectedGeometry: { points: [{ x: 20, y: 8 }], radius: 4, type: "circle" as const },
      sourceEntityId: sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3290"),
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "line",
      externalContextGeometry: [candidate, endCandidate],
      externalPointCandidates: [candidate, endCandidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const start = clientPointForSketch(drawing, { x: 5, y: 0 })

    fireEvent.pointerMove(drawing, start)
    expect(document.querySelector('[data-sketch-inference="quadrant"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, start)

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(document.querySelector('[data-sketch-preview-tool="line"]')).toBeTruthy()

    const end = clientPointForSketch(drawing, { x: 24, y: 8 })
    fireEvent.pointerMove(drawing, end)
    expect(document.querySelector('[data-sketch-inference="quadrant"]')).toBeTruthy()
    expect(
      document.querySelector('[data-sketch-external-inference-source="Layout · Circle 2"]'),
    ).toBeTruthy()
    fireEvent.pointerDown(drawing, end)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const references = updated.externalReferences?.filter((reference) => reference.kind === "curve")
    const line = updated.entities.find((entity) => entity.type === "line")
    expect(references).toHaveLength(2)
    if (!references || !line) {
      throw new Error("Committed line must retain both woken external curve endpoints.")
    }
    const startReference = references.find(
      (reference) => reference.sourceEntityId === sourceCircleId,
    )
    const endReference = references.find(
      (reference) => reference.sourceEntityId === endCandidate.sourceEntityId,
    )
    expect(updated.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "point-on-curve",
          pointId: line.startPointId,
          curveId: startReference?.projectedEntityId,
        }),
        expect.objectContaining({
          type: "point-on-curve",
          pointId: line.endPointId,
          curveId: endReference?.projectedEntityId,
        }),
        expect.objectContaining({
          type: "horizontal-points",
          firstPointId: line.startPointId,
          secondPointId: startReference?.projectedPointIds[0],
        }),
        expect.objectContaining({
          type: "horizontal-points",
          firstPointId: line.endPointId,
          secondPointId: endReference?.projectedPointIds[0],
        }),
      ]),
    )
  })

  it("materializes both source sketches when colliding line IDs wake an intersection", () => {
    const firstSourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3250")
    const secondSourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3251")
    const sharedSourceLineId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3252")
    const firstEndpointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3253")
    const secondEndpointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3254")
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3255"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const horizontal = {
      kind: "line" as const,
      label: "Horizontal layout · Line 1",
      sourceSketchId: firstSourceSketchId,
      sourceLineId: sharedSourceLineId,
      sourceStartPointId: firstEndpointId,
      sourceEndPointId: secondEndpointId,
      start: { world: [0, 5, 0] as const, x: 0, y: 5 },
      end: { world: [10, 5, 0] as const, x: 10, y: 5 },
    }
    const vertical = {
      ...horizontal,
      label: "Vertical layout · Line 1",
      sourceSketchId: secondSourceSketchId,
      start: { world: [5, 0, 0] as const, x: 5, y: 0 },
      end: { world: [5, 10, 0] as const, x: 5, y: 10 },
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalContextGeometry: [horizontal, vertical],
      externalPointCandidates: [horizontal, vertical],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const intersection = clientPointForSketch(drawing, { x: 5, y: 5 })

    fireEvent.pointerMove(drawing, intersection)

    expect(document.querySelector('[data-sketch-inference="intersection"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, intersection)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const references = updated.externalReferences?.filter((reference) => reference.kind === "line")
    const localPoint = updated.entities.find((entity) => entity.type === "point")
    expect(references).toHaveLength(2)
    expect(new Set(references?.map(({ sourceSketchId }) => sourceSketchId))).toEqual(
      new Set([firstSourceSketchId, secondSourceSketchId]),
    )
    if (!localPoint || !references) {
      throw new Error("Intersection wake-up must create one local point and two references.")
    }
    expect(
      updated.constraints.filter(
        (constraint) => constraint.type === "point-on-line" && constraint.pointId === localPoint.id,
      ),
    ).toEqual(
      expect.arrayContaining(
        references.map((reference) =>
          expect.objectContaining({ lineId: reference.projectedLineId }),
        ),
      ),
    )
  })

  it("highlights both authored lines for an intersection inference", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const withHorizontal = appendSketchLine(emptySketch, {
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b259"),
      start: { kind: "new", point: { x: -10, y: 0 } },
      end: { kind: "new", point: { x: 10, y: 0 } },
    }).sketch
    const crossingSketch = appendSketchLine(withHorizontal, {
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b25a"),
      start: { kind: "new", point: { x: 0, y: -10 } },
      end: { kind: "new", point: { x: 0, y: 10 } },
    }).sketch
    const sourceLines = sketchEntitiesOfType(crossingSketch, "line")
    renderViewport({
      draft: crossingSketch,
      editorTool: "point",
      sketch: crossingSketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const intersection = clientPointForSketch(drawing, { x: 0.1, y: 0.1 })

    fireEvent.pointerMove(drawing, intersection)

    expect(document.querySelector('[data-sketch-inference="intersection"]')).toBeTruthy()
    expect(
      sourceLines.every(({ id }) =>
        document.querySelector(`[data-sketch-inference-source="${id}"]`),
      ),
    ).toBe(true)
  })

  it("defers point wake-up materialization until a line placement commits", () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3240")
    const sourcePointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3241")
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3242"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const candidate = {
      kind: "point" as const,
      label: "Layout · Endpoint",
      sourceSketchId,
      sourcePointId,
      world: [5, 6, 0] as const,
      x: 5,
      y: 6,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "line",
      externalContextGeometry: [candidate],
      externalPointCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const start = clientPointForSketch(drawing, candidate)

    fireEvent.pointerMove(drawing, start)
    fireEvent.pointerDown(drawing, start)

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(document.querySelector('[data-sketch-preview-tool="line"]')).toBeTruthy()

    const end = clientPointForSketch(drawing, { x: 18, y: 14 })
    fireEvent.pointerMove(drawing, end)
    fireEvent.pointerDown(drawing, end)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const line = updated.entities.find((entity) => entity.type === "line")
    expect(reference?.kind).toBe("point")
    if (reference?.kind !== "point" || !line) {
      throw new Error("Committed line must retain its woken external endpoint.")
    }
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "coincident",
        firstPointId: line.startPointId,
        secondPointId: reference.projectedPointId,
      }),
    )
  })

  it("wakes a coplanar model vertex, suppresses with Shift, and persists one stable reference", () => {
    const target = { ...sketch, id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3212") }
    const featureId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3214")
    const candidate = {
      candidateId: "coplanar-vertex",
      featureId,
      kind: "model-point" as const,
      label: "Box 1 · Vertex 1",
      position: [5, 6, 0] as const,
      reference: {
        schemaVersion: 0 as const,
        featureId,
        kind: "vertex" as const,
        semanticRole: "box.vertex.min-min-min",
        signature: {
          kind: "vertex" as const,
          geometryClass: "POINT" as const,
          measure: 0,
          centroid: [5, 6, 0] as [number, number, number],
          bounds: {
            min: [5, 6, 0] as [number, number, number],
            max: [5, 6, 0] as [number, number, number],
          },
          boundaryCount: 0,
          adjacentGeometryClasses: [],
        },
      },
      x: 5,
      y: 6,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalModelCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, candidate)
    fireEvent.pointerMove(drawing, { ...pointer, shiftKey: true })
    expect(document.querySelector("[data-sketch-model-inference-highlight]")).toBeNull()
    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector("[data-sketch-model-inference-highlight]")).toBeTruthy()
    expect(screen.getByText("External inference · Box 1 · Vertex 1")).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    expect(updated.externalReferences).toHaveLength(1)
    expect(updated.externalReferences?.[0]).toMatchObject({
      kind: "model-point",
      reference: candidate.reference,
    })
    expect(updated.constraints).toContainEqual(expect.objectContaining({ type: "coincident" }))
    expect(JSON.stringify(updated)).not.toContain("candidateId")
  })

  it("wakes a coplanar model edge and persists one point-on-line relation", () => {
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3217"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const featureId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3218")
    const candidate = {
      candidateId: "coplanar-edge",
      coplanar: true,
      featureId,
      kind: "model-line" as const,
      label: "Box 1 · Edge 1",
      reference: {
        schemaVersion: 0 as const,
        featureId,
        kind: "edge" as const,
        semanticRole: "box.edge.x.y-min.z-min",
        signature: {
          kind: "edge" as const,
          geometryClass: "LINE" as const,
          measure: 20,
          centroid: [10, 4, 0] as [number, number, number],
          bounds: {
            min: [0, 4, 0] as [number, number, number],
            max: [20, 4, 0] as [number, number, number],
          },
          direction: [1, 0, 0] as [number, number, number],
          directionMode: "axis" as const,
          boundaryCount: 2,
          adjacentGeometryClasses: ["PLANE", "PLANE"],
        },
      },
      start: { world: [0, 4, 0] as const, x: 0, y: 4 },
      end: { world: [20, 4, 0] as const, x: 20, y: 4 },
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalModelCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: 5, y: 4 })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="point-on-line"]')).toBeTruthy()
    expect(
      document.querySelector("[data-sketch-model-inference-highlight] line")?.textContent,
    ).toBe("Box 1 · Edge 1")
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const localPoint = updated.entities.find((entity) => entity.type === "point")
    expect(reference?.kind).toBe("model-line")
    if (reference?.kind !== "model-line" || !localPoint) {
      throw new Error("Model-edge wake-up must create one line reference and one local point.")
    }
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "point-on-line",
        pointId: localPoint.id,
        lineId: reference.projectedLineId,
      }),
    )
    expect(JSON.stringify(updated)).not.toContain("candidateId")
  })

  it("wakes an exact coplanar model circle and persists one point-on-curve relation", () => {
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3291"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const candidate = coplanarModelCircleCandidate("0195b5ac-b220-7a2c-8c33-67a36a7f3292")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalModelCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: 5.3, y: 0.2 })

    fireEvent.pointerMove(drawing, { ...pointer, shiftKey: true })
    expect(document.querySelector("[data-sketch-model-inference-highlight]")).toBeNull()
    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="quadrant"]')).toBeTruthy()
    expect(
      document.querySelector("[data-sketch-model-inference-highlight]")?.getAttribute("aria-label"),
    ).toBe(candidate.label)
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const localPoint = updated.entities.find((entity) => entity.type === "point")
    expect(reference).toMatchObject({ kind: "model-curve", reference: candidate.reference })
    if (reference?.kind !== "model-curve" || !localPoint) {
      throw new Error("Model-curve wake-up must create one curve reference and one local point.")
    }
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "point-on-curve",
        pointId: localPoint.id,
        curveId: reference.projectedEntityId,
      }),
    )
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "horizontal-points",
        firstPointId: localPoint.id,
        secondPointId: reference.projectedPointIds[0],
      }),
    )
    expect(JSON.stringify(updated)).not.toContain("candidateId")
  })

  it("wakes an exact coplanar model arc and persists one arc midpoint relation", () => {
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3293"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const featureId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3294")
    const start = { x: 10, y: 0 }
    const midpoint = { x: Math.SQRT1_2 * 10, y: Math.SQRT1_2 * 10 }
    const end = { x: 0, y: 10 }
    const candidate = {
      candidateId: "coplanar-arc-edge",
      coplanar: true,
      featureId,
      kind: "model-curve" as const,
      label: "Revolve 1 · Arc edge 1",
      passiveEligible: true,
      points: [start, midpoint, end].map((point) => ({
        ...point,
        world: [point.x, point.y, 0] as [number, number, number],
      })),
      projectedGeometry: {
        points: [{ x: 0, y: 0 }, start, end],
        type: "arc" as const,
      },
      projectedType: "arc" as const,
      reference: {
        schemaVersion: 0 as const,
        featureId,
        kind: "edge" as const,
        semanticRole: "revolve.edge.arc.start",
        signature: {
          kind: "edge" as const,
          geometryClass: "CIRCLE" as const,
          measure: Math.PI * 5,
          centroid: [Math.SQRT1_2 * 10, Math.SQRT1_2 * 10, 0] as [number, number, number],
          bounds: {
            min: [0, 0, 0] as [number, number, number],
            max: [10, 10, 0] as [number, number, number],
          },
          boundaryCount: 2,
          adjacentGeometryClasses: ["PLANE"],
        },
      },
      sourceType: "arc" as const,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalModelCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: 7.2, y: 7.2 })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="midpoint"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const localPoint = updated.entities.find((entity) => entity.type === "point")
    expect(updated.externalReferences).toHaveLength(1)
    expect(reference).toMatchObject({ kind: "model-curve", reference: candidate.reference })
    if (reference?.kind !== "model-curve" || !localPoint) {
      throw new Error("Model arc midpoint wake-up must persist one curve reference and point.")
    }
    expect(updated.constraints).toEqual([
      expect.objectContaining({
        type: "arc-midpoint",
        pointId: localPoint.id,
        arcId: reference.projectedEntityId,
      }),
    ])
    expect(JSON.stringify(updated)).not.toContain("candidateId")
  })

  it("wakes a model-circle center for Point and persists its stable point", () => {
    const { candidate, drawing, onDraftChange } = renderModelCurveCenterWakeup(
      "point",
      "0195b5ac-b220-7a2c-8c33-67a36a7f3295",
      "0195b5ac-b220-7a2c-8c33-67a36a7f3296",
    )
    const center = clientPointForSketch(drawing, { x: 0.2, y: 0.1 })

    fireEvent.pointerMove(drawing, { ...center, shiftKey: true })
    expect(document.querySelector('[data-sketch-inference="coincident"]')).toBeNull()
    fireEvent.pointerMove(drawing, center)
    expect(document.querySelector('[data-sketch-inference="coincident"]')).toBeTruthy()
    expect(document.querySelector("[data-sketch-model-inference-highlight]")).toBeTruthy()
    fireEvent.pointerDown(drawing, center)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const localPoint = requiredSketchEntity(updated, "point")
    expectModelCurveCenterRelation(updated, candidate, localPoint.id)
  })

  it("persists point alignment to a passively woken model-circle center", () => {
    const { candidate, drawing, onDraftChange } = renderModelCurveCenterWakeup(
      "point",
      "0195b5ac-b220-7a2c-8c33-67a36a7f3299",
      "0195b5ac-b220-7a2c-8c33-67a36a7f329a",
    )
    const pointer = clientPointForSketch(drawing, { x: 20, y: 0.2 })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="horizontal-alignment"]')).toBeTruthy()
    expect(document.querySelector("[data-sketch-model-inference-highlight]")).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.find(({ kind }) => kind === "model-curve")
    const localPoint = requiredSketchEntity(updated, "point")
    expect(reference).toMatchObject({ kind: "model-curve", reference: candidate.reference })
    if (reference?.kind !== "model-curve") {
      throw new Error("Point alignment must persist the model curve center reference.")
    }
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "horizontal-points",
        firstPointId: localPoint.id,
        secondPointId: reference.projectedPointIds[0],
      }),
    )
  })

  it("keeps a model-circle center provisional until Line commits", () => {
    const { candidate, drawing, onDraftChange } = renderModelCurveCenterWakeup(
      "line",
      "0195b5ac-b220-7a2c-8c33-67a36a7f3297",
      "0195b5ac-b220-7a2c-8c33-67a36a7f3298",
    )
    const center = clientPointForSketch(drawing, { x: 0.2, y: 0.1 })
    fireEvent.pointerMove(drawing, center)
    fireEvent.pointerDown(drawing, center)
    expect(onDraftChange).not.toHaveBeenCalled()

    const end = clientPointForSketch(drawing, { x: 12, y: 8 })
    fireEvent.pointerMove(drawing, end)
    fireEvent.pointerDown(drawing, end)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const line = requiredSketchEntity(updated, "line")
    expectModelCurveCenterRelation(updated, candidate, line.startPointId)
  })

  it("excludes non-coplanar curves and wakes a coplanar model ellipse quadrant", () => {
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3293"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const featureId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3294")
    const base = {
      candidateId: "non-coplanar-circular-edge",
      coplanar: false,
      featureId,
      kind: "model-curve" as const,
      label: "Cylinder 1 · Circular edge 1",
      passiveEligible: true,
      points: [
        { world: [5, 0, 2] as const, x: 5, y: 0 },
        { world: [0, 5, 2] as const, x: 0, y: 5 },
      ],
      projectedGeometry: { points: [{ x: 0, y: 0 }], radius: 5, type: "circle" as const },
      projectedType: "circle" as const,
      reference: {
        schemaVersion: 0 as const,
        featureId,
        kind: "edge" as const,
        semanticRole: "primitive.cylinder.edge.end",
        signature: {
          kind: "edge" as const,
          geometryClass: "CIRCLE" as const,
          measure: Math.PI * 10,
          centroid: [0, 0, 2] as [number, number, number],
          bounds: {
            min: [-5, -5, 2] as [number, number, number],
            max: [5, 5, 2] as [number, number, number],
          },
          boundaryCount: 0,
          adjacentGeometryClasses: ["CYLINDRE", "PLANE"],
        },
      },
      sourceType: "circle" as const,
    }
    const ellipse = {
      ...base,
      candidateId: "elliptical-projection",
      coplanar: true,
      projectedGeometry: {
        points: [
          { x: 0, y: 0 },
          { x: 5, y: 0 },
          { x: 0, y: 3 },
        ],
        type: "ellipse" as const,
      },
      projectedType: "ellipse" as const,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalModelCandidates: [base, ellipse],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: 5, y: 0 })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="quadrant"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const localPoint = requiredSketchEntity(updated, "point")
    expect(updated.externalReferences).toHaveLength(1)
    expect(reference).toMatchObject({ kind: "model-curve", projectedType: "ellipse" })
    if (reference?.kind !== "model-curve") {
      throw new Error("Model ellipse wake-up must persist one stable model curve reference.")
    }
    expect(updated.constraints).toEqual([
      expect.objectContaining({
        type: "ellipse-quadrant",
        pointId: localPoint.id,
        ellipseId: reference.projectedEntityId,
        axis: "primary",
        side: "positive",
      }),
    ])
  })

  it("wakes an exact bounded model elliptical-arc perimeter", () => {
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f329b"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const featureId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f329c")
    const candidate = {
      candidateId: "elliptical-arc-edge",
      coplanar: true,
      featureId,
      kind: "model-curve" as const,
      label: "Extrusion 1 · Elliptical arc edge 1",
      passiveEligible: true,
      points: [
        { world: [10, 0, 0] as const, x: 10, y: 0 },
        { world: [0, 5, 0] as const, x: 0, y: 5 },
        { world: [-10, 0, 0] as const, x: -10, y: 0 },
      ],
      projectedGeometry: {
        points: [
          { x: 0, y: 0 },
          { x: 10, y: 0 },
          { x: 0, y: 5 },
          { x: 10, y: 0 },
          { x: -10, y: 0 },
        ],
        type: "elliptical-arc" as const,
      },
      projectedType: "elliptical-arc" as const,
      reference: {
        schemaVersion: 0 as const,
        featureId,
        kind: "edge" as const,
        semanticRole: "extrusion.cap.end.curve.elliptical-arc",
        signature: {
          kind: "edge" as const,
          geometryClass: "ELLIPSE" as const,
          measure: 24.22,
          centroid: [0, 2.5, 0] as [number, number, number],
          bounds: {
            min: [-10, 0, 0] as [number, number, number],
            max: [10, 5, 0] as [number, number, number],
          },
          boundaryCount: 2,
          adjacentGeometryClasses: ["PLANE"],
        },
      },
      sourceType: "elliptical-arc" as const,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "point",
      externalModelCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, {
      x: 10 / Math.sqrt(2),
      y: 5 / Math.sqrt(2),
    })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="point-on-curve"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const localPoint = requiredSketchEntity(updated, "point")
    expect(reference).toMatchObject({
      kind: "model-curve",
      projectedType: "elliptical-arc",
      sourceType: "elliptical-arc",
    })
    if (reference?.kind !== "model-curve") {
      throw new Error("Model elliptical-arc wake-up must persist one stable model curve reference.")
    }
    expect(reference.projectedPointIds).toHaveLength(5)
    expect(updated.constraints).toEqual([
      expect.objectContaining({
        type: "point-on-elliptical-arc",
        pointId: localPoint.id,
        ellipticalArcId: reference.projectedEntityId,
      }),
    ])
  })

  it("defers a model-vertex reference until the line segment commits", () => {
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3219"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const featureId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3220")
    const candidate = {
      candidateId: "line-start-vertex",
      coplanar: true,
      featureId,
      kind: "model-point" as const,
      label: "Box 1 · Vertex 1",
      position: [5, 6, 0] as const,
      reference: {
        schemaVersion: 0 as const,
        featureId,
        kind: "vertex" as const,
        semanticRole: "box.vertex.min-min-min",
        signature: {
          kind: "vertex" as const,
          geometryClass: "POINT" as const,
          measure: 0,
          centroid: [5, 6, 0] as [number, number, number],
          bounds: {
            min: [5, 6, 0] as [number, number, number],
            max: [5, 6, 0] as [number, number, number],
          },
          boundaryCount: 0,
          adjacentGeometryClasses: [],
        },
      },
      x: 5,
      y: 6,
    }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "line",
      externalModelCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const start = clientPointForSketch(drawing, candidate)

    fireEvent.pointerMove(drawing, start)
    fireEvent.pointerDown(drawing, start)
    expect(onDraftChange).not.toHaveBeenCalled()

    const end = clientPointForSketch(drawing, { x: 18, y: 14 })
    fireEvent.pointerMove(drawing, end)
    fireEvent.pointerDown(drawing, end)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    const line = updated.entities.find((entity) => entity.type === "line")
    expect(reference?.kind).toBe("model-point")
    if (reference?.kind !== "model-point" || !line) {
      throw new Error("Committed line must retain its woken model endpoint.")
    }
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "coincident",
        firstPointId: line.startPointId,
        secondPointId: reference.projectedPointId,
      }),
    )
  })

  it("keeps a non-coplanar model vertex out of inference but available through Use", () => {
    const target: SketchRecord = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3221"),
      entities: [],
      constraints: [],
      externalReferences: [],
    }
    const featureId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3222")
    const candidate = {
      candidateId: "non-coplanar-vertex",
      coplanar: false,
      featureId,
      kind: "model-point" as const,
      label: "Box 1 · Vertex 8",
      position: [5, 6, 20] as const,
      reference: {
        schemaVersion: 0 as const,
        featureId,
        kind: "vertex" as const,
        semanticRole: "box.vertex.max-max-max",
        signature: {
          kind: "vertex" as const,
          geometryClass: "POINT" as const,
          measure: 0,
          centroid: [5, 6, 20] as [number, number, number],
          bounds: {
            min: [5, 6, 20] as [number, number, number],
            max: [5, 6, 20] as [number, number, number],
          },
          boundaryCount: 0,
          adjacentGeometryClasses: [],
        },
      },
      x: 5,
      y: 6,
    }
    const view = renderViewport({
      draft: target,
      editorTool: "point",
      externalModelCandidates: [candidate],
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    fireEvent.pointerMove(drawing, clientPointForSketch(drawing, candidate))

    expect(document.querySelector("[data-sketch-inference]")).toBeNull()
    expect(document.querySelector("[data-sketch-model-inference-highlight]")).toBeNull()

    view.rerender(
      viewportElement({
        draft: target,
        editorTool: "use",
        externalModelCandidates: [candidate],
        sketch: target,
        solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      }),
    )
    expect(
      document.querySelector('[data-sketch-available-external-geometry-id="non-coplanar-vertex"]'),
    ).toBeTruthy()
  })

  it("uses a model vertex directly from the normal sketch drawing", () => {
    const target = { ...sketch, id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3213") }
    const sourceFeatureId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3214")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "use",
      externalModelCandidates: [
        {
          candidateId: "box-vertex-1",
          featureId: sourceFeatureId,
          kind: "model-point",
          label: "Box 1 · Vertex 1",
          position: [5, 6, 0],
          reference: {
            schemaVersion: 0,
            featureId: sourceFeatureId,
            kind: "vertex",
            semanticRole: "box.vertex.min-min-min",
            signature: {
              kind: "vertex",
              geometryClass: "POINT",
              measure: 0,
              centroid: [5, 6, 0],
              bounds: { min: [5, 6, 0], max: [5, 6, 0] },
              boundaryCount: 0,
              adjacentGeometryClasses: [],
            },
          },
          x: 5,
          y: 6,
        },
      ],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const sourceVertex = document.querySelector(
      '[data-sketch-available-external-geometry-id="box-vertex-1"]',
    )
    if (!sourceVertex) throw new Error("The model vertex must be selectable on the drawing.")

    expect(
      screen.getByText("Use · Select sketch geometry, a model vertex, or a model edge"),
    ).toBeTruthy()
    fireEvent.pointerEnter(sourceVertex, { clientX: 120, clientY: 160 })
    expect(screen.getByText("Use reference: Box 1 · Vertex 1")).toBeTruthy()
    fireEvent.pointerLeave(sourceVertex)
    expect(screen.queryByText("Use reference: Box 1 · Vertex 1")).toBeNull()
    fireEvent.pointerDown(sourceVertex)

    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        externalReferences: [
          expect.objectContaining({
            kind: "model-point",
            reference: expect.objectContaining({
              featureId: sourceFeatureId,
              semanticRole: "box.vertex.min-min-min",
            }),
          }),
        ],
      }),
    )
    expect(JSON.stringify(onDraftChange.mock.lastCall?.[0])).not.toContain("candidateId")
  })

  it("uses a model line from Select in the normal drawing with the keyboard", () => {
    const target = { ...sketch, id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3215") }
    const sourceFeatureId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3216")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "select",
      externalModelCandidates: [
        {
          candidateId: "box-edge-1",
          featureId: sourceFeatureId,
          kind: "model-line",
          label: "Box 1 · Edge 1",
          reference: {
            schemaVersion: 0,
            featureId: sourceFeatureId,
            kind: "edge",
            semanticRole: "box.edge.x.min-min",
            signature: {
              kind: "edge",
              geometryClass: "LINE",
              measure: 20,
              centroid: [10, 0, 0],
              bounds: { min: [0, 0, 0], max: [20, 0, 0] },
              direction: [1, 0, 0],
              directionMode: "axis",
              boundaryCount: 2,
              adjacentGeometryClasses: ["PLANE", "PLANE"],
            },
          },
          start: { world: [0, 0, 0], x: 0, y: 0 },
          end: { world: [20, 0, 0], x: 20, y: 0 },
        },
      ],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const sourceEdge = screen.getByRole("button", { name: "Box 1 · Edge 1" })

    fireEvent.focus(sourceEdge)
    expect(screen.getByText("Use reference: Box 1 · Edge 1")).toBeTruthy()
    fireEvent.blur(sourceEdge)
    expect(screen.queryByText("Use reference: Box 1 · Edge 1")).toBeNull()
    fireEvent.focus(sourceEdge)
    fireEvent.keyDown(sourceEdge, { key: "Enter" })

    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        externalReferences: [
          expect.objectContaining({
            kind: "model-line",
            reference: expect.objectContaining({
              featureId: sourceFeatureId,
              semanticRole: "box.edge.x.min-min",
            }),
          }),
        ],
      }),
    )
    expect(JSON.stringify(onDraftChange.mock.lastCall?.[0])).not.toContain("candidateId")
  })

  it("replaces a model line in place and leaves repair mode", () => {
    const sourceFeatureId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3260")
    const referenceId = sketchExternalReferenceIdSchema.parse(
      "0195b5ac-b220-7a2c-8c33-67a36a7f3261",
    )
    const projectedLineId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3262")
    const projectedStartPointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3263")
    const projectedEndPointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3264")
    const target = sketchRecordSchema.parse({
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3265"),
      externalReferences: [
        {
          schemaVersion: 0,
          id: referenceId,
          kind: "model-line",
          reference: {
            schemaVersion: 0,
            featureId: sourceFeatureId,
            kind: "edge",
            semanticRole: "box.edge.old",
            signature: {
              kind: "edge",
              geometryClass: "LINE",
              measure: 20,
              centroid: [10, 0, 0],
              bounds: { min: [0, 0, 0], max: [20, 0, 0] },
              boundaryCount: 2,
              adjacentGeometryClasses: [],
            },
          },
          projectedLineId,
          projectedStartPointId,
          projectedEndPointId,
        },
      ],
    })
    const onDraftChange = vi.fn()
    const onEditorToolChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "use",
      repairReferenceId: referenceId,
      externalModelCandidates: [
        {
          candidateId: "replacement-edge",
          featureId: sourceFeatureId,
          kind: "model-line",
          label: "Box 1 · Edge 2",
          reference: {
            schemaVersion: 0,
            featureId: sourceFeatureId,
            kind: "edge",
            semanticRole: "box.edge.new",
            signature: {
              kind: "edge",
              geometryClass: "LINE",
              measure: 20,
              centroid: [10, 5, 0],
              bounds: { min: [0, 5, 0], max: [20, 5, 0] },
              boundaryCount: 2,
              adjacentGeometryClasses: [],
            },
          },
          start: { world: [0, 5, 0], x: 0, y: 5 },
          end: { world: [20, 5, 0], x: 20, y: 5 },
        },
      ],
      onDraftChange,
      onEditorToolChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    fireEvent.keyDown(screen.getByRole("button", { name: "Box 1 · Edge 2" }), { key: "Enter" })

    const repaired = sketchRecordSchema.parse(onDraftChange.mock.lastCall?.[0])
    expect(repaired.externalReferences?.[0]).toMatchObject({
      id: referenceId,
      projectedLineId,
      projectedStartPointId,
      projectedEndPointId,
      reference: { semanticRole: "box.edge.new" },
    })
    expect(onEditorToolChange).toHaveBeenCalledWith("select")
  })

  it("activates graphical planar-face intersection from an icon-only toolbar control", () => {
    const target = { ...sketch, id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3250") }
    const sourceFeatureId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3251")
    const onEditorToolChange = vi.fn()
    renderViewport({
      draft: target,
      externalModelCandidates: [
        {
          candidateId: "box-vertex-intersection-context",
          featureId: sourceFeatureId,
          kind: "model-point",
          label: "Box 1 · Vertex 1",
          position: [0, 0, 0],
          reference: {
            schemaVersion: 0,
            featureId: sourceFeatureId,
            kind: "vertex",
            semanticRole: "primitive.box.vertex.x-min.y-min.z-min",
            signature: {
              kind: "vertex",
              geometryClass: "POINT",
              measure: 0,
              centroid: [0, 0, 0],
              bounds: { min: [0, 0, 0], max: [0, 0, 0] },
              boundaryCount: 0,
              adjacentGeometryClasses: [],
            },
          },
          x: 0,
          y: 0,
        },
      ],
      onEditorToolChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    const button = screen.getByRole("button", { name: "Intersect planar face" })
    fireEvent.click(button)
    expect(onEditorToolChange).toHaveBeenCalledWith("intersection")
    expect(button.textContent).toBe("")
  })

  it("activates Pierce only after one editable point is selected", () => {
    const target = { ...sketch, id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3252") }
    const selectedPoint = target.entities.find(({ type }) => type === "point")
    if (!selectedPoint) throw new Error("The selected point fixture is required.")
    const onEditorToolChange = vi.fn()
    const { rerender } = renderViewport({
      draft: target,
      onEditorToolChange,
      pierceCandidateCount: 1,
      selectedEntityIds: [],
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    expect(
      screen.getByRole<HTMLButtonElement>("button", { name: "Pierce to external line" }).disabled,
    ).toBe(true)

    rerender(
      viewportElement({
        draft: target,
        onEditorToolChange,
        pierceCandidateCount: 1,
        selectedEntityIds: [selectedPoint.id],
        sketch: target,
        solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      }),
    )
    const button = screen.getByRole("button", { name: "Pierce to external line" })
    fireEvent.click(button)
    expect(onEditorToolChange).toHaveBeenCalledWith("pierce")
    expect(button.textContent).toBe("")
  })

  it("uses one circular model edge overlay from the normal drawing", () => {
    const target = { ...sketch, id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3217") }
    const sourceFeatureId = featureIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3218")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "use",
      externalModelCandidates: [
        {
          candidateId: "cylinder-rim-1",
          featureId: sourceFeatureId,
          kind: "model-curve",
          label: "Cylinder 1 · Circular edge 1",
          points: [
            { world: [5, 0, 0], x: 5, y: 0 },
            { world: [0, 5, 0], x: 0, y: 5 },
            { world: [-5, 0, 0], x: -5, y: 0 },
            { world: [0, -5, 0], x: 0, y: -5 },
            { world: [5, 0, 0], x: 5, y: 0 },
          ],
          projectedType: "circle",
          reference: {
            schemaVersion: 0,
            featureId: sourceFeatureId,
            kind: "edge",
            semanticRole: "primitive.cylinder.edge.start",
            signature: {
              kind: "edge",
              geometryClass: "CIRCLE",
              measure: Math.PI * 10,
              centroid: [0, 0, 0],
              bounds: { min: [-5, -5, 0], max: [5, 5, 0] },
              boundaryCount: 0,
              adjacentGeometryClasses: ["CYLINDRE", "PLANE"],
            },
          },
          sourceType: "circle",
        },
      ],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    const sourceEdge = screen.getByRole("button", { name: "Cylinder 1 · Circular edge 1" })
    expect(sourceEdge.querySelectorAll("polyline")).toHaveLength(2)
    fireEvent.keyDown(sourceEdge, { key: " " })

    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        externalReferences: [
          expect.objectContaining({
            kind: "model-curve",
            projectedType: "circle",
            sourceType: "circle",
          }),
        ],
      }),
    )
    expect(JSON.stringify(onDraftChange.mock.lastCall?.[0])).not.toContain("candidateId")
  })

  it("starts a line from a committed external point", async () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3222")
    const sourcePointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3223")
    const projectedPointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3224")
    const target: SketchRecord = {
      ...sketch,
      externalReferences: [
        {
          schemaVersion: 0,
          id: sketchExternalReferenceIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3225"),
          kind: "point",
          sourceSketchId,
          sourcePointId,
          projectedPointId,
        },
      ],
    }
    const onDraftChange = vi.fn()
    const externalPoint = { x: 40, y: 30 }
    renderViewport({
      draft: target,
      editorTool: "line",
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(async () => solveResult(new Map([[projectedPointId, externalPoint]]))),
    })

    await waitFor(() =>
      expect(
        document.querySelector(`[data-sketch-external-point-id="${projectedPointId}"]`),
      ).toBeTruthy(),
    )
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, externalPoint)

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="coincident"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)
    expect(onDraftChange).not.toHaveBeenCalled()
    await waitFor(() =>
      expect(document.querySelector('[data-sketch-preview-tool="line"]')).toBeTruthy(),
    )
    const endpoint = clientPointForSketch(drawing, { x: 60, y: 10 })
    fireEvent.pointerMove(drawing, endpoint)
    fireEvent.pointerDown(drawing, endpoint)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = onDraftChange.mock.calls[0]?.[0] as SketchRecord
    const createdLine = sketchEntitiesOfType(updated, "line").at(-1)
    expect(createdLine?.startPointId).not.toBe(projectedPointId)
    expect(updated.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "coincident",
          firstPointId: createdLine?.startPointId,
          secondPointId: projectedPointId,
        }),
      ]),
    )
  })

  it("selects a committed external point for manual constraints", async () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3230")
    const sourcePointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3231")
    const projectedPointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3232")
    const localPoint = requiredSketchEntity(sketch, "point")
    const target: SketchRecord = {
      ...sketch,
      externalReferences: [
        {
          schemaVersion: 0,
          id: sketchExternalReferenceIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3233"),
          kind: "point",
          sourceSketchId,
          sourcePointId,
          projectedPointId,
        },
      ],
    }
    const onSelectionChange = vi.fn()
    const solveSketch = vi.fn(async () =>
      solveResult(new Map([[projectedPointId, { x: 40, y: 30 }]])),
    )
    const view = renderViewport({
      draft: target,
      onSelectionChange,
      selectedEntityIds: [localPoint.id],
      sketch: target,
      solveSketch,
    })

    const externalPoint = await waitFor(() => {
      const element = document.querySelector(
        `[data-sketch-external-point-id="${projectedPointId}"]`,
      )
      if (!element) throw new Error("The committed external point must be rendered.")
      return element
    })
    fireEvent.pointerDown(externalPoint, {
      button: 2,
      clientX: 420,
      clientY: 260,
      pointerId: 11,
    })
    fireEvent.contextMenu(externalPoint, { clientX: 420, clientY: 260 })
    fireEvent.pointerUp(externalPoint, {
      button: 2,
      clientX: 420,
      clientY: 260,
      pointerId: 11,
    })
    expect(onSelectionChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(externalPoint, { shiftKey: true })
    expect(onSelectionChange).toHaveBeenCalledWith([localPoint.id, projectedPointId])

    view.rerender(
      viewportElement({
        draft: target,
        onSelectionChange,
        selectedEntityIds: [localPoint.id, projectedPointId],
        sketch: target,
        solveSketch,
      }),
    )
    expect(screen.getByRole("toolbar", { name: "Sketch precision tools" })).toBeTruthy()
    expect(screen.getByRole("button", { name: "Coincident" })).toBeTruthy()
    expect(screen.getByRole("button", { name: "Horizontal" })).toBeTruthy()
    expect(screen.getByRole("button", { name: "Vertical" })).toBeTruthy()
  })

  it("infers point-on-line from a committed external line", async () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3226")
    const sourceLineId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3227")
    const projectedLineId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3228")
    const projectedStartPointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3229")
    const projectedEndPointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3230")
    const target: SketchRecord = {
      ...sketch,
      externalReferences: [
        {
          schemaVersion: 0,
          id: sketchExternalReferenceIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3231"),
          kind: "line",
          sourceSketchId,
          sourceLineId,
          projectedLineId,
          projectedStartPointId,
          projectedEndPointId,
        },
      ],
    }
    const onDraftChange = vi.fn()
    const start = { x: 0, y: 30 }
    const end = { x: 20, y: 30 }
    renderViewport({
      draft: target,
      editorTool: "point",
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(async () =>
        solveResult(
          new Map([
            [projectedStartPointId, start],
            [projectedEndPointId, end],
          ]),
        ),
      ),
    })

    await waitFor(() =>
      expect(
        document.querySelector(`[data-sketch-external-line-id="${projectedLineId}"]`),
      ).toBeTruthy(),
    )
    expect(screen.queryByText("Empty sketch")).toBeNull()
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: 6, y: 30 })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="point-on-line"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = onDraftChange.mock.calls[0]?.[0] as SketchRecord
    const createdPoint = updated.entities.filter(({ type }) => type === "point").at(-1)
    expect(updated.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "point-on-line",
          pointId: createdPoint?.id,
          lineId: projectedLineId,
        }),
      ]),
    )
  })

  it("uses an earlier analytical curve directly from the drawing", () => {
    const sourceCircleId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3220")
    const target = { ...sketch, id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3221") }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      editorTool: "use",
      externalPointCandidates: [
        {
          closed: true,
          kind: "curve",
          label: "Source sketch · Circle",
          points: [
            { world: [5, 0, 0], x: 5, y: 0 },
            { world: [0, 5, 0], x: 0, y: 5 },
            { world: [-5, 0, 0], x: -5, y: 0 },
            { world: [0, -5, 0], x: 0, y: -5 },
            { world: [5, 0, 0], x: 5, y: 0 },
          ],
          projectedType: "circle",
          sourceEntityId: sourceCircleId,
          sourceSketchId: sketch.id,
          sourceType: "circle",
        },
      ],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const sourceCurve = document.querySelector(
      `[data-sketch-available-external-geometry-id="${sourceCircleId}"]`,
    )
    if (!sourceCurve) throw new Error("The source curve must be selectable on the drawing.")
    expect(document.querySelector('[data-sketch-context-curve-type="circle"]')).toBeTruthy()
    expect(sourceCurve.querySelectorAll("polyline")).toHaveLength(2)
    expect(sourceCurve.querySelector("polyline.opacity-0")).toBeTruthy()

    fireEvent.pointerDown(sourceCurve)

    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        externalReferences: [
          expect.objectContaining({
            kind: "curve",
            sourceEntityId: sourceCircleId,
            sourceType: "circle",
            projectedType: "circle",
            projectedPointIds: [expect.any(String)],
          }),
        ],
      }),
    )
  })

  it("renders a solved external line as selectable read-only geometry", async () => {
    const projectedLineId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3231")
    const projectedStartPointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3232")
    const projectedEndPointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3233")
    const draft = {
      ...sketch,
      externalReferences: [
        {
          schemaVersion: 0 as const,
          id: sketchExternalReferenceIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3234"),
          kind: "line" as const,
          sourceSketchId: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3235"),
          sourceLineId: sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3236"),
          projectedLineId,
          projectedStartPointId,
          projectedEndPointId,
        },
      ],
    }
    const base = solveResult()
    if (!base.ok || base.response.type !== "sketchSolved") throw new Error("Expected solve result.")
    const onSelectionChange = vi.fn()
    renderViewport({
      draft,
      onSelectionChange,
      sketch: draft,
      solveSketch: vi.fn(async () => ({
        ...base,
        response: {
          ...base.response,
          solution: {
            ...base.response.solution,
            points: [
              ...base.response.solution.points,
              { entityId: projectedStartPointId, x: 5, y: 6 },
              { entityId: projectedEndPointId, x: 25, y: 6 },
            ],
          },
        },
      })),
    })

    await waitFor(() =>
      expect(
        document.querySelector(`[data-sketch-external-line-id="${projectedLineId}"]`),
      ).toBeTruthy(),
    )
    const externalLine = document.querySelector(
      `[data-sketch-external-line-id="${projectedLineId}"] line`,
    )
    if (!externalLine) throw new Error("The projected line must expose a selection target.")
    fireEvent.pointerDown(externalLine)
    expect(onSelectionChange).toHaveBeenCalledWith([projectedLineId])
  })

  it("renders a used external circle once with a crosshair center", async () => {
    const projectedCurveId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3241")
    const projectedCenterId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3242")
    const draft = {
      ...sketch,
      externalReferences: [
        {
          schemaVersion: 0 as const,
          id: sketchExternalReferenceIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3243"),
          kind: "curve" as const,
          sourceSketchId: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3244"),
          sourceEntityId: sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3245"),
          sourceType: "circle" as const,
          projectedEntityId: projectedCurveId,
          projectedType: "circle" as const,
          projectedPointIds: [projectedCenterId],
        },
      ],
    }
    const base = solveResult()
    if (!base.ok || base.response.type !== "sketchSolved") throw new Error("Expected solve result.")
    const onSelectionChange = vi.fn()
    renderViewport({
      draft,
      onSelectionChange,
      sketch: draft,
      solveSketch: vi.fn(async () => ({
        ...base,
        response: {
          ...base.response,
          solution: {
            ...base.response.solution,
            points: [...base.response.solution.points, { entityId: projectedCenterId, x: 5, y: 6 }],
            circles: [...base.response.solution.circles, { entityId: projectedCurveId, radius: 8 }],
          },
        },
      })),
    })

    await waitFor(() =>
      expect(document.querySelector("[data-sketch-external-curve-count='1']")).toBeTruthy(),
    )
    const center = document.querySelector(`[data-sketch-external-point-id="${projectedCenterId}"]`)
    expect(center?.querySelector("circle")?.getAttribute("stroke")).toBe("none")
    expect(center?.querySelectorAll("line")).toHaveLength(2)
    expect(document.querySelector('[data-sketch-context-curve-type="circle"]')).toBeNull()
    const curve = document.querySelector(
      '[aria-label="External sketch curves"] [data-sketch-entity-type="circle"]',
    )
    if (!curve) throw new Error("The projected circle must expose a selection target.")
    fireEvent.pointerDown(curve)
    expect(onSelectionChange).toHaveBeenCalledWith([projectedCurveId])
  })

  it("reuses a used external circle for later inference without duplicating its reference", async () => {
    const projectedCurveId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3285")
    const projectedCenterId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3286")
    const referenceId = sketchExternalReferenceIdSchema.parse(
      "0195b5ac-b220-7a2c-8c33-67a36a7f3287",
    )
    const draft = {
      ...sketch,
      externalReferences: [
        {
          schemaVersion: 0 as const,
          id: referenceId,
          kind: "curve" as const,
          sourceSketchId: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3288"),
          sourceEntityId: sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3289"),
          sourceType: "circle" as const,
          projectedEntityId: projectedCurveId,
          projectedType: "circle" as const,
          projectedPointIds: [projectedCenterId],
        },
      ],
    }
    const base = solveResult()
    if (!base.ok || base.response.type !== "sketchSolved") throw new Error("Expected solve result.")
    const onDraftChange = vi.fn()
    renderViewport({
      draft,
      editorTool: "point",
      onDraftChange,
      sketch: draft,
      solveSketch: vi.fn(async () => ({
        ...base,
        response: {
          ...base.response,
          solution: {
            ...base.response.solution,
            points: [...base.response.solution.points, { entityId: projectedCenterId, x: 5, y: 6 }],
            circles: [...base.response.solution.circles, { entityId: projectedCurveId, radius: 8 }],
          },
        },
      })),
    })

    await waitFor(() =>
      expect(document.querySelector("[data-sketch-external-curve-count='1']")).toBeTruthy(),
    )
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: 13.4, y: 6.1 })
    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="quadrant"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const localPoint = updated.entities.filter((entity) => entity.type === "point").at(-1)
    expect(updated.externalReferences).toHaveLength(1)
    expect(updated.externalReferences?.[0]).toMatchObject({
      id: referenceId,
      projectedEntityId: projectedCurveId,
    })
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "point-on-curve",
        pointId: localPoint?.id,
        curveId: projectedCurveId,
      }),
    )
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "horizontal-points",
        firstPointId: localPoint?.id,
        secondPointId: projectedCenterId,
      }),
    )
  })

  it("keeps tree-owned origin references visible without floating plane buttons while editing a sketch", () => {
    const fixture = lineSketchFixture("b250", [{ start: { x: -10, y: 0 }, end: { x: 10, y: 0 } }])

    renderViewport({
      draft: fixture,
      originPlaneVisibility: { xy: true, xz: false, yz: true },
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    expect(document.querySelector('[data-sketch-origin-plane="xy"]')).toBeTruthy()
    expect(document.querySelector('[data-sketch-origin-plane="xz"]')).toBeNull()
    expect(document.querySelector('[data-sketch-origin-plane="yz"]')).toBeTruthy()

    expect(screen.queryByRole("group", { name: "Origin plane visibility" })).toBeNull()
    expect(screen.queryByRole("button", { name: /(?:Hide|Show) (?:XY|XZ|YZ) plane/ })).toBeNull()
  })

  it("splits a clicked line at the pointer as one draft edit", () => {
    const fixture = lineSketchFixture("b251", [{ start: { x: -10, y: 0 }, end: { x: 10, y: 0 } }])
    const target = fixture.entities.find((entity) => entity.type === "line")
    if (!target) throw new Error("The split fixture must contain a line.")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "split",
      onDraftChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const targetElement = document.querySelector(`[data-sketch-entity-id="${target.id}"]`)
    if (!targetElement) throw new Error("The split target must be rendered.")

    fireEvent.pointerDown(targetElement, { clientX: 400, clientY: 300 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const nextDraft = onDraftChange.mock.calls[0]?.[0]
    expect(nextDraft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(
      2,
    )
    expect(nextDraft.entities.find(({ id }: { id: string }) => id === target.id)).toBeTruthy()
    expect(nextDraft.constraints).toEqual([
      expect.objectContaining({ type: "parallel", firstEntityId: target.id }),
    ])
  })

  it("trims the clicked line segment between neighboring boundaries", () => {
    const fixture = lineSketchFixture("b252", [
      { start: { x: -10, y: 0 }, end: { x: 10, y: 0 } },
      { start: { x: -3, y: -10 }, end: { x: -3, y: 10 } },
      { start: { x: 3, y: -10 }, end: { x: 3, y: 10 } },
    ])
    const target = fixture.entities.find((entity) => entity.type === "line")
    if (!target) throw new Error("The trim fixture must contain a target line.")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "trim",
      onDraftChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const targetElement = document.querySelector(`[data-sketch-entity-id="${target.id}"]`)
    if (!targetElement) throw new Error("The trim target must be rendered.")

    fireEvent.pointerDown(targetElement, { clientX: 400, clientY: 300, pointerId: 1 })

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(drawing.getAttribute("data-sketch-trim-gesture")).toBe("active")

    fireEvent.pointerUp(drawing, { clientX: 400, clientY: 300, pointerId: 1 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const nextDraft = onDraftChange.mock.calls[0]?.[0]
    expect(nextDraft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(
      4,
    )
    expect(nextDraft.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ type: "parallel", firstEntityId: target.id }),
      ]),
    )
  })

  it("preselects the authored curve under the pointer before trimming", () => {
    const fixture = lineSketchFixture("b25a", [
      { start: { x: -10, y: 0 }, end: { x: 10, y: 0 } },
      { start: { x: -3, y: -10 }, end: { x: -3, y: 10 } },
      { start: { x: 3, y: -10 }, end: { x: 3, y: 10 } },
    ])
    const target = fixture.entities.find((entity) => entity.type === "line")
    if (!target) throw new Error("The trim fixture must contain a target line.")
    renderViewport({
      draft: fixture,
      editorTool: "trim",
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const targetElement = document.querySelector(`[data-sketch-entity-id="${target.id}"]`)
    if (!targetElement) throw new Error("The trim target must be rendered.")

    fireEvent.pointerMove(targetElement, { clientX: 400, clientY: 300, pointerId: 1 })

    expect(
      document.querySelector(
        `[data-sketch-entity-id="${target.id}"][data-sketch-preselected="true"]`,
      ),
    ).toBeTruthy()

    fireEvent.pointerLeave(drawing, { pointerId: 1 })

    expect(document.querySelector('[data-sketch-preselected="true"]')).toBeNull()
  })

  it("clears a detached endpoint selection when a trim gesture commits", () => {
    const fixture = lineSketchFixture("b25d", [
      { start: { x: -10, y: 0 }, end: { x: 10, y: 0 } },
      { start: { x: 0, y: -10 }, end: { x: 0, y: 10 } },
    ])
    const target = fixture.entities.find((entity) => entity.type === "line")
    if (!target) throw new Error("The trim fixture must contain a target line.")
    const onDraftChange = vi.fn()
    const onSelectionChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "trim",
      onDraftChange,
      onSelectionChange,
      selectedEntityIds: [target.startPointId],
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const targetElement = document.querySelector(`[data-sketch-entity-id="${target.id}"]`)
    if (!targetElement) throw new Error("The trim target must be rendered.")
    const click = clientPointForSketch(drawing, { x: -5, y: 0 })

    fireEvent.pointerDown(targetElement, { ...click, pointerId: 2 })
    fireEvent.pointerUp(drawing, { ...click, pointerId: 2 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const nextDraft = onDraftChange.mock.calls[0]?.[0] as SketchRecord
    expect(nextDraft.entities.some(({ id }) => id === target.startPointId)).toBe(false)
    expect(onSelectionChange).toHaveBeenLastCalledWith([])
  })

  it("hides stale solved profile regions during a transient trim preview", async () => {
    const target = sketch.entities.find((entity) => entity.type === "line")
    if (!target) throw new Error("The solved fixture must contain a target line.")
    const points = new Map(
      sketch.entities.flatMap((entity) => (entity.type === "point" ? [[entity.id, entity]] : [])),
    )
    const start = points.get(target.startPointId)
    const end = points.get(target.endPointId)
    if (!start || !end) throw new Error("The solved target line must resolve both endpoints.")
    const direction = { x: end.x - start.x, y: end.y - start.y }
    const length = Math.hypot(direction.x, direction.y)
    const normal = { x: (-direction.y / length) * 10, y: (direction.x / length) * 10 }
    const pointAt = (fraction: number) => ({
      x: start.x + direction.x * fraction,
      y: start.y + direction.y * fraction,
    })
    const createEntityId = sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b25e")
    let fixture = sketch
    for (const fraction of [1 / 3, 2 / 3]) {
      const center = pointAt(fraction)
      fixture = appendSketchLine(fixture, {
        createEntityId,
        start: { kind: "new", point: { x: center.x - normal.x, y: center.y - normal.y } },
        end: { kind: "new", point: { x: center.x + normal.x, y: center.y + normal.y } },
      }).sketch
    }
    renderViewport({
      draft: fixture,
      editorTool: "trim",
      sketch: fixture,
      solveSketch: vi.fn(async () => solveResult()),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    await waitFor(() =>
      expect(document.querySelector('[data-sketch-profile-index="0"]')).toBeTruthy(),
    )
    const targetElement = document.querySelector(`[data-sketch-entity-id="${target.id}"]`)
    if (!targetElement) throw new Error("The trim target must be rendered.")
    const midpoint = clientPointForSketch(drawing, pointAt(0.5))

    fireEvent.pointerDown(targetElement, { ...midpoint, pointerId: 5 })

    expect(document.querySelector('[data-sketch-profile-index="0"]')).toBeNull()

    fireEvent.pointerMove(drawing, {
      clientX: midpoint.clientX + 1,
      clientY: midpoint.clientY,
      pointerId: 5,
    })

    expect(document.querySelector('[data-sketch-profile-index="0"]')).toBeNull()
    fireEvent.pointerCancel(drawing, { pointerId: 5 })
  })

  it("trims every curve crossed by one pointer gesture as one draft edit", () => {
    const fixture = lineSketchFixture("b25b", [
      { start: { x: -10, y: -4 }, end: { x: 10, y: -4 } },
      { start: { x: -10, y: 0 }, end: { x: 10, y: 0 } },
      { start: { x: -10, y: 4 }, end: { x: 10, y: 4 } },
      { start: { x: -3, y: -10 }, end: { x: -3, y: 10 } },
      { start: { x: 3, y: -10 }, end: { x: 3, y: 10 } },
    ])
    const target = fixture.entities.find((entity) => entity.type === "line")
    if (!target) throw new Error("The trim fixture must contain a target line.")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "trim",
      onDraftChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const start = clientPointForSketch(drawing, { x: 0, y: -4 })
    const end = clientPointForSketch(drawing, { x: 0, y: 4 })
    const targetElement = document.querySelector(`[data-sketch-entity-id="${target.id}"]`)
    if (!targetElement) throw new Error("The trim target must be rendered.")

    fireEvent.pointerDown(targetElement, { ...start, pointerId: 7 })
    fireEvent.pointerMove(drawing, { ...end, pointerId: 7 })

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(drawing.getAttribute("data-sketch-trim-gesture")).toBe("active")
    expect(document.querySelectorAll('[data-sketch-entity-type="line"]')).toHaveLength(8)

    fireEvent.pointerUp(drawing, { ...end, pointerId: 7 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const nextDraft = onDraftChange.mock.calls[0]?.[0]
    expect(nextDraft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(
      8,
    )
  })

  it("batches a dense trim path across animation frames before one commit", async () => {
    const horizontalLines = Array.from({ length: 25 }, (_, index) => ({
      start: { x: -10, y: index - 12 },
      end: { x: 10, y: index - 12 },
    }))
    const fixture = lineSketchFixture("b25f", [
      ...horizontalLines,
      { start: { x: -3, y: -20 }, end: { x: -3, y: 20 } },
      { start: { x: 3, y: -20 }, end: { x: 3, y: 20 } },
    ])
    const target = fixture.entities.find((entity) => entity.type === "line")
    if (!target) throw new Error("The trim fixture must contain a target line.")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "trim",
      onDraftChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const start = clientPointForSketch(drawing, { x: 0, y: -12 })
    const end = clientPointForSketch(drawing, { x: 0, y: 12 })
    const targetElement = document.querySelector(`[data-sketch-entity-id="${target.id}"]`)
    if (!targetElement) throw new Error("The trim target must be rendered.")

    fireEvent.pointerDown(targetElement, { ...start, pointerId: 8 })
    fireEvent.pointerMove(drawing, { ...end, pointerId: 8 })
    fireEvent.pointerUp(drawing, { ...end, pointerId: 8 })

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(drawing.getAttribute("data-sketch-trim-gesture")).toBe("active")
    fireEvent.keyDown(drawing, { key: "Escape" })
    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(1))
    const nextDraft = onDraftChange.mock.calls[0]?.[0]
    expect(nextDraft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(
      52,
    )
  })

  it("cancels a transient trim gesture with Escape or pointer cancellation", () => {
    const fixture = lineSketchFixture("b25c", [
      { start: { x: -10, y: 0 }, end: { x: 10, y: 0 } },
      { start: { x: -3, y: -10 }, end: { x: -3, y: 10 } },
      { start: { x: 3, y: -10 }, end: { x: 3, y: 10 } },
    ])
    const target = fixture.entities.find((entity) => entity.type === "line")
    if (!target) throw new Error("The trim fixture must contain a target line.")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "trim",
      onDraftChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const targetElement = document.querySelector(`[data-sketch-entity-id="${target.id}"]`)
    if (!targetElement) throw new Error("The trim target must be rendered.")

    fireEvent.pointerDown(targetElement, { clientX: 400, clientY: 300, pointerId: 3 })
    fireEvent.keyDown(drawing, { key: "Escape" })

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(drawing.getAttribute("data-sketch-trim-gesture")).toBeNull()
    expect(document.querySelectorAll('[data-sketch-entity-type="line"]')).toHaveLength(3)

    const restoredTarget = document.querySelector(`[data-sketch-entity-id="${target.id}"]`)
    if (!restoredTarget) throw new Error("The cancelled trim target must be restored.")
    fireEvent.pointerDown(restoredTarget, { clientX: 400, clientY: 300, pointerId: 4 })
    fireEvent.pointerCancel(drawing, { pointerId: 4 })

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(drawing.getAttribute("data-sketch-trim-gesture")).toBeNull()
    expect(document.querySelectorAll('[data-sketch-entity-type="line"]')).toHaveLength(3)
  })

  it("extends the clicked line endpoint to the nearest bounded line", () => {
    const fixture = lineSketchFixture("b253", [
      { start: { x: -10, y: 0 }, end: { x: 0, y: 0 } },
      { start: { x: 10, y: -10 }, end: { x: 10, y: 10 } },
    ])
    const target = fixture.entities.find((entity) => entity.type === "line")
    if (!target) throw new Error("The extend fixture must contain a target line.")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "extend",
      onDraftChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const targetElement = document.querySelector(`[data-sketch-entity-id="${target.id}"]`)
    if (!targetElement) throw new Error("The extend target must be rendered.")

    fireEvent.pointerDown(targetElement, { clientX: 398, clientY: 300 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const nextDraft = onDraftChange.mock.calls[0]?.[0]
    const extended = nextDraft.entities.find(({ id }: { id: string }) => id === target.id)
    const endPoint = nextDraft.entities.find(({ id }: { id: string }) => id === extended.endPointId)
    expect(endPoint).toMatchObject({ type: "point", x: 10, y: 0 })
  })

  it("mirrors a preselected line after selecting its axis", () => {
    const fixture = lineSketchFixture("b256", [
      { start: { x: -10, y: 0 }, end: { x: 10, y: 0 } },
      { start: { x: 2, y: 3 }, end: { x: 7, y: 8 } },
    ])
    const [axis, source] = fixture.entities.filter((entity) => entity.type === "line")
    if (!axis || !source) throw new Error("The mirror fixture must contain an axis and a source.")
    const onDraftChange = vi.fn()
    const onEditorToolChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "mirror",
      onDraftChange,
      onEditorToolChange,
      selectedEntityIds: [source.id],
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    expect(document.querySelector("[data-sketch-mirror-instruction]")?.textContent).toBe(
      "Select a mirror line for the selected geometry.",
    )
    const axisElement = document.querySelector(`[data-sketch-entity-id="${axis.id}"]`)
    if (!axisElement) throw new Error("The mirror axis must be rendered.")

    fireEvent.pointerDown(axisElement)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    expect(onEditorToolChange).toHaveBeenCalledWith("select")
    const nextDraft = onDraftChange.mock.calls[0]?.[0] as SketchRecord
    const reflectedLine = nextDraft.entities.find(
      (entity) => entity.type === "line" && entity.id !== axis.id && entity.id !== source.id,
    )
    if (reflectedLine?.type !== "line") throw new Error("Mirror must create a reflected line.")
    const reflectedPoints = [reflectedLine.startPointId, reflectedLine.endPointId].map((pointId) =>
      nextDraft.entities.find(({ id }) => id === pointId),
    )
    expect(reflectedPoints).toEqual([
      expect.objectContaining({ type: "point", x: 2, y: -3 }),
      expect.objectContaining({ type: "point", x: 7, y: -8 }),
    ])
    expect(nextDraft.constraints.filter(({ type }) => type === "symmetric")).toHaveLength(2)
  })

  it("keeps Mirror active while selecting sources after the axis", () => {
    const fixture = lineSketchFixture("b257", [
      { start: { x: 0, y: -10 }, end: { x: 0, y: 10 } },
      { start: { x: 3, y: 2 }, end: { x: 8, y: 7 } },
    ])
    const [axis, source] = fixture.entities.filter((entity) => entity.type === "line")
    if (!axis || !source) throw new Error("The mirror fixture must contain an axis and a source.")
    const onDraftChange = vi.fn()
    const onEditorToolChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "mirror",
      onDraftChange,
      onEditorToolChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    expect(document.querySelector("[data-sketch-mirror-instruction]")?.textContent).toBe(
      "Select a mirror line, then select geometry to mirror.",
    )
    const axisElement = document.querySelector(`[data-sketch-entity-id="${axis.id}"]`)
    const sourceElement = document.querySelector(`[data-sketch-entity-id="${source.id}"]`)
    if (!axisElement || !sourceElement) throw new Error("The mirror geometry must be rendered.")

    fireEvent.pointerDown(axisElement)
    expect(onDraftChange).not.toHaveBeenCalled()
    expect(document.querySelector("[data-sketch-mirror-instruction]")?.textContent).toBe(
      "Select geometry to mirror. Press Escape when finished.",
    )

    fireEvent.pointerDown(sourceElement)
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    expect(onEditorToolChange).not.toHaveBeenCalled()

    fireEvent.keyDown(drawing, { key: "Escape" })
    expect(onEditorToolChange).toHaveBeenCalledWith("select")
  })

  it("previews and commits a preselected connected line-chain offset", () => {
    const fixture = sketch
    const lines = fixture.entities.filter((entity) => entity.type === "line")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "offset",
      onDraftChange,
      selectedEntityIds: lines.map(({ id }) => id),
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    expect(document.querySelector("[data-sketch-offset-instruction]")?.textContent).toBe(
      "Move the pointer to set the signed offset, then click.",
    )

    fireEvent.pointerMove(drawing, { clientX: 400, clientY: 250 })
    const preview = document.querySelector('[data-sketch-preview-tool="offset-distance"]')
    expect(preview).toBeTruthy()
    expect(preview?.querySelectorAll("line")).toHaveLength(4)
    fireEvent.pointerDown(drawing, { button: 0, clientX: 400, clientY: 250 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const nextDraft = onDraftChange.mock.calls[0]?.[0] as SketchRecord
    expect(nextDraft.entities.filter(({ type }) => type === "line")).toHaveLength(8)
    expect(nextDraft.constraints.filter(({ type }) => type === "offset")).toHaveLength(1)
  })

  it("selects a connected offset source from the canvas and cancels only its distance step", () => {
    const fixture = lineSketchFixture("b259", [{ start: { x: -10, y: 0 }, end: { x: 10, y: 0 } }])
    const line = fixture.entities.find((entity) => entity.type === "line")
    if (!line) throw new Error("The offset fixture must contain a source line.")
    const onDraftChange = vi.fn()
    const onEditorToolChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "offset",
      onDraftChange,
      onEditorToolChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    const lineElement = document.querySelector(`[data-sketch-entity-id="${line.id}"]`)
    if (!lineElement) throw new Error("The offset source must be rendered.")
    expect(document.querySelector("[data-sketch-offset-instruction]")?.textContent).toBe(
      "Select a line or connected line chain to offset.",
    )

    fireEvent.pointerDown(lineElement)
    expect(document.querySelector("[data-sketch-offset-instruction]")?.textContent).toBe(
      "Move the pointer to set the signed offset, then click.",
    )
    fireEvent.keyDown(drawing, { key: "Escape" })

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(onEditorToolChange).not.toHaveBeenCalled()
    expect(document.querySelector("[data-sketch-offset-instruction]")?.textContent).toBe(
      "Select a line or connected line chain to offset.",
    )
  })

  it("previews a selected geometry transform and commits it as one draft edit", () => {
    const fixture = lineSketchFixture("b25a", [{ start: { x: -10, y: 0 }, end: { x: 10, y: 0 } }])
    const line = fixture.entities.find((entity) => entity.type === "line")
    if (!line) throw new Error("The transform fixture must contain a line.")
    const onDraftChange = vi.fn()
    const onEditorToolChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "transform",
      onDraftChange,
      onEditorToolChange,
      selectedEntityIds: [line.id],
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    expect(document.querySelector("[data-sketch-transform-manipulator]")).toBeTruthy()
    expect(document.querySelector("[data-sketch-transform-instruction]")?.textContent).toContain(
      "Drag to move",
    )
    const moveX = document.querySelector('[data-sketch-transform-handle="move-x"]')
    if (!moveX) throw new Error("The transform manipulator must expose its horizontal handle.")

    fireEvent.pointerDown(moveX, { clientX: 400, clientY: 300, pointerId: 1 })
    fireEvent.pointerMove(drawing, { clientX: 480, clientY: 300, pointerId: 1 })

    expect(document.querySelector("[data-sketch-transform-preview]")).toBeTruthy()
    expect(onDraftChange).not.toHaveBeenCalled()
    fireEvent.keyDown(drawing, { key: "Enter" })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    expect(onDraftChange.mock.calls[0]?.[1]).toBe("record")
    expect(onEditorToolChange).toHaveBeenCalledWith("select")
    const nextDraft = onDraftChange.mock.calls[0]?.[0] as SketchRecord
    const start = nextDraft.entities.find(({ id }) => id === line.startPointId)
    const end = nextDraft.entities.find(({ id }) => id === line.endPointId)
    expect(start).toMatchObject({ type: "point", x: 10, y: 0 })
    expect(end).toMatchObject({ type: "point", x: 30, y: 0 })
  })

  it("supports post-selection and cancels a pending transform without changing the draft", () => {
    const fixture = lineSketchFixture("b25b", [{ start: { x: -10, y: 0 }, end: { x: 10, y: 0 } }])
    const line = fixture.entities.find((entity) => entity.type === "line")
    if (!line) throw new Error("The transform fixture must contain a line.")
    const onDraftChange = vi.fn()
    const onEditorToolChange = vi.fn()
    const onSelectionChange = vi.fn()
    const view = renderViewport({
      draft: fixture,
      editorTool: "transform",
      onDraftChange,
      onEditorToolChange,
      onSelectionChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    expect(document.querySelector("[data-sketch-transform-instruction]")?.textContent).toBe(
      "Select sketch geometry to transform.",
    )
    const lineElement = document.querySelector(`[data-sketch-entity-id="${line.id}"]`)
    if (!lineElement) throw new Error("The transform source must be rendered.")
    fireEvent.pointerDown(lineElement)
    expect(onSelectionChange).toHaveBeenCalledWith([line.id])

    view.rerender(
      viewportElement({
        draft: fixture,
        editorTool: "transform",
        onDraftChange,
        onEditorToolChange,
        onSelectionChange,
        selectedEntityIds: [line.id],
        sketch: fixture,
        solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      }),
    )
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const scale = document.querySelector('[data-sketch-transform-handle="scale"]')
    if (!scale) throw new Error("The transform manipulator must expose its scale handle.")
    fireEvent.pointerDown(scale, { clientX: 430, clientY: 270, pointerId: 2 })
    fireEvent.pointerMove(drawing, { clientX: 460, clientY: 240, pointerId: 2 })
    fireEvent.keyDown(drawing, { key: "Escape" })

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(onEditorToolChange).toHaveBeenCalledWith("select")
  })

  it("snaps a relocated transform origin to authored sketch points without editing geometry", async () => {
    const fixture = lineSketchFixture("b25c", [{ start: { x: -10, y: 0 }, end: { x: 10, y: 0 } }])
    const line = fixture.entities.find((entity) => entity.type === "line")
    if (!line) throw new Error("The transform fixture must contain a line.")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "transform",
      onDraftChange,
      selectedEntityIds: [line.id],
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const origin = document.querySelector('[data-sketch-transform-handle="origin"]')
    if (!origin) throw new Error("The transform manipulator must expose its origin handle.")

    fireEvent.pointerDown(origin, { clientX: 400, clientY: 300, pointerId: 3 })
    fireEvent.pointerMove(drawing, { clientX: 439, clientY: 300, pointerId: 3 })
    fireEvent.pointerUp(drawing, { clientX: 439, clientY: 300, pointerId: 3 })

    await waitFor(() => {
      const input = screen.getByRole("combobox", { name: "Origin X" }) as HTMLInputElement
      expect(input.value).toBe("10 mm")
    })
    expect(onDraftChange).not.toHaveBeenCalled()
  })

  it("applies variable-aware exact transform values as one recorded edit", async () => {
    const fixture = lineSketchFixture("b25d", [{ start: { x: -10, y: 0 }, end: { x: 10, y: 0 } }])
    const line = fixture.entities.find((entity) => entity.type === "line")
    if (!line) throw new Error("The transform fixture must contain a line.")
    const onDraftChange = vi.fn()
    const variableController = {
      ...controller,
      report: {
        ...controller.report,
        snapshot: {
          ...controller.report?.snapshot,
          variables: [
            {
              schemaVersion: 0,
              id: variableIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3292"),
              name: "spacing",
              expression: "12 mm",
            },
          ],
        },
      },
    } as unknown as DocumentControllerState
    renderViewport({
      controller: variableController,
      draft: fixture,
      editorTool: "transform",
      onDraftChange,
      selectedEntityIds: [line.id],
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    fireEvent.change(screen.getByRole("combobox", { name: "Translation X" }), {
      target: { value: "#spacing" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Apply transform" }))

    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(1))
    expect(onDraftChange.mock.calls[0]?.[1]).toBe("record")
    const nextDraft = onDraftChange.mock.calls[0]?.[0] as SketchRecord
    expect(nextDraft.entities.find(({ id }) => id === line.startPointId)).toMatchObject({ x: 2 })
    expect(nextDraft.entities.find(({ id }) => id === line.endPointId)).toMatchObject({ x: 22 })
  })

  it("previews and applies a linear sketch pattern as one recorded edit", async () => {
    const fixture = lineSketchFixture("b25e", [{ start: { x: -10, y: 0 }, end: { x: 10, y: 0 } }])
    const line = fixture.entities.find((entity) => entity.type === "line")
    if (!line) throw new Error("The linear-pattern fixture must contain a line.")
    const onDraftChange = vi.fn()
    const onEditorToolChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "linear-pattern",
      onDraftChange,
      onEditorToolChange,
      selectedEntityIds: [line.id],
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    expect(screen.getByRole("form", { name: "Linear pattern" })).toBeTruthy()
    expect(
      document.querySelectorAll(
        "[data-sketch-linear-pattern-preview] > [data-sketch-transform-preview]",
      ),
    ).toHaveLength(2)
    fireEvent.change(screen.getByRole("combobox", { name: "First count" }), {
      target: { value: "4" },
    })
    await waitFor(() =>
      expect(
        document.querySelectorAll(
          "[data-sketch-linear-pattern-preview] > [data-sketch-transform-preview]",
        ),
      ).toHaveLength(3),
    )
    fireEvent.click(screen.getByRole("button", { name: "Apply linear pattern" }))

    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(1))
    expect(onDraftChange.mock.calls[0]?.[1]).toBe("record")
    const nextDraft = onDraftChange.mock.calls[0]?.[0] as SketchRecord
    expect(nextDraft.entities.filter(({ type }) => type === "line")).toHaveLength(4)
    expect(onEditorToolChange).toHaveBeenCalledWith("select")
  })

  it("previews and applies a center-based circular sketch pattern as one recorded edit", async () => {
    const fixture = lineSketchFixture("b25f", [{ start: { x: 10, y: 0 }, end: { x: 20, y: 0 } }])
    const line = fixture.entities.find((entity) => entity.type === "line")
    if (!line) throw new Error("The circular-pattern fixture must contain a line.")
    const onDraftChange = vi.fn()
    const onEditorToolChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "circular-pattern",
      onDraftChange,
      onEditorToolChange,
      selectedEntityIds: [line.id],
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })

    expect(screen.getByRole("form", { name: "Circular pattern" })).toBeTruthy()
    expect(
      document.querySelectorAll(
        "[data-sketch-circular-pattern-preview] > [data-sketch-transform-preview]",
      ),
    ).toHaveLength(2)
    fireEvent.change(screen.getByRole("combobox", { name: "Instance count" }), {
      target: { value: "4" },
    })
    await waitFor(() =>
      expect(
        document.querySelectorAll(
          "[data-sketch-circular-pattern-preview] > [data-sketch-transform-preview]",
        ),
      ).toHaveLength(3),
    )
    fireEvent.click(screen.getByRole("button", { name: "Apply circular pattern" }))

    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(1))
    expect(onDraftChange.mock.calls[0]?.[1]).toBe("record")
    const nextDraft = onDraftChange.mock.calls[0]?.[0] as SketchRecord
    expect(nextDraft.entities.filter(({ type }) => type === "line")).toHaveLength(4)
    expect(onEditorToolChange).toHaveBeenCalledWith("select")
  })

  it("splits a circle after two curve clicks with an analytical preview", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const fixture = appendSketchCircle(emptySketch, {
      center: { kind: "new", point: { x: 0, y: 0 } },
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b254"),
      perimeterPoint: { x: 5, y: 0 },
    }).sketch
    const circle = fixture.entities.find((entity) => entity.type === "circle")
    if (!circle) throw new Error("The circle split fixture must contain a circle.")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "split",
      onDraftChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const circleElement = document.querySelector(`[data-sketch-entity-id="${circle.id}"]`)
    if (!circleElement) throw new Error("The circle split target must be rendered.")

    fireEvent.pointerDown(circleElement, { clientX: 420, clientY: 300 })
    expect(onDraftChange).not.toHaveBeenCalled()
    expect(document.querySelector('[data-sketch-preview-tool="split-circle-second"]')).toBeTruthy()

    fireEvent.pointerDown(circleElement, { clientX: 400, clientY: 280 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const nextDraft = onDraftChange.mock.calls[0]?.[0]
    expect(
      nextDraft.entities.filter(({ type }: { type: string }) => type === "circle"),
    ).toHaveLength(0)
    expect(nextDraft.entities.filter(({ type }: { type: string }) => type === "arc")).toHaveLength(
      2,
    )
  })

  it("splits an ellipse after two curve clicks with complementary analytical previews", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const fixture = appendSketchEllipse(emptySketch, {
      center: { kind: "new", point: { x: 0, y: 0 } },
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b25e"),
      primaryAxisPoint: { kind: "new", point: { x: 10, y: 0 } },
      secondaryRadiusPoint: { x: 0, y: 5 },
    }).sketch
    const ellipse = fixture.entities.find((entity) => entity.type === "ellipse")
    if (!ellipse) throw new Error("The ellipse split fixture must contain an ellipse.")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "split",
      onDraftChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const ellipseElement = document.querySelector(`[data-sketch-entity-id="${ellipse.id}"]`)
    if (!ellipseElement) throw new Error("The ellipse split target must be rendered.")

    fireEvent.pointerDown(ellipseElement, { clientX: 440, clientY: 300 })
    expect(onDraftChange).not.toHaveBeenCalled()
    const preview = document.querySelector('[data-sketch-preview-tool="split-ellipse-second"]')
    expect(preview?.querySelectorAll("polyline")).toHaveLength(2)

    fireEvent.pointerDown(ellipseElement, { clientX: 400, clientY: 260 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const nextDraft = onDraftChange.mock.calls[0]?.[0]
    expect(
      nextDraft.entities.filter(({ type }: { type: string }) => type === "ellipse"),
    ).toHaveLength(0)
    expect(
      nextDraft.entities.filter(({ type }: { type: string }) => type === "elliptical-arc"),
    ).toHaveLength(2)
  })

  it("trims a clicked arc between neighboring line boundaries", () => {
    const createEntityId = sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b255")
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const arcFixture = appendSketchArc(emptySketch, {
      center: { x: 0, y: 0 },
      createEntityId,
      start: { x: 5, y: 0 },
      end: { x: -5, y: 0 },
    }).sketch
    const arc = arcFixture.entities.find((entity) => entity.type === "arc")
    if (!arc) throw new Error("The arc trim fixture must contain an arc.")
    const firstBoundary = appendSketchLine(arcFixture, {
      createEntityId,
      start: { kind: "new", point: { x: 3, y: 0 } },
      end: { kind: "new", point: { x: 3, y: 6 } },
    }).sketch
    const fixture = appendSketchLine(firstBoundary, {
      createEntityId,
      start: { kind: "new", point: { x: -3, y: 0 } },
      end: { kind: "new", point: { x: -3, y: 6 } },
    }).sketch
    const onDraftChange = vi.fn()
    renderViewport({
      draft: fixture,
      editorTool: "trim",
      onDraftChange,
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const arcElement = document.querySelector(`[data-sketch-entity-id="${arc.id}"]`)
    if (!arcElement) throw new Error("The arc trim target must be rendered.")

    fireEvent.pointerDown(arcElement, { clientX: 400, clientY: 280, pointerId: 1 })

    expect(onDraftChange).not.toHaveBeenCalled()
    fireEvent.pointerUp(drawing, { clientX: 400, clientY: 280, pointerId: 1 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const nextDraft = onDraftChange.mock.calls[0]?.[0]
    expect(nextDraft.entities.filter(({ type }: { type: string }) => type === "arc")).toHaveLength(
      2,
    )
    expect(
      nextDraft.constraints.filter(({ type }: { type: string }) => type === "point-on-line"),
    ).toHaveLength(2)
  })

  it("renders production solver state and exact profile measurements", async () => {
    const solveSketch = vi.fn(async () => solveResult())
    const onProfilesChange = vi.fn()
    const onProfileSelect = vi.fn()
    renderViewport({ sketch, solveSketch, onProfilesChange, onProfileSelect })

    expect(await screen.findByRole("img", { name: "Solved sketch geometry" })).toBeTruthy()
    expect(await screen.findByText("Fully constrained")).toBeTruthy()
    expect(screen.getByText("Degrees of freedom: 0")).toBeTruthy()
    expect(screen.getByText("Profile: 360 mm² · 84 mm perimeter")).toBeTruthy()
    expect(solveSketch).toHaveBeenCalledWith(7, sketch, {
      continuation: null,
      draggedPoints: [],
    })
    await waitFor(() => expect(onProfilesChange).toHaveBeenLastCalledWith([expect.any(Object)]))
    fireEvent.pointerDown(document.querySelector('[data-sketch-profile-index="0"]') as Element)
    expect(onProfileSelect).toHaveBeenCalledWith(expect.objectContaining({ sketchId }))
  })

  it("solves and renders an editable transient draft", async () => {
    const solveSketch = vi.fn(async () => solveResult())
    renderViewport({
      draft: sketch,
      editorTool: "line",
      sketch,
      solveSketch,
    })

    expect(screen.getByRole("img", { name: "Editable sketch geometry" })).toBeTruthy()
    await waitFor(() =>
      expect(solveSketch).toHaveBeenCalledWith(7, sketch, {
        continuation: null,
        draggedPoints: [],
      }),
    )
  })

  it("formats solved profile measurements in the selected project unit", async () => {
    renderViewport({
      displayUnits: { length: "cm", angle: "deg" },
      sketch,
      solveSketch: vi.fn(async () => solveResult()),
    })

    expect(await screen.findByText("Profile: 3.6 cm² · 8.4 cm perimeter")).toBeTruthy()
    expect(screen.getByText("XY · cm")).toBeTruthy()
  })

  it("creates line geometry from canvas pointer input without committing the document", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: emptySketch,
      editorTool: "line",
      sketch: emptySketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    expect(screen.getByText("Empty sketch")).toBeTruthy()
    expect(screen.queryByText("Choose a drawing tool or press S for sketch shortcuts.")).toBeNull()
    expect(screen.getByText("Place the start of the line.")).toBeTruthy()
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 200, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 300 })

    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        entities: expect.arrayContaining([expect.objectContaining({ type: "line" })]),
        constraints: [expect.objectContaining({ type: "horizontal" })],
      }),
    )
  })

  it("offers optional exact line length without interrupting line-chain continuation", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      displayUnits: { length: "cm", angle: "deg" },
      draft: emptySketch,
      editorTool: "line",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)

    fireEvent.pointerDown(drawing, { clientX: 200, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 300 })

    const placed = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const line = requiredSketchEntity(placed, "line")
    view.rerender(
      viewportElement({
        displayUnits: { length: "cm", angle: "deg" },
        draft: placed,
        editorTool: "line",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )

    const precisionTrigger = await screen.findByRole("button", {
      name: "Set exact Distance: 10 cm",
    })
    expect(document.activeElement).not.toBe(precisionTrigger)
    fireEvent.pointerMove(drawing, { clientX: 700, clientY: 220 })
    expect(document.querySelector('[data-sketch-preview-tool="line"]')).toBeTruthy()
    fireEvent.click(precisionTrigger)
    const expression = await screen.findByRole("combobox", {
      name: "Exact geometry expression",
    })
    expect((expression as HTMLInputElement).value).toBe("10 cm")
    expect(screen.queryByRole("button", { name: "Reference" })).toBeNull()
    fireEvent.change(expression, { target: { value: "4.2" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))

    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(2))
    expect(onDraftChange.mock.calls[1]?.[1]).toBe("replace")
    const dimensioned = sketchRecordSchema.parse(onDraftChange.mock.calls[1]?.[0])
    expect(dimensioned.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "distance",
          firstPointId: line.startPointId,
          secondPointId: line.endPointId,
          value: expect.objectContaining({ value: 42 }),
        }),
      ]),
    )
    expect(screen.queryByRole("form", { name: "Exact geometry value" })).toBeNull()
  })

  it("continues a line chain while the exact-length affordance remains unopened", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "line",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)

    fireEvent.pointerDown(drawing, { clientX: 200, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 500, clientY: 300 })
    const firstSegment = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    view.rerender(
      viewportElement({
        draft: firstSegment,
        editorTool: "line",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )

    expect(await screen.findByRole("button", { name: /^Set exact Distance:/ })).toBeTruthy()
    expect(screen.queryByRole("form", { name: "Exact geometry value" })).toBeNull()
    fireEvent.pointerDown(drawing, { clientX: 650, clientY: 180 })

    expect(onDraftChange).toHaveBeenCalledTimes(2)
    const chained = sketchRecordSchema.parse(onDraftChange.mock.calls[1]?.[0])
    expect(sketchEntitiesOfType(chained, "line")).toHaveLength(2)
    expect(screen.queryByRole("form", { name: "Exact geometry value" })).toBeNull()
  })

  it("dismisses line precision without discarding the valid line", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "line",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)

    fireEvent.pointerDown(drawing, { clientX: 200, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 300 })
    const placed = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    view.rerender(
      viewportElement({
        draft: placed,
        editorTool: "line",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )

    const expression = await openCreationPrecisionEditor()
    fireEvent.keyDown(expression, { key: "Escape" })

    expect(screen.queryByRole("form", { name: "Exact geometry value" })).toBeNull()
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    expect(requiredSketchEntity(placed, "line")).toBeTruthy()
    fireEvent.pointerMove(drawing, { clientX: 700, clientY: 220 })
    expect(document.querySelector('[data-sketch-preview-tool="line"]')).toBeTruthy()
  })

  it("maps pointer input through the centered SVG letterbox", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: emptySketch,
      editorTool: "point",
      sketch: emptySketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 700,
      right: 800,
      bottom: 700,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 250 })

    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const point = requiredSketchEntity(updated, "point")
    expect(point.x).toBeCloseTo(50)
    expect(point.y).toBeCloseTo(25)
  })

  it("creates a midpoint line with persistent symmetry and optional exact length", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "midpoint-line",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 180 })
    expect(document.querySelector('[data-sketch-preview-tool="midpoint-line"]')).toBeTruthy()
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 180 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const draft = onDraftChange.mock.calls[0]?.[0]
    expect(draft.entities.filter(({ type }: { type: string }) => type === "point")).toHaveLength(3)
    expect(draft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(1)
    expect(draft.entities).toEqual(
      expect.arrayContaining([expect.objectContaining({ type: "point", construction: true })]),
    )
    expect(draft.constraints).toEqual([
      expect.objectContaining({ type: "midpoint" }),
      expect.objectContaining({ type: "fixed" }),
    ])
    view.rerender(
      viewportElement({
        draft,
        editorTool: "midpoint-line",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    await openCreationPrecisionEditor()
    expect(document.querySelector('[data-sketch-dimension-kind="distance"]')).toBeTruthy()
  })

  it("collects optional exact rectangle width and height beside the new geometry", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "rectangle",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)

    fireEvent.pointerDown(drawing, { clientX: 200, clientY: 360 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 180 })
    expect(document.querySelector('[data-sketch-preview-tool="rectangle"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 180 })

    const placed = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    view.rerender(
      viewportElement({
        draft: placed,
        editorTool: "rectangle",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    const width = await openCreationPrecisionEditor()
    expect(
      document.querySelector('[data-sketch-dimension-kind="horizontal-distance"]'),
    ).toBeTruthy()
    expect((width as HTMLInputElement).value).toBe("100 mm")
    fireEvent.change(width, { target: { value: "80 mm" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))

    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(2))
    expect(onDraftChange.mock.calls[1]?.[1]).toBe("replace")
    const widthDraft = sketchRecordSchema.parse(onDraftChange.mock.calls[1]?.[0])
    view.rerender(
      viewportElement({
        draft: widthDraft,
        editorTool: "rectangle",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    const height = await screen.findByRole("combobox", { name: "Exact geometry expression" })
    expect(document.querySelector('[data-sketch-dimension-kind="vertical-distance"]')).toBeTruthy()
    expect((height as HTMLInputElement).value).toBe("45 mm")
    fireEvent.change(height, { target: { value: "30 mm" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))

    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(3))
    expect(onDraftChange.mock.calls[2]?.[1]).toBe("replace")
    const dimensioned = sketchRecordSchema.parse(onDraftChange.mock.calls[2]?.[0])
    expect(dimensioned.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "horizontal-distance",
          value: expect.objectContaining({ value: 80 }),
        }),
        expect.objectContaining({
          type: "vertical-distance",
          value: expect.objectContaining({ value: 30 }),
        }),
      ]),
    )
    expect(screen.queryByRole("form", { name: "Exact geometry value" })).toBeNull()
  })

  it("offers exact width and height after creating a symmetric center rectangle", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "center-rectangle",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 180 })
    expect(document.querySelector('[data-sketch-preview-tool="center-rectangle"]')).toBeTruthy()
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 180 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        entities: expect.arrayContaining([
          expect.objectContaining({ type: "point", construction: true }),
          expect.objectContaining({ type: "line", construction: true }),
        ]),
        constraints: expect.arrayContaining([
          expect.objectContaining({ type: "horizontal" }),
          expect.objectContaining({ type: "parallel" }),
          expect.objectContaining({ type: "equal" }),
        ]),
      }),
    )
    const draft = onDraftChange.mock.calls[0]?.[0]
    expect(draft.entities.filter(({ type }: { type: string }) => type === "point")).toHaveLength(5)
    expect(draft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(8)
    expect(draft.constraints).toHaveLength(7)
    view.rerender(
      viewportElement({
        draft,
        editorTool: "center-rectangle",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    const width = await openCreationPrecisionEditor()
    expect(
      document.querySelector('[data-sketch-dimension-kind="horizontal-distance"]'),
    ).toBeTruthy()
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))
    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(2))
    const widthDraft = sketchRecordSchema.parse(onDraftChange.mock.calls[1]?.[0])
    view.rerender(
      viewportElement({
        draft: widthDraft,
        editorTool: "center-rectangle",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    expect(width).toBeTruthy()
    expect(document.querySelector('[data-sketch-dimension-kind="vertical-distance"]')).toBeTruthy()
  })

  it("creates a circumscribed polygon with typed sides and optional exact radius", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "circumscribed-polygon",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 560, clientY: 300 })
    expect(
      document.querySelector('[data-sketch-preview-tool="regular-polygon-radius"]'),
    ).toBeTruthy()
    expect(document.querySelector('[data-sketch-polygon-preview="circumscribed"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, { clientX: 560, clientY: 300 })
    expect(
      document.querySelector('[data-sketch-preview-tool="regular-polygon-sides"]'),
    ).toBeTruthy()
    expect(document.querySelector('[data-sketch-polygon-side-count="6"]')).toBeTruthy()
    fireEvent.pointerMove(drawing, { clientX: 640, clientY: 300 })
    const pointerSideCount = Number(
      document
        .querySelector("[data-sketch-polygon-side-count]")
        ?.getAttribute("data-sketch-polygon-side-count"),
    )
    expect(pointerSideCount).toBeGreaterThan(6)

    fireEvent.keyDown(drawing, { key: "8" })
    expect(document.querySelector('[data-sketch-polygon-side-count="8"]')?.textContent).toBe("8")
    fireEvent.keyDown(drawing, { key: "Enter" })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const draft = onDraftChange.mock.calls[0]?.[0]
    expect(draft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(8)
    expect(draft.entities.filter(({ type }: { type: string }) => type === "circle")).toEqual([
      expect.objectContaining({ construction: true }),
    ])
    expect(draft.constraints.filter(({ type }: { type: string }) => type === "equal")).toHaveLength(
      7,
    )
    view.rerender(
      viewportElement({
        draft,
        editorTool: "circumscribed-polygon",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    await openCreationPrecisionEditor()
    expect(document.querySelector('[data-sketch-dimension-kind="radius"]')).toBeTruthy()
  })

  it("keeps invalid inscribed polygon side input pending and commits one valid edit", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: emptySketch,
      editorTool: "inscribed-polygon",
      sketch: emptySketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 560, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 560, clientY: 300 })
    expect(document.querySelector('[data-sketch-polygon-preview="inscribed"]')).toBeTruthy()

    fireEvent.keyDown(drawing, { key: "2" })
    fireEvent.keyDown(drawing, { key: "Enter" })
    expect(onDraftChange).not.toHaveBeenCalled()
    expect(
      document.querySelector('[data-sketch-preview-tool="regular-polygon-sides"]'),
    ).toBeTruthy()
    fireEvent.keyDown(drawing, { key: "Backspace" })
    fireEvent.keyDown(drawing, { key: "4" })
    fireEvent.keyDown(drawing, { key: "Enter" })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const draft = onDraftChange.mock.calls[0]?.[0]
    expect(draft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(4)
    expect(
      draft.constraints.filter(({ type }: { type: string }) => type === "midpoint"),
    ).toHaveLength(4)
    expect(draft.constraints.filter(({ type }: { type: string }) => type === "equal")).toHaveLength(
      3,
    )
  })

  it("creates an aligned rectangle with persistent intent and optional exact sides", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "aligned-rectangle",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 220, clientY: 360 })
    fireEvent.pointerMove(drawing, { clientX: 520, clientY: 260 })
    expect(
      document.querySelector('[data-sketch-preview-tool="aligned-rectangle-end"]'),
    ).toBeTruthy()

    fireEvent.pointerDown(drawing, { clientX: 520, clientY: 260 })
    fireEvent.pointerMove(drawing, { clientX: 560, clientY: 140 })
    const widthPreview = document.querySelector(
      '[data-sketch-preview-tool="aligned-rectangle-width"]',
    )
    expect(widthPreview?.querySelector("polygon")).toBeTruthy()
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(drawing, { clientX: 560, clientY: 140 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const draft = onDraftChange.mock.calls[0]?.[0]
    expect(draft.entities.filter(({ type }: { type: string }) => type === "point")).toHaveLength(4)
    expect(draft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(4)
    expect(draft.constraints).toEqual([
      expect.objectContaining({ type: "perpendicular" }),
      expect.objectContaining({ type: "parallel" }),
      expect.objectContaining({ type: "parallel" }),
    ])
    view.rerender(
      viewportElement({
        draft,
        editorTool: "aligned-rectangle",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    await openCreationPrecisionEditor()
    expect(document.querySelector('[data-sketch-dimension-kind="distance"]')).toBeTruthy()
  })

  it("creates a centered aligned rectangle with a center axis and optional exact sides", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "centered-aligned-rectangle",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 560, clientY: 300 })
    expect(
      document.querySelector('[data-sketch-preview-tool="centered-aligned-rectangle-side"]'),
    ).toBeTruthy()

    fireEvent.pointerDown(drawing, { clientX: 560, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 520, clientY: 180 })
    const widthPreview = document.querySelector(
      '[data-sketch-preview-tool="centered-aligned-rectangle-width"]',
    )
    expect(widthPreview?.querySelector("polygon")).toBeTruthy()
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(drawing, { clientX: 520, clientY: 180 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const draft = onDraftChange.mock.calls[0]?.[0]
    expect(draft.entities.filter(({ type }: { type: string }) => type === "point")).toHaveLength(7)
    expect(draft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(5)
    expect(
      draft.entities.filter(
        ({ type, construction }: { construction: boolean; type: string }) =>
          type === "line" && construction,
      ),
    ).toHaveLength(1)
    expect(draft.constraints.map(({ type }: { type: string }) => type)).toEqual([
      "perpendicular",
      "parallel",
      "parallel",
      "midpoint",
      "midpoint",
      "midpoint",
      "fixed",
    ])
    view.rerender(
      viewportElement({
        draft,
        editorTool: "centered-aligned-rectangle",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    await openCreationPrecisionEditor()
    expect(document.querySelector('[data-sketch-dimension-kind="distance"]')).toBeTruthy()
  })

  it("creates a straight slot with analytical caps and optional exact length and width", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "slot",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 240, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 520, clientY: 300 })
    expect(document.querySelector('[data-sketch-preview-tool="slot-end"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, { clientX: 520, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 520, clientY: 180 })
    const widthPreview = document.querySelector('[data-sketch-preview-tool="slot-width"]')
    expect(widthPreview?.querySelectorAll("line")).toHaveLength(3)
    expect(widthPreview?.querySelectorAll("polyline")).toHaveLength(2)
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(drawing, { clientX: 520, clientY: 180 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const draft = onDraftChange.mock.calls[0]?.[0]
    expect(draft.entities.filter(({ type }: { type: string }) => type === "point")).toHaveLength(6)
    expect(draft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(3)
    expect(draft.entities.filter(({ type }: { type: string }) => type === "arc")).toHaveLength(2)
    expect(
      draft.entities.filter(
        ({ type, construction }: { construction: boolean; type: string }) =>
          type === "line" && construction,
      ),
    ).toHaveLength(1)
    expect(draft.constraints.map(({ type }: { type: string }) => type)).toEqual([
      "equal",
      "equal",
      "tangent",
      "tangent",
      "tangent",
    ])
    view.rerender(
      viewportElement({
        draft,
        editorTool: "slot",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    await openCreationPrecisionEditor()
    expect(document.querySelector('[data-sketch-dimension-kind="distance"]')).toBeTruthy()
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))
    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(2))
    const lengthDraft = sketchRecordSchema.parse(onDraftChange.mock.calls[1]?.[0])
    view.rerender(
      viewportElement({
        draft: lengthDraft,
        editorTool: "slot",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    expect(document.querySelector('[data-sketch-dimension-kind="diameter"]')).toBeTruthy()
  })

  it("creates a centered slot around a midpoint-constrained centerline with exact values", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "centered-slot",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 560, clientY: 300 })
    const endPreview = document.querySelector('[data-sketch-preview-tool="centered-slot-end"]')
    expect(endPreview?.querySelector("line")?.getAttribute("x1")).toBe("-40")
    expect(endPreview?.querySelector("line")?.getAttribute("x2")).toBe("40")
    fireEvent.pointerDown(drawing, { clientX: 560, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 560, clientY: 180 })
    const widthPreview = document.querySelector('[data-sketch-preview-tool="centered-slot-width"]')
    expect(widthPreview?.querySelectorAll("line")).toHaveLength(3)
    expect(widthPreview?.querySelectorAll("polyline")).toHaveLength(2)

    fireEvent.pointerDown(drawing, { clientX: 560, clientY: 180 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const draft = onDraftChange.mock.calls[0]?.[0]
    expect(draft.entities.filter(({ type }: { type: string }) => type === "point")).toHaveLength(7)
    expect(draft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(3)
    expect(draft.entities.filter(({ type }: { type: string }) => type === "arc")).toHaveLength(2)
    expect(draft.constraints.map(({ type }: { type: string }) => type)).toEqual([
      "midpoint",
      "equal",
      "equal",
      "tangent",
      "tangent",
      "tangent",
      "fixed",
    ])
    view.rerender(
      viewportElement({
        draft,
        editorTool: "centered-slot",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    await openCreationPrecisionEditor()
    expect(document.querySelector('[data-sketch-dimension-kind="distance"]')).toBeTruthy()
  })

  it("turns one selected line into a slot and retains optional width in Select", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const lineSketch = appendSketchLine(emptySketch, {
      construction: false,
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b247"),
      end: { kind: "new", point: { x: 24, y: 0 } },
      start: { kind: "new", point: { x: -24, y: 0 } },
    }).sketch
    const centerLine = lineSketch.entities.find((entity) => entity.type === "line")
    if (!centerLine) throw new Error("Expected the slot source line to exist.")
    const onDraftChange = vi.fn()
    const onEditorToolChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: lineSketch,
      editorTool: "slot-from-selection",
      onDraftChange,
      onEditorToolChange,
      selectedEntityIds: [centerLine.id],
      sketch: lineSketch,
      solveSketch,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerMove(drawing, { clientX: 400, clientY: 180 })
    const preview = document.querySelector('[data-sketch-preview-tool="slot-from-selection-width"]')
    expect(preview?.querySelectorAll("line")).toHaveLength(3)
    expect(preview?.querySelectorAll("polyline")).toHaveLength(2)
    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 180 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    expect(onEditorToolChange).toHaveBeenCalledWith("select")
    const draft = onDraftChange.mock.calls[0]?.[0]
    expect(draft.entities.filter(({ type }: { type: string }) => type === "point")).toHaveLength(6)
    expect(draft.entities.filter(({ type }: { type: string }) => type === "line")).toHaveLength(3)
    expect(draft.entities.filter(({ type }: { type: string }) => type === "arc")).toHaveLength(2)
    expect(
      draft.entities.find(({ id }: { id: string }) => id === centerLine.id)?.construction,
    ).toBe(true)
    expect(draft.constraints.map(({ type }: { type: string }) => type)).toEqual([
      "equal",
      "equal",
      "tangent",
      "tangent",
      "tangent",
    ])
    view.rerender(
      viewportElement({
        draft,
        editorTool: "select",
        onDraftChange,
        onEditorToolChange,
        selectedEntityIds: [],
        sketch: lineSketch,
        solveSketch,
      }),
    )
    await openCreationPrecisionEditor()
    expect(document.querySelector('[data-sketch-dimension-kind="diameter"]')).toBeTruthy()
  })

  it("offers optional exact radius for a three-point arc", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "three-point-arc",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 200, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 400, clientY: 160 })
    expect(
      document.querySelector('[data-sketch-preview-tool="three-point-arc-point"]'),
    ).toBeTruthy()
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 160 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const placed = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const arc = requiredSketchEntity(placed, "arc")
    expect(sketchEntitiesOfType(placed, "point")).toHaveLength(3)
    expect(placed.constraints).toEqual([])
    view.rerender(
      viewportElement({
        draft: placed,
        editorTool: "three-point-arc",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )

    const expression = await openCreationPrecisionEditor()
    expect(document.querySelector('[data-sketch-dimension-kind="radius"]')).toBeTruthy()
    fireEvent.change(expression, { target: { value: "45 mm" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))

    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(2))
    const dimensioned = sketchRecordSchema.parse(onDraftChange.mock.calls[1]?.[0])
    expect(dimensioned.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "radius",
          curveId: arc.id,
          value: expect.objectContaining({ value: 45 }),
        }),
      ]),
    )
    expect(onDraftChange.mock.calls[1]?.[1]).toBe("replace")
  })

  it("offers optional exact radius for a center-point arc", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "arc",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 150 })
    const placed = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const arc = requiredSketchEntity(placed, "arc")
    view.rerender(
      viewportElement({
        draft: placed,
        editorTool: "arc",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )

    const expression = await openCreationPrecisionEditor()
    expect(document.querySelector('[data-sketch-dimension-kind="radius"]')).toBeTruthy()
    fireEvent.change(expression, { target: { value: "35 mm" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))

    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(2))
    const dimensioned = sketchRecordSchema.parse(onDraftChange.mock.calls[1]?.[0])
    expect(dimensioned.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "radius",
          curveId: arc.id,
          value: expect.objectContaining({ value: 35 }),
        }),
      ]),
    )
    expect(onDraftChange.mock.calls[1]?.[1]).toBe("replace")
  })

  it("creates a tangent arc, returns to Line, and retains optional exact radius", async () => {
    const onDraftChange = vi.fn()
    const onEditorToolChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: sketch,
      editorTool: "tangent-arc",
      sketch,
      solveSketch,
      onDraftChange,
      onEditorToolChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    const startPoint = pointEntities[0]
    if (!startPoint) throw new Error("The rectangle fixture must contain a point.")
    const pointElement = document.querySelector(`[data-sketch-entity-id="${startPoint.id}"]`)
    if (!pointElement) throw new Error("The tangent start point must be rendered.")

    fireEvent.pointerDown(pointElement)
    fireEvent.pointerMove(drawing, { clientX: 520, clientY: 180 })
    expect(document.querySelector('[data-sketch-preview-tool="tangent-arc"]')).toBeTruthy()
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(drawing, { clientX: 520, clientY: 180 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const draft = onDraftChange.mock.calls[0]?.[0]
    expect(draft.entities.filter(({ type }: { type: string }) => type === "arc")).toHaveLength(1)
    expect(draft.constraints).toEqual(
      expect.arrayContaining([expect.objectContaining({ type: "tangent" })]),
    )
    expect(onEditorToolChange).toHaveBeenCalledWith("line")
    view.rerender(
      viewportElement({
        draft,
        editorTool: "line",
        sketch,
        solveSketch,
        onDraftChange,
        onEditorToolChange,
      }),
    )
    await openCreationPrecisionEditor()
    expect(document.querySelector('[data-sketch-dimension-kind="radius"]')).toBeTruthy()
  })

  it("offers optional exact diameter after center-point circle placement", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "circle",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 560, clientY: 300 })
    const placed = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const circle = requiredSketchEntity(placed, "circle")
    view.rerender(
      viewportElement({
        draft: placed,
        editorTool: "circle",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )

    const expression = await openCreationPrecisionEditor()
    expect(document.querySelector('[data-sketch-dimension-kind="diameter"]')).toBeTruthy()
    expect((expression as HTMLInputElement).value).toBe("80 mm")
    fireEvent.change(expression, { target: { value: "50 mm" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))

    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(2))
    const dimensioned = sketchRecordSchema.parse(onDraftChange.mock.calls[1]?.[0])
    expect(dimensioned.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "diameter",
          curveId: circle.id,
          value: expect.objectContaining({ value: 50 }),
        }),
      ]),
    )
    expect(onDraftChange.mock.calls[1]?.[1]).toBe("replace")
  })

  it("offers optional exact diameter for a three-point circle", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "three-point-circle",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 200, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 400, clientY: 160 })
    expect(
      document.querySelector('[data-sketch-preview-tool="three-point-circle-third"]'),
    ).toBeTruthy()
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 160 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const placed = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const circle = requiredSketchEntity(placed, "circle")
    expect(sketchEntitiesOfType(placed, "point")).toHaveLength(4)
    expect(placed.constraints).toHaveLength(3)
    expect(placed.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ type: "point-on-curve" }),
        expect.objectContaining({ type: "point-on-curve" }),
        expect.objectContaining({ type: "point-on-curve" }),
      ]),
    )
    view.rerender(
      viewportElement({
        draft: placed,
        editorTool: "three-point-circle",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )

    const expression = await openCreationPrecisionEditor()
    expect(document.querySelector('[data-sketch-dimension-kind="diameter"]')).toBeTruthy()
    fireEvent.change(expression, { target: { value: "70 mm" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))

    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(2))
    const dimensioned = sketchRecordSchema.parse(onDraftChange.mock.calls[1]?.[0])
    expect(dimensioned.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "diameter",
          curveId: circle.id,
          value: expect.objectContaining({ value: 70 }),
        }),
      ]),
    )
    expect(onDraftChange.mock.calls[1]?.[1]).toBe("replace")
  })

  it("previews four cubic Bezier clicks and inserts one stable draft edit", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "cubic-bezier",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    expect(document.querySelector("[data-sketch-spline-instruction]")?.textContent).toContain(
      "Place the start point",
    )
    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 400, clientY: 100 })
    expect(document.querySelector("[data-sketch-spline-control-polygon]")).toBeTruthy()
    expect(document.querySelector("[data-sketch-spline-instruction]")?.textContent).toContain(
      "first control",
    )
    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 100 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 100 })
    expect(
      document.querySelector("[data-sketch-spline-preview-curve]")?.getAttribute("d"),
    ).toContain(" C ")
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 100 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 300 })
    expect(document.querySelector("[data-sketch-spline-instruction]")?.textContent).toContain(
      "end point",
    )
    expect(onDraftChange).not.toHaveBeenCalled()
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 300 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const placed = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const cubic = requiredSketchEntity(placed, "cubic-bezier")
    expect(placed.entities).toHaveLength(5)
    expect(placed.constraints).toEqual([])
    expect(
      new Set([cubic.startPointId, cubic.control1PointId, cubic.control2PointId, cubic.endPointId])
        .size,
    ).toBe(4)
    expect(document.querySelector('[data-sketch-preview-tool="cubic-bezier"]')).toBeNull()
    expect(emptySketch.entities).toEqual([])
    view.rerender(
      viewportElement({
        draft: placed,
        editorTool: "select",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    const controls = document.querySelectorAll('[data-sketch-point-role="bezier-control"]')
    expect(controls).toHaveLength(2)
    expect([...controls].map((marker) => marker.getAttribute("data-sketch-point-id"))).toEqual([
      cubic.control1PointId,
      cubic.control2PointId,
    ])
    expect(controls[0]?.getAttribute("rx")).toBe("0")
    expect(controls[0]?.getAttribute("transform")).toMatch(/^rotate\(45 /)
    const handles = document.querySelectorAll(`[data-sketch-bezier-handles="${cubic.id}"] line`)
    expect(handles).toHaveLength(2)
    expect(handles[0]?.getAttribute("data-sketch-handle-anchor-id")).toBe(cubic.startPointId)
    expect(handles[0]?.getAttribute("data-sketch-handle-control-id")).toBe(cubic.control1PointId)
    expect(handles[1]?.getAttribute("data-sketch-handle-anchor-id")).toBe(cubic.endPointId)
    expect(handles[1]?.getAttribute("data-sketch-handle-control-id")).toBe(cubic.control2PointId)
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    view.rerender(
      viewportElement({
        draft: placed,
        editorTool: "select",
        interactive: false,
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    expect(document.querySelectorAll('[data-sketch-point-role="bezier-control"]')).toHaveLength(2)
    expect(
      document.querySelectorAll(`[data-sketch-bezier-handles="${cubic.id}"] line`),
    ).toHaveLength(2)
    expect(onDraftChange).toHaveBeenCalledTimes(1)
  })

  it("cancels a partial cubic preview with Escape without publishing a draft", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn(),
      onEditorToolChange = vi.fn()
    renderViewport({
      draft: emptySketch,
      editorTool: "cubic-bezier",
      sketch: emptySketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
      onEditorToolChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 100 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 100 })
    expect(document.querySelector("[data-sketch-spline-preview-curve]")).toBeTruthy()
    fireEvent.keyDown(drawing, { key: "Escape" })
    expect(document.querySelector("[data-sketch-spline-preview-curve]")).toBeNull()
    expect(onDraftChange).not.toHaveBeenCalled()
    expect(onEditorToolChange).not.toHaveBeenCalled()
  })

  it("keeps cubic creation pending when an endpoint tangent would collapse", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: emptySketch,
      editorTool: "cubic-bezier",
      sketch: emptySketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    expect(document.querySelector("[data-sketch-spline-instruction]")?.textContent).toContain(
      "first control",
    )
    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 100 })
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 100 })
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 100 })
    expect(onDraftChange).not.toHaveBeenCalled()
    expect(document.querySelector("[data-sketch-spline-instruction]")?.textContent).toContain(
      "end point",
    )
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 300 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
  })

  it("previews an interpolating spline and finishes it open with a repeated pick", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: emptySketch,
      editorTool: "spline",
      sketch: emptySketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const instruction = () =>
      document.querySelector("[data-sketch-interpolated-spline-instruction]")?.textContent
    expect(instruction()).toContain("Click the first through-point")
    fireEvent.pointerDown(drawing, { clientX: 300, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 400, clientY: 200 })
    expect(
      document.querySelector("[data-sketch-interpolated-spline-preview]")?.getAttribute("d"),
    ).toContain(" C ")
    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 200 })
    fireEvent.pointerDown(drawing, { clientX: 500, clientY: 300 })
    expect(instruction()).toContain("3 through-points")
    expect(document.querySelectorAll("[data-sketch-spline-through-point]")).toHaveLength(3)
    expect(document.querySelector("[data-sketch-spline-close-target]")).toBeTruthy()
    expect(onDraftChange).not.toHaveBeenCalled()
    // The second press of a double-click repeats the last through-point and finishes.
    fireEvent.pointerDown(drawing, { clientX: 500, clientY: 300 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const placed = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const cubics = placed.entities.filter(({ type }) => type === "cubic-bezier")
    expect(cubics).toHaveLength(2)
    expect(placed.entities.filter(({ type }) => type === "point")).toHaveLength(3 + 2 * 2)
    expect(placed.constraints.map(({ type }) => type)).toEqual(["tangent-join"])
    expect(document.querySelector("[data-sketch-interpolated-spline-preview]")).toBeNull()
    expect(instruction()).toContain("Click the first through-point")
  })

  it("keeps a pending spline usable when Undo removes a snapped existing through-point", () => {
    const anchorId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-00000000a001")
    const anchored = sketchRecordSchema.parse({
      ...sketch,
      entities: [
        { schemaVersion: 0, id: anchorId, type: "point", construction: false, x: 10, y: 10 },
      ],
      constraints: [],
    })
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: anchored,
      editorTool: "spline",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    // The first pick snaps to the existing point; the second is a new point.
    fireEvent.pointerDown(drawing, clientPointForSketch(drawing, { x: 10, y: 10 }))
    fireEvent.pointerDown(drawing, clientPointForSketch(drawing, { x: 40, y: 30 }))
    fireEvent.pointerMove(drawing, clientPointForSketch(drawing, { x: 50, y: 20 }))
    expect(document.querySelectorAll("[data-sketch-spline-through-point]")).toHaveLength(2)
    // Undo removes the snapped point while the gesture is still pending.
    view.rerender(
      viewportElement({
        draft: emptySketch,
        editorTool: "spline",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )
    fireEvent.pointerMove(drawing, clientPointForSketch(drawing, { x: 10, y: 10 }))
    expect(document.querySelectorAll("[data-sketch-spline-through-point]")).toHaveLength(1)
    fireEvent.keyDown(drawing, { key: "Enter" })
    expect(onDraftChange).not.toHaveBeenCalled()
    fireEvent.pointerDown(drawing, clientPointForSketch(drawing, { x: 70, y: 10 }))
    fireEvent.keyDown(drawing, { key: "Enter" })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const placed = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    expect(placed.entities.some(({ id }) => id === anchorId)).toBe(false)
    expect(placed.entities.filter(({ type }) => type === "cubic-bezier")).toHaveLength(1)
  })

  it("closes a spline on the first through-point or with Shift+Enter and finishes with Enter", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: emptySketch,
      editorTool: "spline",
      sketch: emptySketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pickTriangle = () => {
      fireEvent.pointerDown(drawing, { clientX: 300, clientY: 300 })
      fireEvent.pointerDown(drawing, { clientX: 400, clientY: 150 })
      fireEvent.pointerDown(drawing, { clientX: 500, clientY: 300 })
    }
    const lastDraft = () =>
      sketchRecordSchema.parse(onDraftChange.mock.calls[onDraftChange.mock.calls.length - 1]?.[0])
    const joins = () => lastDraft().constraints.filter(({ type }) => type === "tangent-join")

    pickTriangle()
    // A pick within the inference tolerance of the first through-point closes the loop.
    fireEvent.pointerDown(drawing, { clientX: 302, clientY: 301 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    expect(lastDraft().entities.filter(({ type }) => type === "cubic-bezier")).toHaveLength(3)
    expect(joins()).toHaveLength(3)

    pickTriangle()
    fireEvent.keyDown(drawing, { key: "Enter", shiftKey: true })
    expect(onDraftChange).toHaveBeenCalledTimes(2)
    expect(joins()).toHaveLength(3)

    pickTriangle()
    fireEvent.keyDown(drawing, { key: "Enter" })
    expect(onDraftChange).toHaveBeenCalledTimes(3)
    expect(joins()).toHaveLength(1)

    // One through-point cannot finish, and Escape discards the pending picks.
    fireEvent.pointerDown(drawing, { clientX: 300, clientY: 300 })
    fireEvent.keyDown(drawing, { key: "Enter" })
    fireEvent.keyDown(drawing, { key: "Escape" })
    expect(document.querySelector("[data-sketch-spline-through-point]")).toBeNull()
    expect(onDraftChange).toHaveBeenCalledTimes(3)
  })

  it("previews and creates an exact center-point ellipse as one draft edit", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: emptySketch,
      editorTool: "ellipse",
      sketch: emptySketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 400, clientY: 100 })
    const preview = document.querySelector('[data-sketch-preview-tool="ellipse-secondary"]')
    expect(preview?.querySelector("ellipse")).toBeTruthy()
    expect(preview?.querySelectorAll("line")).toHaveLength(2)
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 100 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const draft = onDraftChange.mock.calls[0]?.[0] as SketchRecord
    const ellipse = requiredSketchEntity(draft, "ellipse")
    expect(sketchEntitiesOfType(draft, "point")).toHaveLength(3)
    expect(draft.constraints).toEqual([
      expect.objectContaining({ type: "fixed", pointId: ellipse.centerPointId }),
    ])
    const center = requiredSketchEntity(draft, "point", ellipse.centerPointId)
    const primary = requiredSketchEntity(draft, "point", ellipse.primaryAxisPointId)
    const secondary = requiredSketchEntity(draft, "point", ellipse.secondaryAxisPointId)
    const primaryVector = { x: primary.x - center.x, y: primary.y - center.y }
    const secondaryVector = { x: secondary.x - center.x, y: secondary.y - center.y }
    expect(primaryVector.x * secondaryVector.x + primaryVector.y * secondaryVector.y).toBeCloseTo(0)
    expect(Math.hypot(primaryVector.x, primaryVector.y)).toBeGreaterThan(0)
    expect(Math.hypot(secondaryVector.x, secondaryVector.y)).toBeGreaterThan(0)

    cleanup()
    renderViewport({
      draft,
      editorTool: "select",
      sketch: draft,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const rendered = document.querySelector(
      `[data-sketch-entity-id="${ellipse.id}"][data-sketch-entity-type="ellipse"]`,
    )
    expect(rendered?.tagName.toLowerCase()).toBe("ellipse")
    expect(rendered?.getAttribute("transform")).toContain("rotate(")
  })

  it("collects optional exact ellipse axes beside their authored directions", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "ellipse",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 180 })
    const placed = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const ellipse = requiredSketchEntity(placed, "ellipse")
    view.rerender(
      viewportElement({
        draft: placed,
        editorTool: "ellipse",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )

    const primary = await openCreationPrecisionEditor()
    expect(
      document.querySelector('[data-sketch-dimension-kind="primary-axis-diameter"]'),
    ).toBeTruthy()
    fireEvent.change(primary, { target: { value: "120 mm" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))
    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(2))
    const primaryDraft = sketchRecordSchema.parse(onDraftChange.mock.calls[1]?.[0])
    view.rerender(
      viewportElement({
        draft: primaryDraft,
        editorTool: "ellipse",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )

    const secondary = await screen.findByRole("combobox", {
      name: "Exact geometry expression",
    })
    expect(
      document.querySelector('[data-sketch-dimension-kind="secondary-axis-diameter"]'),
    ).toBeTruthy()
    fireEvent.change(secondary, { target: { value: "60 mm" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))
    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(3))

    const dimensioned = sketchRecordSchema.parse(onDraftChange.mock.calls[2]?.[0])
    expect(dimensioned.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "primary-axis-diameter",
          curveId: ellipse.id,
          value: expect.objectContaining({ value: 120 }),
        }),
        expect.objectContaining({
          type: "secondary-axis-diameter",
          curveId: ellipse.id,
          value: expect.objectContaining({ value: 60 }),
        }),
      ]),
    )
    expect(onDraftChange.mock.calls[1]?.[1]).toBe("replace")
    expect(onDraftChange.mock.calls[2]?.[1]).toBe("replace")
  })

  it("offers optional exact axes for an elliptical arc", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: emptySketch,
      editorTool: "elliptical-arc",
      sketch: emptySketch,
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 400, clientY: 300 })
    fireEvent.pointerDown(drawing, { clientX: 600, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 500, clientY: 200 })
    expect(
      document.querySelector('[data-sketch-preview-tool="elliptical-arc-start"] ellipse'),
    ).toBeTruthy()

    fireEvent.pointerDown(drawing, { clientX: 500, clientY: 200 })
    fireEvent.pointerMove(drawing, { clientX: 200, clientY: 300 })
    const arcPreview = document.querySelector('[data-sketch-preview-tool="elliptical-arc-end"]')
    expect(arcPreview?.querySelector("ellipse")).toBeTruthy()
    expect(arcPreview?.querySelector("polyline")).toBeTruthy()
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerDown(drawing, { clientX: 200, clientY: 300 })
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const placed = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const ellipticalArc = requiredSketchEntity(placed, "elliptical-arc")
    expect(sketchEntitiesOfType(placed, "point")).toHaveLength(5)
    expect(placed.constraints).toEqual([
      expect.objectContaining({ type: "fixed", pointId: ellipticalArc.centerPointId }),
    ])
    view.rerender(
      viewportElement({
        draft: placed,
        editorTool: "elliptical-arc",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )

    const primary = await openCreationPrecisionEditor()
    expect(
      document.querySelector('[data-sketch-dimension-kind="primary-axis-diameter"]'),
    ).toBeTruthy()
    fireEvent.change(primary, { target: { value: "100 mm" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))
    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(2))
    const primaryDraft = sketchRecordSchema.parse(onDraftChange.mock.calls[1]?.[0])
    view.rerender(
      viewportElement({
        draft: primaryDraft,
        editorTool: "elliptical-arc",
        sketch: emptySketch,
        solveSketch,
        onDraftChange,
      }),
    )

    const secondary = await screen.findByRole("combobox", {
      name: "Exact geometry expression",
    })
    expect(
      document.querySelector('[data-sketch-dimension-kind="secondary-axis-diameter"]'),
    ).toBeTruthy()
    fireEvent.change(secondary, { target: { value: "50 mm" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))
    await waitFor(() => expect(onDraftChange).toHaveBeenCalledTimes(3))
    const dimensioned = sketchRecordSchema.parse(onDraftChange.mock.calls[2]?.[0])
    expect(dimensioned.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "primary-axis-diameter",
          curveId: ellipticalArc.id,
          value: expect.objectContaining({ value: 100 }),
        }),
        expect.objectContaining({
          type: "secondary-axis-diameter",
          curveId: ellipticalArc.id,
          value: expect.objectContaining({ value: 50 }),
        }),
      ]),
    )
    expect(onDraftChange.mock.calls[1]?.[1]).toBe("replace")
    expect(onDraftChange.mock.calls[2]?.[1]).toBe("replace")

    cleanup()
    renderViewport({
      draft: dimensioned,
      editorTool: "select",
      sketch: dimensioned,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const rendered = document.querySelector(
      `[data-sketch-entity-id="${ellipticalArc.id}"][data-sketch-entity-type="elliptical-arc"]`,
    )
    expect(rendered?.tagName.toLowerCase()).toBe("polyline")
    expect(rendered?.getAttribute("points")?.split(" ").length).toBeGreaterThan(8)
  })

  it("previews horizontal inference before applying the automatic constraint", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    renderViewport({
      draft: emptySketch,
      editorTool: "line",
      sketch: emptySketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerDown(drawing, { clientX: 200, clientY: 300 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 302 })

    expect(document.querySelector('[data-sketch-inference="horizontal"]')).toBeTruthy()
  })

  it("suppresses inference with Shift and persists a midpoint point relation", () => {
    const onDraftChange = vi.fn()
    renderViewport({
      draft: sketch,
      editorTool: "point",
      sketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerMove(drawing, { clientX: 400, clientY: 324, shiftKey: true })
    expect(document.querySelector('[data-sketch-inference="midpoint"]')).toBeNull()
    expect(document.querySelector("[data-sketch-inference-source]")).toBeNull()
    fireEvent.pointerMove(drawing, { clientX: 400, clientY: 324 })
    expect(document.querySelector('[data-sketch-inference="midpoint"]')).toBeTruthy()
    const referenceLine = sketch.entities.find((entity) => entity.type === "line")
    if (!referenceLine) throw new Error("The midpoint fixture requires a line.")
    expect(
      document.querySelector(`[data-sketch-inference-source="${referenceLine.id}"]`),
    ).toBeTruthy()
    const referenceLineElement = document.querySelector(
      `[data-sketch-entity-id="${referenceLine.id}"]`,
    )
    if (!referenceLineElement) throw new Error("The midpoint source line must be rendered.")
    fireEvent.pointerDown(referenceLineElement, { clientX: 400, clientY: 324 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const draft = onDraftChange.mock.calls[0]?.[0]
    const createdPoint = draft.entities
      .filter(({ type }: { type: string }) => type === "point")
      .at(-1)
    if (!createdPoint) throw new Error("Midpoint inference must create a point.")
    expect(draft.constraints).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          type: "midpoint",
          pointId: createdPoint.id,
          lineId: referenceLine?.id,
        }),
      ]),
    )
  })

  it("persists perpendicular inference for a connected non-axis line", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const diagonalSketch = appendSketchLine(emptySketch, {
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b243"),
      start: { kind: "new", point: { x: -30, y: -20 } },
      end: { kind: "new", point: { x: 0, y: 0 } },
    }).sketch
    const referenceLine = diagonalSketch.entities.find((entity) => entity.type === "line")
    if (!referenceLine) throw new Error("The diagonal fixture must contain a line.")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: diagonalSketch,
      editorTool: "line",
      sketch: diagonalSketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    const pointElement = document.querySelector(
      `[data-sketch-entity-id="${referenceLine.endPointId}"]`,
    )
    if (!pointElement) throw new Error("The diagonal endpoint must be rendered.")

    fireEvent.pointerDown(
      pointElement,
      clientPointForSketch(
        drawing,
        requiredSketchEntity(diagonalSketch, "point", referenceLine.endPointId),
      ),
    )
    fireEvent.pointerMove(drawing, { clientX: 380, clientY: 140 })
    expect(document.querySelector('[data-sketch-direction-inference="perpendicular"]')).toBeTruthy()
    expect(
      document.querySelector(`[data-sketch-inference-source="${referenceLine.id}"]`),
    ).toBeTruthy()
    fireEvent.pointerDown(drawing, { clientX: 380, clientY: 140 })

    const draft = onDraftChange.mock.calls[0]?.[0]
    const createdLine = draft.entities
      .filter(({ type }: { type: string }) => type === "line")
      .at(-1)
    if (!createdLine) throw new Error("Perpendicular inference must create a line.")
    expect(draft.constraints).toEqual([
      expect.objectContaining({
        type: "perpendicular",
        firstEntityId: referenceLine.id,
        secondEntityId: createdLine.id,
      }),
    ])
  })

  it("persists tangent inference when Line continues from an arc endpoint", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const arcSketch = appendSketchArc(emptySketch, {
      center: { x: 0, y: 0 },
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b244"),
      start: { x: 10, y: 0 },
      end: { x: 0, y: 10 },
    }).sketch
    const arc = arcSketch.entities.find((entity) => entity.type === "arc")
    if (!arc) throw new Error("The arc fixture must contain an arc.")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: arcSketch,
      editorTool: "line",
      sketch: arcSketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    const startPoint = document.querySelector(`[data-sketch-entity-id="${arc.startPointId}"]`)
    if (!startPoint) throw new Error("The arc start point must be rendered.")

    fireEvent.pointerDown(
      startPoint,
      clientPointForSketch(drawing, requiredSketchEntity(arcSketch, "point", arc.startPointId)),
    )
    fireEvent.pointerMove(drawing, { clientX: 420, clientY: 200 })
    expect(document.querySelector('[data-sketch-direction-inference="tangent"]')).toBeTruthy()
    expect(document.querySelector(`[data-sketch-inference-source="${arc.id}"]`)).toBeTruthy()
    fireEvent.pointerDown(drawing, { clientX: 420, clientY: 200 })

    const draft = onDraftChange.mock.calls[0]?.[0]
    const createdLine = draft.entities
      .filter(({ type }: { type: string }) => type === "line")
      .at(-1)
    if (!createdLine) throw new Error("Tangent inference must create a line.")
    expect(draft.constraints).toEqual([
      expect.objectContaining({ type: "tangent", arcId: arc.id, lineId: createdLine.id }),
    ])
  })

  it("persists authored arc midpoint inference as one durable constraint", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const arcSketch = appendSketchArc(emptySketch, {
      center: { x: 0, y: 0 },
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b245"),
      start: { x: 10, y: 0 },
      end: { x: 0, y: 10 },
    }).sketch
    const arc = requiredSketchEntity(arcSketch, "arc")
    const onDraftChange = vi.fn()
    renderViewport({
      draft: arcSketch,
      editorTool: "point",
      sketch: arcSketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: 7.2, y: 7.2 })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="midpoint"]')).toBeTruthy()
    expect(document.querySelector(`[data-sketch-inference-source="${arc.id}"]`)).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const createdPoint = sketchEntitiesOfType(updated, "point").find(
      ({ id }) => !arcSketch.entities.some((entity) => entity.id === id),
    )
    expect(updated.constraints).toEqual([
      expect.objectContaining({
        type: "arc-midpoint",
        pointId: createdPoint?.id,
        arcId: arc.id,
      }),
    ])
  })

  it("persists an authored ellipse quadrant with an accessible constraint glyph", async () => {
    const user = userEvent.setup()
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const ellipseSketch = appendSketchEllipse(emptySketch, {
      center: { kind: "new", point: { x: 0, y: 0 } },
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b246"),
      primaryAxisPoint: { kind: "new", point: { x: 10, y: 0 } },
      secondaryRadiusPoint: { x: 0, y: 5 },
    }).sketch
    const ellipse = requiredSketchEntity(ellipseSketch, "ellipse")
    const onDraftChange = vi.fn()
    const view = renderViewport({
      draft: ellipseSketch,
      editorTool: "point",
      sketch: ellipseSketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, { x: -10.2, y: 0.1 })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="quadrant"]')).toBeTruthy()
    expect(document.querySelector(`[data-sketch-inference-source="${ellipse.id}"]`)).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const createdPoint = sketchEntitiesOfType(updated, "point").find(
      ({ id }) => !ellipseSketch.entities.some((entity) => entity.id === id),
    )
    expect(updated.constraints).toEqual([
      expect.objectContaining({
        type: "ellipse-quadrant",
        pointId: createdPoint?.id,
        ellipseId: ellipse.id,
        axis: "primary",
        side: "negative",
      }),
    ])
    view.rerender(
      viewportElement({
        draft: updated,
        editorTool: "point",
        sketch: updated,
        solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
        onDraftChange,
      }),
    )
    const glyph = await screen.findByRole("button", { name: "Select constraint Quadrant" })
    await user.hover(glyph)
    expect(await screen.findByRole("tooltip", { name: "Select constraint Quadrant" })).toBeTruthy()
  })

  it("persists an exact point-on-ellipse relation away from the ellipse axes", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const ellipseSketch = appendSketchEllipse(emptySketch, {
      center: { kind: "new", point: { x: 0, y: 0 } },
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b247"),
      primaryAxisPoint: { kind: "new", point: { x: 10, y: 0 } },
      secondaryRadiusPoint: { x: 0, y: 5 },
    }).sketch
    const ellipse = requiredSketchEntity(ellipseSketch, "ellipse")
    const onDraftChange = vi.fn()
    const view = renderViewport({
      draft: ellipseSketch,
      editorTool: "point",
      sketch: ellipseSketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, {
      x: 10 / Math.sqrt(2),
      y: 5 / Math.sqrt(2),
    })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="point-on-curve"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const createdPoint = sketchEntitiesOfType(updated, "point").find(
      ({ id }) => !ellipseSketch.entities.some((entity) => entity.id === id),
    )
    expect(updated.constraints).toEqual([
      expect.objectContaining({
        type: "point-on-ellipse",
        pointId: createdPoint?.id,
        ellipseId: ellipse.id,
      }),
    ])
    view.rerender(
      viewportElement({
        draft: updated,
        editorTool: "point",
        sketch: updated,
        solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
        onDraftChange,
      }),
    )
    expect(
      await screen.findByRole("button", { name: "Select constraint Point on curve" }),
    ).toBeTruthy()
  })

  it("persists an exact point-on-elliptical-arc relation on the bounded sweep", async () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const arcSketch = appendSketchEllipticalArc(emptySketch, {
      center: { kind: "new", point: { x: 0, y: 0 } },
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b24a"),
      endPoint: { kind: "new", point: { x: 0, y: 5 } },
      primaryAxisPoint: { kind: "new", point: { x: 10, y: 0 } },
      secondaryAxisPoint: { x: 0, y: 5 },
      startPoint: { kind: "new", point: { x: 10, y: 0 } },
    }).sketch
    const arc = requiredSketchEntity(arcSketch, "elliptical-arc")
    const onDraftChange = vi.fn()
    const view = renderViewport({
      draft: arcSketch,
      editorTool: "point",
      sketch: arcSketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const pointer = clientPointForSketch(drawing, {
      x: 10 / Math.sqrt(2),
      y: 5 / Math.sqrt(2),
    })

    fireEvent.pointerMove(drawing, pointer)
    expect(document.querySelector('[data-sketch-inference="point-on-curve"]')).toBeTruthy()
    fireEvent.pointerDown(drawing, pointer)

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const createdPoint = sketchEntitiesOfType(updated, "point").find(
      ({ id }) => !arcSketch.entities.some((entity) => entity.id === id),
    )
    expect(updated.constraints).toEqual([
      expect.objectContaining({
        type: "point-on-elliptical-arc",
        pointId: createdPoint?.id,
        ellipticalArcId: arc.id,
      }),
    ])
    view.rerender(
      viewportElement({
        draft: updated,
        editorTool: "point",
        sketch: updated,
        solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
        onDraftChange,
      }),
    )
    expect(
      await screen.findByRole("button", { name: "Select constraint Point on curve" }),
    ).toBeTruthy()
  })

  it("renders selectable geometric constraint glyphs and driving dimension labels", () => {
    const onConstraintSelectionChange = vi.fn()
    renderViewport({
      draft: rectangleFixture,
      sketch: rectangleFixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onConstraintSelectionChange,
    })

    expect(
      document.querySelector(
        '[data-sketch-constraint-kind="geometric"][data-sketch-constraint-source="internal"]',
      ),
    ).toBeTruthy()
    const dimension = document.querySelector('[data-sketch-constraint-kind="dimension"]')
    expect(dimension).toBeTruthy()
    fireEvent.click(dimension as Element)
    expect(onConstraintSelectionChange).toHaveBeenCalledWith(
      rectangleFixture.constraints.find((constraint) => "value" in constraint)?.id,
    )
  })

  it("highlights a constraint's related geometry on pointer hover and keyboard focus", () => {
    const constraint = sketch.constraints.find(({ type }) => type === "horizontal")
    if (!constraint || !("lineId" in constraint)) {
      throw new Error("The rectangle fixture must contain a horizontal line constraint.")
    }
    renderViewport({
      draft: sketch,
      sketch,
      selectedEntityIds: [constraint.lineId],
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const glyph = document.querySelector(`[data-sketch-constraint-id="${constraint.id}"]`)
    if (!glyph) throw new Error("The horizontal constraint annotation must be rendered.")

    fireEvent.pointerEnter(glyph)
    expect(
      document.querySelector(`[data-sketch-constraint-related-entity="${constraint.lineId}"]`),
    ).toBeTruthy()
    fireEvent.pointerLeave(glyph)
    expect(document.querySelector("[data-sketch-constraint-related-entity-layer]")).toBeNull()

    fireEvent.focus(glyph)
    expect(
      document.querySelector(`[data-sketch-constraint-related-entity="${constraint.lineId}"]`),
    ).toBeTruthy()
    fireEvent.blur(glyph)
    expect(document.querySelector("[data-sketch-constraint-related-entity-layer]")).toBeNull()
  })

  it.each(["Delete", "Backspace"])("removes a focused constraint directly with %s", (key) => {
    const constraint = sketch.constraints.find(({ type }) => type === "horizontal")
    if (!constraint) throw new Error("The rectangle fixture must contain a horizontal constraint.")
    const onConstraintSelectionChange = vi.fn()
    const onDraftChange = vi.fn()
    renderViewport({
      draft: sketch,
      selectedConstraintId: constraint.id,
      sketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onConstraintSelectionChange,
      onDraftChange,
    })
    const glyph = document.querySelector(`[data-sketch-constraint-id="${constraint.id}"]`)
    if (!glyph) throw new Error("The horizontal constraint annotation must be rendered.")

    fireEvent.click(glyph)
    fireEvent.keyDown(glyph, { key })

    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        constraints: expect.not.arrayContaining([expect.objectContaining({ id: constraint.id })]),
      }),
    )
    expect(onConstraintSelectionChange).toHaveBeenLastCalledWith(null)
  })

  it("keeps the selected constraint and its endpoints highlighted without changing geometry selection", () => {
    const constraint = sketch.constraints.find(({ type }) => type === "horizontal")
    if (!constraint || !("lineId" in constraint))
      throw new Error("The fixture needs a horizontal constraint.")
    const line = requiredSketchEntity(sketch, "line", constraint.lineId)
    const selectedEntityIds = sketchEntitiesOfType(sketch, "line")
      .slice(1, 3)
      .map(({ id }) => id)
    const onSelectionChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: sketch,
      sketch,
      selectedConstraintId: constraint.id,
      selectedEntityIds,
      onSelectionChange,
      solveSketch,
    })

    const annotation = screen.getByRole("button", {
      name: "Select constraint Horizontal",
      pressed: true,
    })
    expect(annotation.getAttribute("aria-pressed")).toBe("true")
    expect(annotation.className).toContain("ring-selection")
    for (const id of [line.id, line.startPointId, line.endPointId]) {
      expect(document.querySelector(`[data-sketch-constraint-related-entity="${id}"]`)).toBeTruthy()
    }
    fireEvent.pointerEnter(annotation)
    fireEvent.pointerLeave(annotation)
    expect(
      document.querySelector(`[data-sketch-constraint-related-entity="${line.id}"]`),
    ).toBeTruthy()
    expect(onSelectionChange).not.toHaveBeenCalled()

    view.rerender(
      viewportElement({ draft: sketch, sketch, selectedEntityIds, onSelectionChange, solveSketch }),
    )
    expect(document.querySelector("[data-sketch-constraint-related-entity-layer]")).toBeNull()
    expect(onSelectionChange).not.toHaveBeenCalled()
  })

  it("shows orientation badges for selected or hovered geometry and keeps their constraint identity", async () => {
    const constraint = sketch.constraints.find(({ type }) => type === "horizontal")
    if (!constraint || !("lineId" in constraint))
      throw new Error("The fixture needs a horizontal constraint.")
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({ draft: sketch, sketch, solveSketch })
    expect(screen.queryByRole("button", { name: "Select constraint Horizontal" })).toBeNull()
    const line = document.querySelector(`[data-sketch-entity-id="${constraint.lineId}"]`)
    if (!line) throw new Error("The constrained line must be rendered.")
    fireEvent.pointerOver(line)
    const annotation = screen.getByRole("button", { name: "Select constraint Horizontal" })
    expect(annotation.textContent).toBe("H")
    expect(annotation.getAttribute("data-sketch-constraint-kind")).toBe("geometric")
    fireEvent.pointerOver(annotation)
    await new Promise((resolve) => setTimeout(resolve, 180))
    expect(screen.getByRole("button", { name: "Select constraint Horizontal" })).toBeTruthy()
    fireEvent.pointerLeave(annotation.closest(".relative") ?? annotation)
    view.rerender(
      viewportElement({
        draft: sketch,
        sketch,
        selectedEntityIds: [constraint.lineId],
        solveSketch,
      }),
    )
    expect(screen.getByRole("button", { name: "Select constraint Horizontal" })).toBeTruthy()
  })

  it("formats dimension annotations without rounding their editable source", () => {
    const dimension = sketch.constraints.find(
      (constraint) => constraint.type === "horizontal-distance" && "value" in constraint,
    )
    if (!dimension || !("value" in dimension))
      throw new Error("The fixture needs a width dimension.")
    const target = sketchRecordSchema.parse({
      ...sketch,
      constraints: sketch.constraints.map((constraint) =>
        constraint.id === dimension.id
          ? { ...constraint, value: createLengthQuantity(81.8451866698) }
          : constraint,
      ),
    })
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      sketch: target,
      selectedConstraintId: dimension.id,
      onDraftChange,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const annotation = screen.getByRole("button", { name: "Edit dimension 81.845187 mm" })
    expect(annotation.textContent).toBe("81.845187 mm")
    fireEvent.doubleClick(annotation)
    expect(
      (screen.getByRole("combobox", { name: "Driving dimension expression" }) as HTMLInputElement)
        .value,
    ).toBe("81.8451866698 mm")
    expect(onDraftChange).not.toHaveBeenCalled()
  })

  it.each([false, true])(
    "moves dimension labels and extension lines with their geometry in spatial=%s",
    (spatial) => {
      vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
        left: 0,
        top: 0,
        width: 800,
        height: 600,
        right: 800,
        bottom: 600,
        x: 0,
        y: 0,
        toJSON: () => ({}),
      })
      const fixture = lineSketchFixture("b295", [{ start: { x: 0, y: 0 }, end: { x: 30, y: 0 } }])
      const line = requiredSketchEntity(fixture, "line")
      const constraintId = sketchConstraintIdSchema.parse("0195b5ac-b296-7a2c-8c33-000000000001")
      const target = sketchRecordSchema.parse({
        ...fixture,
        constraints: [
          {
            schemaVersion: 0,
            id: constraintId,
            type: "distance",
            firstPointId: line.startPointId,
            secondPointId: line.endPointId,
            value: createLengthQuantity(30),
          },
        ],
      })
      const cameraProjection = { a: 0.01, b: 0.002, c: 0.003, d: -0.01, e: 0.25, f: 0.65 }
      const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
      const props = {
        draft: target,
        sketch: target,
        solveSketch,
        spatial,
        ...(spatial ? { cameraProjection } : {}),
      }
      const view = renderViewport(props)
      const annotation = screen.getByRole("button", { name: "Edit dimension 30 mm" })
      const initial = {
        left: Number.parseFloat(annotation.style.left),
        top: Number.parseFloat(annotation.style.top),
      }
      const extension = document.querySelector(
        `[data-sketch-linear-dimension="${constraintId}"] [data-sketch-dimension-extension="0"]`,
      )
      if (!extension) throw new Error("The length dimension must render extension lines.")
      const firstX = Number(extension.getAttribute("x1"))
      const firstY = Number(extension.getAttribute("y1"))
      fireEvent.pointerDown(annotation, { button: 0, pointerId: 9, clientX: 400, clientY: 300 })
      fireEvent.pointerMove(window, { pointerId: 9, clientX: 424, clientY: 270 })
      fireEvent.pointerUp(window, { pointerId: 9, clientX: 424, clientY: 270 })
      const dragged = {
        left: Number.parseFloat(annotation.style.left),
        top: Number.parseFloat(annotation.style.top),
      }
      expect(dragged.left - initial.left).toBeCloseTo(24)
      expect(dragged.top - initial.top).toBeCloseTo(-30)

      const translated = {
        ...target,
        entities: target.entities.map((entity) =>
          entity.type === "point" ? { ...entity, x: entity.x + 5, y: entity.y + 7 } : entity,
        ),
      }
      view.rerender(viewportElement({ ...props, draft: translated, sketch: translated }))
      const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
      const width = Number(drawing.getAttribute("viewBox")?.split(" ")[2])
      const height = Number(drawing.getAttribute("viewBox")?.split(" ")[3])
      const scale = Math.min(800 / width, 600 / height)
      const delta = spatial ? { x: 56.8, y: -36 } : { x: 5 * scale, y: -7 * scale }
      expect(Number.parseFloat(annotation.style.left) - dragged.left).toBeCloseTo(delta.x)
      expect(Number.parseFloat(annotation.style.top) - dragged.top).toBeCloseTo(delta.y)
      const dimension = document.querySelector(
        `[data-sketch-linear-dimension="${constraintId}"] [data-sketch-dimension-line]`,
      )
      if (!dimension) throw new Error("The length dimension must render a straight dimension line.")
      const dimensionStart = {
        x: Number(dimension.getAttribute("x1")),
        y: Number(dimension.getAttribute("y1")),
      }
      const dimensionEnd = {
        x: Number(dimension.getAttribute("x2")),
        y: Number(dimension.getAttribute("y2")),
      }
      const label = {
        x: Number.parseFloat(annotation.style.left),
        y: Number.parseFloat(annotation.style.top),
      }
      const cross =
        (dimensionEnd.x - dimensionStart.x) * (label.y - dimensionStart.y) -
        (dimensionEnd.y - dimensionStart.y) * (label.x - dimensionStart.x)
      expect(cross).toBeCloseTo(0)
      expect(Number(extension.getAttribute("x1"))).not.toBe(firstX)
      expect(Number(extension.getAttribute("y1"))).not.toBe(firstY)
      expect(target.constraints[0]).toEqual(translated.constraints[0])
      if (!spatial) {
        const beforeZoom = annotation.style.top
        fireEvent.wheel(drawing, { clientX: 400, clientY: 300, deltaY: -100 })
        expect(annotation.style.top).not.toBe(beforeZoom)
        expect(Number(dimension.getAttribute("y1"))).toBeCloseTo(
          Number.parseFloat(annotation.style.top),
        )
      }
    },
  )

  it("keeps dimension labels connected to an immediate point drag while the solver is pending", async () => {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    const constraint = sketch.constraints.find(
      (candidate) => candidate.type === "horizontal-distance",
    )
    if (!constraint || !("firstPointId" in constraint))
      throw new Error("The fixture needs a width dimension.")
    const solveSketch = vi
      .fn()
      .mockResolvedValueOnce(solveResult())
      .mockImplementation(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    renderViewport({ draft: sketch, sketch, selectedConstraintId: constraint.id, solveSketch })
    await screen.findByText("Fully constrained")
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    const point = document.querySelector(
      `circle[data-sketch-entity-id="${constraint.firstPointId}"]`,
    )
    if (!point) throw new Error("The dimension endpoint must be rendered.")
    const label = screen.getByRole("button", { name: "Edit dimension 30 mm" })
    const initial = {
      x: Number.parseFloat(label.style.left),
      y: Number.parseFloat(label.style.top),
    }
    fireEvent.pointerDown(point, { pointerId: 9 })
    fireEvent.pointerMove(drawing, {
      ...clientPointForSketch(drawing, { x: 10, y: 10 }),
      pointerId: 9,
      shiftKey: true,
    })
    const frame = frames.shift()
    if (!frame) throw new Error("The immediate drag must schedule a presentation frame.")
    act(() => frame(0))
    expect(Number.parseFloat(label.style.left) - initial.x).toBeCloseTo(20)
    expect(Number.parseFloat(label.style.top) - initial.y).toBeCloseTo(-20)
    const line = document.querySelector(
      `[data-sketch-linear-dimension="${constraint.id}"] [data-sketch-dimension-line]`,
    )
    expect(Number(line?.getAttribute("y1"))).toBeCloseTo(Number.parseFloat(label.style.top))
    expect(label.textContent).toBe("30 mm")
    fireEvent.pointerCancel(drawing, { pointerId: 9 })
    const released = {
      x: Number.parseFloat(label.style.left),
      y: Number.parseFloat(label.style.top),
    }
    fireEvent.pointerDown(label, { button: 0, pointerId: 10, clientX: 400, clientY: 300 })
    fireEvent.pointerMove(window, { pointerId: 10, clientX: 424, clientY: 270 })
    fireEvent.pointerUp(window, { pointerId: 10, clientX: 424, clientY: 270 })
    expect(Number.parseFloat(label.style.left) - released.x).toBeCloseTo(24)
    expect(Number.parseFloat(label.style.top) - released.y).toBeCloseTo(-30)
  })

  it("renders a line relation to projected geometry as an external selectable constraint", async () => {
    const projectedLineId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3276")
    const projectedStartPointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3277")
    const projectedEndPointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3278")
    const externalConstraintId = sketchConstraintIdSchema.parse(
      "0195b5ac-b220-7a2c-8c33-67a36a7f3279",
    )
    const localLine = requiredSketchEntity(sketch, "line")
    const target: SketchRecord = {
      ...sketch,
      constraints: [
        ...sketch.constraints,
        {
          schemaVersion: 0,
          id: externalConstraintId,
          type: "parallel",
          firstEntityId: localLine.id,
          secondEntityId: projectedLineId,
        },
      ],
      externalReferences: [
        {
          schemaVersion: 0,
          id: sketchExternalReferenceIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3280"),
          kind: "line",
          sourceSketchId: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3281"),
          sourceLineId: sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f3282"),
          projectedLineId,
          projectedStartPointId,
          projectedEndPointId,
        },
      ],
    }
    const onConstraintSelectionChange = vi.fn()
    renderViewport({
      draft: target,
      sketch: target,
      solveSketch: vi.fn(async () =>
        solveResult(
          new Map([
            [projectedStartPointId, { x: 0, y: 20 }],
            [projectedEndPointId, { x: 30, y: 20 }],
          ]),
        ),
      ),
      onConstraintSelectionChange,
    })

    const glyph = await screen.findByRole("button", { name: "Select external relation Parallel" })
    expect(glyph.getAttribute("data-sketch-constraint-id")).toBe(externalConstraintId)
    expect(glyph.getAttribute("data-sketch-constraint-source")).toBe("external")
    expect(glyph.className).toContain("text-sketch-reference-context")
    expect(glyph.querySelector("svg")).toBeTruthy()

    fireEvent.pointerEnter(glyph)
    expect(
      document.querySelector(`[data-sketch-constraint-related-entity="${localLine.id}"]`),
    ).toBeTruthy()
    expect(
      document.querySelector(`[data-sketch-constraint-related-entity="${projectedLineId}"]`),
    ).toBeTruthy()
    fireEvent.pointerLeave(glyph)
    expect(document.querySelector("[data-sketch-constraint-related-entity-layer]")).toBeNull()

    fireEvent.click(glyph)
    expect(onConstraintSelectionChange).toHaveBeenCalledWith(externalConstraintId)
  })

  it("edits an existing dimension in place without replacing its identity", async () => {
    const dimensionConstraint = sketch.constraints.find((constraint) => "value" in constraint)
    if (!dimensionConstraint) throw new Error("The rectangle fixture must contain a dimension.")
    const onDraftChange = vi.fn()
    const onConstraintSelectionChange = vi.fn()
    renderViewport({
      draft: sketch,
      selectedConstraintId: dimensionConstraint.id,
      sketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onConstraintSelectionChange,
      onDraftChange,
    })
    const dimension = document.querySelector(
      `[data-sketch-constraint-id="${dimensionConstraint.id}"]`,
    )
    if (!dimension) throw new Error("The dimension annotation must be rendered.")

    fireEvent.doubleClick(dimension)
    const expression = screen.getByRole("combobox", { name: "Driving dimension expression" })
    fireEvent.change(expression, { target: { value: "44 mm" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))

    await waitFor(() => {
      expect(screen.queryByRole("form", { name: "Dimension value" })).toBeNull()
      expect(onConstraintSelectionChange).toHaveBeenCalledWith(null)
    })
    await waitFor(() =>
      expect(onDraftChange).toHaveBeenCalledWith(
        expect.objectContaining({
          constraints: expect.arrayContaining([
            expect.objectContaining({
              id: dimensionConstraint.id,
              value: expect.objectContaining({ value: 44 }),
            }),
          ]),
        }),
      ),
    )
  })

  it("renders a reference dimension from live solved geometry without an expression editor", async () => {
    const driving = sketch.constraints.find(
      (constraint) => constraint.type === "horizontal-distance" && "value" in constraint,
    )
    if (!driving) throw new Error("The rectangle fixture must contain a width dimension.")
    const reference = sketchRecordSchema.parse({
      ...sketch,
      constraints: sketch.constraints.map((constraint) =>
        constraint.id === driving.id
          ? {
              schemaVersion: constraint.schemaVersion,
              id: constraint.id,
              type: constraint.type,
              firstPointId: driving.firstPointId,
              secondPointId: driving.secondPointId,
              mode: "reference",
            }
          : constraint,
      ),
    })
    const first = requiredSketchEntity(reference, "point", driving.firstPointId)
    const second = requiredSketchEntity(reference, "point", driving.secondPointId)
    const onReferenceDimensionLabelsChange = vi.fn()
    const solveSketch = vi
      .fn()
      .mockResolvedValueOnce(
        solveResult(
          new Map([
            [first.id, { x: 5, y: first.y }],
            [second.id, { x: 47, y: second.y }],
          ]),
        ),
      )
      .mockImplementation(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: reference,
      selectedConstraintId: driving.id,
      sketch: reference,
      onReferenceDimensionLabelsChange,
      solveSketch,
    })

    const annotation = await waitFor(() => {
      const element = document.querySelector(
        `[data-sketch-constraint-id="${driving.id}"][data-sketch-dimension-mode="reference"]`,
      )
      if (!element) throw new Error("The reference dimension annotation must be rendered.")
      expect(element.textContent).toBe("(42 mm)")
      return element
    })
    expect(annotation.className).toContain("border-dashed")
    expect(annotation.getAttribute("aria-label")).toBe("Select constraint (42 mm)")
    await waitFor(() =>
      expect(onReferenceDimensionLabelsChange).toHaveBeenLastCalledWith({
        [driving.id]: "(42 mm)",
      }),
    )

    const changed = sketchRecordSchema.parse({
      ...reference,
      constraints: reference.constraints.map((constraint) =>
        constraint.type === "vertical-distance" && "value" in constraint
          ? { ...constraint, value: createLengthQuantity(20) }
          : constraint,
      ),
    })
    view.rerender(
      viewportElement({
        draft: changed,
        selectedConstraintId: driving.id,
        sketch: reference,
        onReferenceDimensionLabelsChange,
        solveSketch,
      }),
    )
    await waitFor(() => expect(solveSketch).toHaveBeenCalledTimes(2))
    expect(annotation.textContent).toBe("(42 mm)")
    expect(onReferenceDimensionLabelsChange).toHaveBeenLastCalledWith({
      [driving.id]: "(42 mm)",
    })

    fireEvent.doubleClick(annotation)
    expect(screen.queryByRole("form", { name: "Dimension value" })).toBeNull()
    expect(screen.queryByRole("combobox", { name: "Driving dimension expression" })).toBeNull()
  })

  it("positions compatible precision tools beside the current sketch selection", () => {
    const selectedLine = sketch.entities.find((entity) => entity.type === "line")
    if (!selectedLine) throw new Error("The rectangle fixture must contain a line.")
    const onDraftChange = vi.fn()
    const onEditorToolChange = vi.fn()
    renderViewport({
      draft: sketch,
      sketch,
      selectedEntityIds: [selectedLine.id],
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
      onEditorToolChange,
    })

    const toolbar = screen.getByRole("toolbar", { name: "Sketch precision tools" })
    expect(toolbar.hasAttribute("data-sketch-selection-toolbar")).toBe(true)
    expect(toolbar.className).toContain("absolute")
    expect(toolbar.style.left).not.toBe("")
    expect(screen.getByRole("button", { name: "Horizontal" })).toBeTruthy()
    expect(screen.getByRole("button", { name: "Vertical" })).toBeTruthy()
    expect(screen.getByRole("button", { name: "Add drawing dimension" })).toBeTruthy()
    fireEvent.click(screen.getByRole("button", { name: "Add drawing dimension" }))
    expect(onEditorToolChange).toHaveBeenCalledWith("dimension")
    fireEvent.click(screen.getByRole("button", { name: "Vertical" }))
    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        constraints: expect.arrayContaining([
          expect.objectContaining({ type: "vertical", lineId: selectedLine.id }),
        ]),
      }),
    )
  })

  it("keeps an active constraint tool ready for repeated canvas application", () => {
    const fixture = lineSketchFixture("b271", [
      { start: { x: -20, y: -10 }, end: { x: -5, y: -10 } },
      { start: { x: -20, y: 0 }, end: { x: -5, y: 0 } },
      { start: { x: 5, y: -10 }, end: { x: 20, y: -10 } },
      { start: { x: 5, y: 0 }, end: { x: 20, y: 0 } },
    ])
    const lines = sketchEntitiesOfType(fixture, "line")
    const first = lines[0]
    const second = lines[1]
    const third = lines[2]
    const fourth = lines[3]
    if (!first || !second || !third || !fourth) {
      throw new Error("The repeatable constraint fixture needs four lines.")
    }
    const onDraftChange = vi.fn()
    const onSelectionChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: fixture,
      editorTool: "constraint-parallel",
      onDraftChange,
      onSelectionChange,
      sketch: fixture,
      solveSketch,
    })
    const hitArea = (id: SketchEntityId) => {
      const element = view.container.querySelector(
        `[data-sketch-entity-id="${id}"][data-sketch-hit-area="true"]`,
      )
      if (!element) throw new Error(`Expected a selectable line for ${id}.`)
      return element
    }

    fireEvent.pointerDown(hitArea(first.id))
    expect(onSelectionChange).toHaveBeenLastCalledWith([first.id])
    view.rerender(
      viewportElement({
        draft: fixture,
        editorTool: "constraint-parallel",
        onDraftChange,
        onSelectionChange,
        selectedEntityIds: [first.id],
        sketch: fixture,
        solveSketch,
      }),
    )
    fireEvent.pointerDown(hitArea(second.id))
    expect(onSelectionChange).toHaveBeenLastCalledWith([])
    const firstResult = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    expect(firstResult.constraints).toContainEqual(
      expect.objectContaining({
        firstEntityId: first.id,
        secondEntityId: second.id,
        type: "parallel",
      }),
    )

    view.rerender(
      viewportElement({
        draft: firstResult,
        editorTool: "constraint-parallel",
        onDraftChange,
        onSelectionChange,
        sketch: firstResult,
        solveSketch,
      }),
    )
    fireEvent.pointerDown(hitArea(third.id))
    view.rerender(
      viewportElement({
        draft: firstResult,
        editorTool: "constraint-parallel",
        onDraftChange,
        onSelectionChange,
        selectedEntityIds: [third.id],
        sketch: firstResult,
        solveSketch,
      }),
    )
    fireEvent.pointerDown(hitArea(fourth.id))
    expect(onDraftChange).toHaveBeenCalledTimes(2)
    expect(onSelectionChange).toHaveBeenLastCalledWith([])
    expect(screen.getByText(/^Parallel · Select the next compatible entity\./)).toBeTruthy()
  })

  it("clears a partial constraint selection before Escape can exit the tool", () => {
    const fixture = lineSketchFixture("b272", [
      { start: { x: -10, y: 0 }, end: { x: 10, y: 0 } },
      { start: { x: -10, y: 5 }, end: { x: 10, y: 5 } },
    ])
    const line = requiredSketchEntity(fixture, "line")
    const onSelectionChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: fixture,
      editorTool: "constraint-parallel",
      onSelectionChange,
      selectedEntityIds: [line.id],
      sketch: fixture,
      solveSketch,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })

    expect(fireEvent.keyDown(drawing, { key: "Escape" })).toBe(false)
    expect(onSelectionChange).toHaveBeenLastCalledWith([])

    view.rerender(
      viewportElement({
        draft: fixture,
        editorTool: "constraint-parallel",
        onSelectionChange,
        sketch: fixture,
        solveSketch,
      }),
    )
    expect(fireEvent.keyDown(drawing, { key: "Escape" })).toBe(true)
  })

  it("uses the current selection for one-step sketch context actions", async () => {
    const selectedLine = requiredSketchEntity(sketch, "line")
    const onDraftChange = vi.fn()
    const onSelectionChange = vi.fn()
    const view = renderViewport({
      draft: sketch,
      sketch,
      selectedEntityIds: [selectedLine.id],
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
      onSelectionChange,
    })
    const target = view.container.querySelector(
      `[data-sketch-entity-id="${selectedLine.id}"][data-sketch-hit-area="true"]`,
    )
    if (!target) throw new Error("The selected line context target must be rendered.")

    fireEvent.pointerDown(target, { button: 2, clientX: 300, clientY: 240, pointerId: 7 })
    fireEvent.contextMenu(target, { clientX: 300, clientY: 240 })
    expect(screen.queryByRole("menu", { name: "Sketch actions" })).toBeNull()
    fireEvent.pointerUp(target, { button: 2, clientX: 300, clientY: 240, pointerId: 7 })

    const menu = await screen.findByRole("menu", { name: "Sketch actions" })
    expect(within(menu).getByText("Sketch actions")).toBeTruthy()
    expect(within(menu).getByRole("menuitem", { name: "Horizontal" })).toBeTruthy()
    expect(within(menu).getByRole("menuitem", { name: "Add drawing dimension" })).toBeTruthy()
    expect(within(menu).getByRole("menuitem", { name: "Delete geometry" })).toBeTruthy()
    expect(onSelectionChange).not.toHaveBeenCalled()

    fireEvent.click(within(menu).getByRole("menuitem", { name: "Vertical" }))
    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        constraints: expect.arrayContaining([
          expect.objectContaining({ type: "vertical", lineId: selectedLine.id }),
        ]),
      }),
    )
    expect(onSelectionChange).not.toHaveBeenCalled()
  })

  it("targets right-clicked geometry without silently replacing the current selection", async () => {
    const lines = sketchEntitiesOfType(sketch, "line")
    const selectedLine = lines[0]
    const contextLine = lines[1]
    if (!selectedLine || !contextLine) throw new Error("The context menu fixture needs two lines.")
    const onDraftChange = vi.fn()
    const onSelectionChange = vi.fn()
    const view = renderViewport({
      draft: sketch,
      sketch,
      selectedEntityIds: [selectedLine.id],
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
      onSelectionChange,
    })
    const target = view.container.querySelector(
      `[data-sketch-entity-id="${contextLine.id}"][data-sketch-hit-area="true"]`,
    )
    if (!target) throw new Error("The unselected line context target must be rendered.")

    fireEvent.pointerDown(target, { button: 2, clientX: 420, clientY: 260, pointerId: 8 })
    fireEvent.pointerUp(target, { button: 2, clientX: 420, clientY: 260, pointerId: 8 })
    fireEvent.contextMenu(target, { clientX: 420, clientY: 260 })
    expect(onSelectionChange).not.toHaveBeenCalled()
    fireEvent.click(await screen.findByRole("menuitem", { name: "Delete geometry" }))

    const nextDraft = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    expect(nextDraft.entities.some(({ id }) => id === contextLine.id)).toBe(false)
    expect(nextDraft.entities.some(({ id }) => id === selectedLine.id)).toBe(true)
    expect(onSelectionChange).toHaveBeenCalledWith([selectedLine.id])
  })

  it("preserves multi-selection and suppresses context actions after a secondary drag", async () => {
    const lines = sketchEntitiesOfType(sketch, "line")
    const firstLine = lines[0]
    const secondLine = lines[1]
    if (!firstLine || !secondLine) throw new Error("The context menu fixture needs two lines.")
    const onSelectionChange = vi.fn()
    const view = renderViewport({
      draft: sketch,
      sketch,
      selectedEntityIds: [firstLine.id, secondLine.id],
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onSelectionChange,
    })
    const target = view.container.querySelector(
      `[data-sketch-entity-id="${firstLine.id}"][data-sketch-hit-area="true"]`,
    )
    if (!target) throw new Error("The selected line context target must be rendered.")

    fireEvent.pointerDown(target, { button: 2, clientX: 300, clientY: 240, pointerId: 9 })
    fireEvent.pointerUp(target, { button: 2, clientX: 300, clientY: 240, pointerId: 9 })
    fireEvent.contextMenu(target, { clientX: 300, clientY: 240 })
    expect(await screen.findByRole("menu", { name: "Sketch actions" })).toBeTruthy()
    expect(onSelectionChange).not.toHaveBeenCalled()
    fireEvent.keyDown(document, { key: "Escape" })

    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    fireEvent.pointerDown(drawing, { button: 2, clientX: 500, clientY: 400, pointerId: 10 })
    fireEvent.pointerMove(drawing, { buttons: 2, clientX: 540, clientY: 440, pointerId: 10 })
    fireEvent.pointerUp(drawing, { button: 2, clientX: 540, clientY: 440, pointerId: 10 })
    fireEvent.contextMenu(drawing, { clientX: 540, clientY: 440 })
    expect(screen.queryByRole("menu", { name: "Sketch actions" })).toBeNull()
    expect(onSelectionChange).not.toHaveBeenCalled()
  })

  it("adds an exact point-on-ellipse relation from a direct canvas selection", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const ellipseSketch = appendSketchEllipse(emptySketch, {
      center: { kind: "new", point: { x: 0, y: 0 } },
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b248"),
      primaryAxisPoint: { kind: "new", point: { x: 10, y: 0 } },
      secondaryRadiusPoint: { x: 0, y: 5 },
    }).sketch
    const ellipse = requiredSketchEntity(ellipseSketch, "ellipse")
    const point = {
      schemaVersion: 0,
      id: sketchEntityIdSchema.parse("0195b5ac-b249-7a2c-8c33-000000000001"),
      type: "point",
      x: 7,
      y: 3,
      construction: false,
    } as const
    const selectedSketch = { ...ellipseSketch, entities: [...ellipseSketch.entities, point] }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: selectedSketch,
      sketch: selectedSketch,
      selectedEntityIds: [point.id, ellipse.id],
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })

    const action = screen.getByRole("button", { name: "Point on curve" })
    expect(action).toBeTruthy()
    fireEvent.click(action)
    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        constraints: expect.arrayContaining([
          expect.objectContaining({
            type: "point-on-ellipse",
            pointId: point.id,
            ellipseId: ellipse.id,
          }),
        ]),
      }),
    )
  })

  it("adds an exact point-on-elliptical-arc relation from a direct canvas selection", () => {
    const emptySketch = { ...sketch, entities: [], constraints: [] }
    const arcSketch = appendSketchEllipticalArc(emptySketch, {
      center: { kind: "new", point: { x: 0, y: 0 } },
      createEntityId: sequentialIdFactory((value) => sketchEntityIdSchema.parse(value), "b24b"),
      endPoint: { kind: "new", point: { x: 0, y: 5 } },
      primaryAxisPoint: { kind: "new", point: { x: 10, y: 0 } },
      secondaryAxisPoint: { x: 0, y: 5 },
      startPoint: { kind: "new", point: { x: 10, y: 0 } },
    }).sketch
    const arc = requiredSketchEntity(arcSketch, "elliptical-arc")
    const point = {
      schemaVersion: 0,
      id: sketchEntityIdSchema.parse("0195b5ac-b24c-7a2c-8c33-000000000001"),
      type: "point",
      x: 7,
      y: 3,
      construction: false,
    } as const
    const selectedSketch = { ...arcSketch, entities: [...arcSketch.entities, point] }
    const onDraftChange = vi.fn()
    renderViewport({
      draft: selectedSketch,
      sketch: selectedSketch,
      selectedEntityIds: [point.id, arc.id],
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onDraftChange,
    })

    fireEvent.click(screen.getByRole("button", { name: "Point on curve" }))
    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        constraints: expect.arrayContaining([
          expect.objectContaining({
            type: "point-on-elliptical-arc",
            pointId: point.id,
            ellipticalArcId: arc.id,
          }),
        ]),
      }),
    )
  })

  it("collects compatible geometry through the first-class Dimension tool", () => {
    const selectedLine = requiredSketchEntity(sketch, "line")
    const onSelectionChange = vi.fn()
    const view = renderViewport({
      draft: sketch,
      editorTool: "dimension",
      sketch,
      selectedEntityIds: [selectedLine.id],
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onSelectionChange,
    })

    expect(
      screen.getByText("Dimension · Move the pointer to place the annotation, then click."),
    ).toBeTruthy()
    expect(screen.queryByRole("toolbar", { name: "Sketch precision tools" })).toBeNull()

    const otherLine = sketch.entities.find(
      (entity) => entity.type === "line" && entity.id !== selectedLine.id,
    )
    if (!otherLine) throw new Error("The rectangle fixture must contain another line.")
    const target = view.container.querySelector(`[data-sketch-entity-id="${otherLine.id}"]`)
    if (!target) throw new Error("Dimension mode must expose sketch geometry selection targets.")
    fireEvent.pointerDown(target)
    expect(onSelectionChange).toHaveBeenCalledWith([selectedLine.id, otherLine.id])
  })

  it("places and commits a driving dimension without focusing the task panel", async () => {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    const selectedLine = requiredSketchEntity(sketch, "line")
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: sketch,
      editorTool: "dimension",
      sketch,
      selectedEntityIds: [selectedLine.id],
      solveSketch,
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    fireEvent.pointerMove(drawing, { clientX: 520, clientY: 240 })
    fireEvent.pointerDown(drawing, { button: 0, clientX: 520, clientY: 240 })

    const preview = document.querySelector("[data-sketch-dimension-placement-preview]")
    expect(preview?.querySelectorAll("[data-sketch-dimension-line]")).toHaveLength(1)
    expect(preview?.querySelectorAll("[data-sketch-dimension-extension]")).toHaveLength(2)
    expect(preview?.querySelectorAll("[data-sketch-dimension-tick]")).toHaveLength(2)
    expect(preview?.querySelector("[stroke-dasharray], circle")).toBeNull()
    expect(screen.getByRole("form", { name: "Dimension value" })).toBeTruthy()
    const expression = screen.getByRole("combobox", { name: "Driving dimension expression" })
    fireEvent.change(expression, { target: { value: "42 mm" } })
    fireEvent.click(screen.getByRole("button", { name: "Apply dimension" }))

    await waitFor(() =>
      expect(onDraftChange).toHaveBeenCalledWith(
        expect.objectContaining({
          constraints: expect.arrayContaining([
            expect.objectContaining({
              type: "distance",
              firstPointId: selectedLine.startPointId,
              secondPointId: selectedLine.endPointId,
            }),
          ]),
        }),
      ),
    )
    const saved = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    view.rerender(viewportElement({ draft: saved, sketch: saved, solveSketch, onDraftChange }))
    const label = screen.getByRole("button", { name: "Edit dimension 42 mm" })
    expect(Number.parseFloat(label.style.left)).toBeCloseTo(520)
    expect(Number.parseFloat(label.style.top)).toBeCloseTo(240)
  })

  it("cancels dimension input, collected geometry, and the tool in separate Escape stages", () => {
    const selectedLine = requiredSketchEntity(sketch, "line")
    const onEditorToolChange = vi.fn()
    const onSelectionChange = vi.fn()
    const view = renderViewport({
      draft: sketch,
      editorTool: "dimension",
      sketch,
      selectedEntityIds: [selectedLine.id],
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      onEditorToolChange,
      onSelectionChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    fireEvent.pointerMove(drawing, { clientX: 520, clientY: 240 })
    fireEvent.pointerDown(drawing, { button: 0, clientX: 520, clientY: 240 })

    fireEvent.keyDown(screen.getByRole("combobox", { name: "Driving dimension expression" }), {
      key: "Escape",
    })
    expect(screen.queryByRole("form", { name: "Dimension value" })).toBeNull()
    expect(onSelectionChange).not.toHaveBeenCalled()

    fireEvent.keyDown(drawing, { key: "Escape" })
    expect(onSelectionChange).toHaveBeenCalledWith([])
    view.rerender(
      viewportElement({
        draft: sketch,
        editorTool: "dimension",
        sketch,
        selectedEntityIds: [],
        solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
        onEditorToolChange,
        onSelectionChange,
      }),
    )
    fireEvent.keyDown(screen.getByRole("img", { name: "Editable sketch geometry" }), {
      key: "Escape",
    })
    expect(onEditorToolChange).toHaveBeenCalledWith("select")
  })

  it("forwards the previous exact solution and active point drag to the solver", async () => {
    const solveSketch = vi.fn(async () => solveResult())
    renderViewport({ draft: sketch, sketch, solveSketch })
    await screen.findByText("Fully constrained")
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    const firstPoint = pointEntities[0]
    if (!firstPoint) throw new Error("The rectangle fixture must contain a point.")
    const pointElement = document.querySelector(`[data-sketch-entity-id="${firstPoint.id}"]`)
    if (!pointElement) throw new Error("The first sketch point must be rendered.")

    fireEvent.pointerDown(pointElement, { pointerId: 1 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 180, pointerId: 1 })

    await waitFor(() =>
      expect(solveSketch).toHaveBeenCalledWith(
        7,
        sketch,
        expect.objectContaining({
          continuation: expect.objectContaining({
            sketchId,
            points: expect.arrayContaining([expect.objectContaining({ entityId: firstPoint.id })]),
          }),
          draggedPoints: [expect.objectContaining({ entityId: firstPoint.id, x: 65, y: 36 })],
        }),
      ),
    )
  })

  it("keeps drag frames local, streams bounded exact feedback, and commits the final point", async () => {
    const solveSketch = vi.fn(async () => solveResult())
    const onDraftChange = vi.fn()
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    renderViewport({ draft: sketch, sketch, solveSketch, onDraftChange })
    await screen.findByText("Fully constrained")
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    const readViewportRectangle = vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    const firstPoint = pointEntities[0]
    if (!firstPoint) throw new Error("The rectangle fixture must contain a point.")
    const pointElement = document.querySelector(`[data-sketch-entity-id="${firstPoint.id}"]`)
    if (!pointElement) throw new Error("The first sketch point must be rendered.")

    fireEvent.pointerDown(pointElement, { pointerId: 1 })
    await waitFor(() =>
      expect(drawing.getAttribute("data-sketch-dragging-point-id")).toBe(firstPoint.id),
    )
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] })
    expect(readViewportRectangle).toHaveBeenCalledTimes(1)
    fireEvent.pointerMove(drawing, { clientX: 500, clientY: 240, pointerId: 1 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 180, pointerId: 1 })

    expect(onDraftChange).not.toHaveBeenCalled()
    expect(readViewportRectangle).toHaveBeenCalledTimes(1)
    const frame = frames.shift()
    if (!frame) throw new Error("The point drag must schedule an animation frame.")
    act(() => frame(0))
    expect(readViewportRectangle).toHaveBeenCalledTimes(1)
    expect(onDraftChange).not.toHaveBeenCalled()
    expect(
      document.querySelector(`[data-sketch-entity-id="${firstPoint.id}"]`)?.getAttribute("cx"),
    ).toBe("65")
    expect(
      document.querySelector(`[data-sketch-entity-id="${firstPoint.id}"]`)?.getAttribute("cy"),
    ).toBe("36")
    await act(async () => vi.advanceTimersByTimeAsync(20))
    expect(solveSketch).toHaveBeenCalledTimes(1)
    await act(async () => vi.advanceTimersByTimeAsync(12))
    expect(solveSketch).toHaveBeenCalledTimes(2)
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 180, pointerId: 1 })
    const continuingFrame = frames.shift()
    if (!continuingFrame) throw new Error("Continued movement must schedule another drag frame.")
    act(() => continuingFrame(50))
    await act(async () => vi.advanceTimersByTimeAsync(50))
    expect(solveSketch).toHaveBeenCalledTimes(2)
    expect(solveSketch).toHaveBeenLastCalledWith(
      7,
      sketch,
      expect.objectContaining({
        draggedPoints: [expect.objectContaining({ entityId: firstPoint.id, x: 65, y: 36 })],
      }),
    )

    fireEvent.pointerUp(drawing, { pointerId: 1 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        entities: expect.arrayContaining([
          expect.objectContaining({ id: firstPoint.id, type: "point", x: 65, y: 36 }),
        ]),
      }),
      "record",
    )
  })

  it("defers dense exact feedback until the pointer pauses", async () => {
    const denseSketch = denseRectangleSketchFixture()
    const solveSketch = vi.fn(async () => solveResult())
    const onDraftChange = vi.fn()
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    renderViewport({
      controller: {
        ...controller,
        report: {
          snapshot: { revision: 7, sketches: [denseSketch] },
          rebuild: { ok: true },
        },
      } as unknown as DocumentControllerState,
      draft: denseSketch,
      sketch: denseSketch,
      solveSketch,
      onDraftChange,
    })
    await screen.findByText("Fully constrained")
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const draggedPoint = denseSketch.entities.find((entity) => entity.type === "point")
    if (!draggedPoint) throw new Error("The dense sketch fixture must contain a point.")
    const pointElement = document.querySelector(`[data-sketch-entity-id="${draggedPoint.id}"]`)
    if (!pointElement) throw new Error("The dense sketch point must be rendered.")

    fireEvent.pointerDown(pointElement, { pointerId: 1 })
    await waitFor(() =>
      expect(drawing.getAttribute("data-sketch-dragging-point-id")).toBe(draggedPoint.id),
    )
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 180, pointerId: 1 })
    const frame = frames.shift()
    if (!frame) throw new Error("The dense point drag must schedule an animation frame.")
    act(() => frame(0))
    await act(async () => vi.advanceTimersByTimeAsync(80))

    fireEvent.pointerMove(drawing, { clientX: 620, clientY: 160, pointerId: 1 })
    const continuedFrame = frames.shift()
    if (!continuedFrame) throw new Error("Continued dense dragging must schedule another frame.")
    act(() => continuedFrame(80))
    await act(async () => vi.advanceTimersByTimeAsync(80))

    expect(solveSketch).toHaveBeenCalledTimes(1)
    expect(onDraftChange).not.toHaveBeenCalled()

    await act(async () => vi.advanceTimersByTimeAsync(40))

    expect(solveSketch).toHaveBeenCalledTimes(2)
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerUp(drawing, { pointerId: 1 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    vi.useRealTimers()
    await waitFor(() => expect(solveSketch).toHaveBeenCalledTimes(2))
  })

  it("keeps very dense point dragging local until release", async () => {
    const denseSketch = denseRectangleSketchFixture(48)
    const solveSketch = vi.fn(async () => solveResult())
    const onDraftChange = vi.fn()
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    renderViewport({
      controller: {
        ...controller,
        report: {
          snapshot: { revision: 7, sketches: [denseSketch] },
          rebuild: { ok: true },
        },
      } as unknown as DocumentControllerState,
      draft: denseSketch,
      sketch: denseSketch,
      solveSketch,
      onDraftChange,
    })
    await screen.findByText("Fully constrained")
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const draggedPoint = denseSketch.entities.find((entity) => entity.type === "point")
    if (!draggedPoint) throw new Error("The very dense sketch fixture must contain a point.")
    const pointElement = document.querySelector(`[data-sketch-entity-id="${draggedPoint.id}"]`)
    if (!pointElement) throw new Error("The very dense sketch point must be rendered.")

    fireEvent.pointerDown(pointElement, { pointerId: 1 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 180, pointerId: 1 })
    const frame = frames.shift()
    if (!frame) throw new Error("The very dense point drag must schedule an animation frame.")
    act(() => frame(0))
    await act(async () => new Promise((resolve) => window.setTimeout(resolve, 180)))

    expect(solveSketch).toHaveBeenCalledTimes(1)
    expect(onDraftChange).not.toHaveBeenCalled()

    fireEvent.pointerUp(drawing, { pointerId: 1 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
  })

  it("reuses the prewarmed inference index across incremental zoom and point drag", () => {
    const denseSketch = denseRectangleSketchFixture()
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    renderViewport({
      draft: denseSketch,
      sketch: denseSketch,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const draggedPoint = denseSketch.entities.find((entity) => entity.type === "point")
    if (!draggedPoint) throw new Error("The dense sketch fixture must contain a point.")
    const pointSelector = `[data-sketch-entity-id="${draggedPoint.id}"]`
    const pointElement = document.querySelector(pointSelector)
    if (!pointElement) throw new Error("The dense sketch point must be rendered.")
    const buildsBeforeDrag = sketchInferenceIndexBuilds.mock.calls.length

    fireEvent.wheel(drawing, { clientX: 400, clientY: 300, deltaY: 10 })
    fireEvent.pointerDown(pointElement, { pointerId: 1 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 180, pointerId: 1 })
    const frame = frames.shift()
    if (!frame) throw new Error("The point drag must schedule an animation frame.")
    act(() => frame(0))

    expect(buildsBeforeDrag).toBeGreaterThan(0)
    expect(sketchInferenceIndexBuilds).toHaveBeenCalledTimes(buildsBeforeDrag)
  })

  it("limits drag-frame rendering to the point and its incident curves", async () => {
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    const lines = sketch.entities.filter((entity) => entity.type === "line")
    const draggedPoint = pointEntities[0]
    if (!draggedPoint) throw new Error("The rectangle fixture must contain a point.")
    const incidentLines = lines.filter(
      (line) => line.startPointId === draggedPoint.id || line.endPointId === draggedPoint.id,
    )
    const unrelatedLine = lines.find(
      (line) => line.startPointId !== draggedPoint.id && line.endPointId !== draggedPoint.id,
    )
    if (!unrelatedLine) throw new Error("The rectangle fixture must contain an unrelated line.")
    const unrelatedStartPointId = unrelatedLine.startPointId
    let unrelatedLineReads = 0
    const trackedUnrelatedLine = { ...unrelatedLine }
    Object.defineProperty(trackedUnrelatedLine, "startPointId", {
      configurable: true,
      enumerable: true,
      get: () => {
        unrelatedLineReads += 1
        return unrelatedStartPointId
      },
    })
    const trackedSketch = {
      ...sketch,
      entities: sketch.entities.map((entity) =>
        entity.id === unrelatedLine.id ? trackedUnrelatedLine : entity,
      ),
    }
    renderViewport({
      draft: trackedSketch,
      sketch: trackedSketch,
      solveSketch: vi.fn(async () => solveResult()),
    })
    await screen.findByText("Fully constrained")
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    const pointElement = document.querySelector(`[data-sketch-entity-id="${draggedPoint.id}"]`)
    const unrelatedElement = document.querySelector(`[data-sketch-entity-id="${unrelatedLine.id}"]`)
    if (!pointElement || !unrelatedElement) {
      throw new Error("The rectangle geometry must be rendered.")
    }

    fireEvent.pointerDown(pointElement, { pointerId: 1 })
    const readsAfterDragStart = unrelatedLineReads
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 180, pointerId: 1 })
    const frame = frames.shift()
    if (!frame) throw new Error("The point drag must schedule an animation frame.")
    act(() => frame(0))

    const overlay = document.querySelector(`[data-sketch-drag-overlay="${draggedPoint.id}"]`)
    expect(overlay).toBeTruthy()
    expect(overlay?.querySelectorAll("line")).toHaveLength(incidentLines.length)
    expect(drawing.querySelectorAll('[data-sketch-entity-type="line"]')).toHaveLength(lines.length)
    expect(
      incidentLines.every(
        ({ id }) =>
          document.querySelector(`[data-sketch-entity-id="${id}"]`)?.getAttribute("opacity") ===
          "0",
      ),
    ).toBe(true)
    expect(document.querySelector(`[data-sketch-entity-id="${unrelatedLine.id}"]`)).toBe(
      unrelatedElement,
    )
    expect(unrelatedElement.getAttribute("opacity")).toBeNull()
    expect(unrelatedLineReads).toBe(readsAfterDragStart)
  })

  it("persists midpoint inference in the single point-drag commit", () => {
    const onDraftChange = vi.fn()
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    renderViewport({
      draft: sketch,
      sketch,
      solveSketch: vi.fn(async () => solveResult()),
      onDraftChange,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    const draggedPoint = pointEntities[0]
    const midpointLine = sketch.entities.filter((entity) => entity.type === "line")[2]
    if (!draggedPoint || !midpointLine) throw new Error("The rectangle fixture is incomplete.")
    const pointElement = document.querySelector(`[data-sketch-entity-id="${draggedPoint.id}"]`)
    if (!pointElement) throw new Error("The dragged sketch point must be rendered.")

    fireEvent.pointerDown(pointElement, { pointerId: 1 })
    fireEvent.pointerMove(drawing, { clientX: 390, clientY: 280, pointerId: 1 })
    fireEvent.pointerMove(drawing, { clientX: 400, clientY: 276, pointerId: 1 })
    expect(frames).toHaveLength(1)
    expect(document.querySelector('[data-sketch-inference="midpoint"]')).toBeNull()
    const frame = frames.shift()
    if (!frame) throw new Error("The point drag must schedule an animation frame.")
    act(() => frame(0))
    expect(document.querySelector('[data-sketch-inference="midpoint"]')).toBeTruthy()
    expect(onDraftChange).not.toHaveBeenCalled()
    fireEvent.pointerUp(drawing, { pointerId: 1 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    expect(onDraftChange).toHaveBeenCalledWith(
      expect.objectContaining({
        entities: expect.arrayContaining([
          expect.objectContaining({ id: draggedPoint.id, type: "point", x: 15, y: 12 }),
        ]),
        constraints: expect.arrayContaining([
          expect.objectContaining({
            type: "midpoint",
            pointId: draggedPoint.id,
            lineId: midpointLine.id,
          }),
        ]),
      }),
      "record",
    )
  })

  it("drags an authored point onto an earlier sketch point as one associative edit", () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32d1")
    const sourcePointId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32d2")
    const target = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32d3"),
      externalReferences: [],
    }
    const candidate = {
      kind: "point" as const,
      label: "Layout · Point 1",
      sourceSketchId,
      sourcePointId,
      world: [50, 24, 0] as const,
      x: 50,
      y: 24,
    }
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: target,
      externalContextGeometry: [candidate],
      externalPointCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const draggedPoint = sketchEntitiesOfType(target, "point")[0]
    if (!draggedPoint) throw new Error("The drag fixture requires an authored point.")
    const pointElement = document.querySelector(`[data-sketch-entity-id="${draggedPoint.id}"]`)
    if (!pointElement) throw new Error("The authored point must be rendered.")

    fireEvent.pointerDown(pointElement, { pointerId: 1 })
    fireEvent.pointerMove(drawing, {
      ...clientPointForSketch(drawing, candidate),
      pointerId: 1,
    })
    const frame = frames.shift()
    if (!frame) throw new Error("External drag inference must schedule one animation frame.")
    act(() => frame(0))

    expect(document.querySelector('[data-sketch-inference="coincident"]')).toBeTruthy()
    expect(screen.getByText("External inference · Layout · Point 1")).toBeTruthy()
    expect(onDraftChange).not.toHaveBeenCalled()
    view.rerender(
      viewportElement({
        draft: target,
        externalContextGeometry: [{ ...candidate }],
        externalPointCandidates: [{ ...candidate }],
        onDraftChange,
        sketch: target,
        solveSketch,
      }),
    )
    expect(screen.getByText("External inference · Layout · Point 1")).toBeTruthy()
    fireEvent.pointerLeave(drawing, { pointerId: 1 })
    expect(screen.getByText("External inference · Layout · Point 1")).toBeTruthy()
    fireEvent.pointerUp(drawing, { pointerId: 1 })

    expect(onDraftChange).toHaveBeenCalledTimes(1)
    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    expect(reference).toMatchObject({
      kind: "point",
      sourcePointId,
      sourceSketchId,
    })
    if (reference?.kind !== "point") {
      throw new Error("Point drag wake-up must create one stable point reference.")
    }
    expect(updated.entities).toContainEqual(
      expect.objectContaining({ id: draggedPoint.id, type: "point", x: 50, y: 24 }),
    )
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "coincident",
        firstPointId: draggedPoint.id,
        secondPointId: reference.projectedPointId,
      }),
    )
  })

  it("preserves external midpoint priority while dragging onto an earlier sketch line", () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32e1")
    const sourceLineId = sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32e2")
    const target = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32e3"),
      externalReferences: [],
    }
    const candidate = {
      kind: "line" as const,
      label: "Layout · Line 1",
      sourceSketchId,
      sourceLineId,
      sourceStartPointId: sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32e4"),
      sourceEndPointId: sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32e5"),
      start: { world: [40, 24, 0] as const, x: 40, y: 24 },
      end: { world: [60, 24, 0] as const, x: 60, y: 24 },
    }
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      externalContextGeometry: [candidate],
      externalPointCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const draggedPoint = sketchEntitiesOfType(target, "point")[0]
    if (!draggedPoint) throw new Error("The drag fixture requires an authored point.")
    const pointElement = document.querySelector(`[data-sketch-entity-id="${draggedPoint.id}"]`)
    if (!pointElement) throw new Error("The authored point must be rendered.")

    fireEvent.pointerDown(pointElement, { pointerId: 4 })
    fireEvent.pointerMove(drawing, {
      ...clientPointForSketch(drawing, { x: 50, y: 24 }),
      pointerId: 4,
    })
    const frame = frames.shift()
    if (!frame) throw new Error("External midpoint inference must schedule one animation frame.")
    act(() => frame(0))

    expect(document.querySelector('[data-sketch-inference="midpoint"]')).toBeTruthy()
    expect(screen.getByText("External inference · Layout · Line 1")).toBeTruthy()
    fireEvent.pointerUp(drawing, { pointerId: 4 })

    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    if (reference?.kind !== "line") {
      throw new Error("Midpoint drag wake-up must create one stable line reference.")
    }
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "midpoint",
        pointId: draggedPoint.id,
        lineId: reference.projectedLineId,
      }),
    )
  })

  it("drags an authored point onto a stable model curve without persisting renderer identity", () => {
    const target = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32d4"),
      externalReferences: [],
    }
    const candidate = coplanarModelCircleCandidate("0195b5ac-b220-7a2c-8c33-67a36a7f32d5")
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    const onDraftChange = vi.fn()
    const solveSketch = vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const view = renderViewport({
      draft: target,
      externalModelCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch,
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const draggedPoint = sketchEntitiesOfType(target, "point")[0]
    if (!draggedPoint) throw new Error("The drag fixture requires an authored point.")
    const pointElement = document.querySelector(`[data-sketch-entity-id="${draggedPoint.id}"]`)
    if (!pointElement) throw new Error("The authored point must be rendered.")

    fireEvent.pointerDown(pointElement, { pointerId: 2 })
    fireEvent.pointerMove(drawing, {
      ...clientPointForSketch(drawing, { x: 5.2, y: 0.1 }),
      pointerId: 2,
    })
    const frame = frames.shift()
    if (!frame) throw new Error("Model-curve drag inference must schedule one animation frame.")
    act(() => frame(0))

    expect(document.querySelector('[data-sketch-inference="quadrant"]')).toBeTruthy()
    expect(screen.getByText(`External inference · ${candidate.label}`)).toBeTruthy()
    const rebuiltCandidate = { ...candidate, candidateId: "rebuilt-circular-edge" }
    view.rerender(
      viewportElement({
        draft: target,
        externalModelCandidates: [rebuiltCandidate],
        onDraftChange,
        sketch: target,
        solveSketch,
      }),
    )
    expect(screen.getByText(`External inference · ${candidate.label}`)).toBeTruthy()
    fireEvent.pointerUp(drawing, { pointerId: 2 })

    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    const reference = updated.externalReferences?.[0]
    expect(reference).toMatchObject({ kind: "model-curve", reference: candidate.reference })
    if (reference?.kind !== "model-curve") {
      throw new Error("Model-curve drag wake-up must create one stable curve reference.")
    }
    expect(updated.constraints).toContainEqual(
      expect.objectContaining({
        type: "point-on-curve",
        pointId: draggedPoint.id,
        curveId: reference.projectedEntityId,
      }),
    )
    expect(JSON.stringify(updated)).not.toContain("candidateId")
  })

  it("suppresses external drag inference with Shift", () => {
    const sourceSketchId = sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32d6")
    const target = {
      ...sketch,
      id: sketchIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32d7"),
      externalReferences: [],
    }
    const candidate = {
      kind: "point" as const,
      label: "Layout · Point 2",
      sourceSketchId,
      sourcePointId: sketchEntityIdSchema.parse("0195b5ac-b220-7a2c-8c33-67a36a7f32d8"),
      world: [50, 24, 0] as const,
      x: 50,
      y: 24,
    }
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    const onDraftChange = vi.fn()
    renderViewport({
      draft: target,
      externalContextGeometry: [candidate],
      externalPointCandidates: [candidate],
      onDraftChange,
      sketch: target,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
    })
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    mockDrawingRectangle(drawing)
    const draggedPoint = sketchEntitiesOfType(target, "point")[0]
    if (!draggedPoint) throw new Error("The drag fixture requires an authored point.")
    const pointElement = document.querySelector(`[data-sketch-entity-id="${draggedPoint.id}"]`)
    if (!pointElement) throw new Error("The authored point must be rendered.")

    fireEvent.pointerDown(pointElement, { pointerId: 3 })
    fireEvent.pointerMove(drawing, {
      ...clientPointForSketch(drawing, candidate),
      pointerId: 3,
      shiftKey: true,
    })
    const frame = frames.shift()
    if (!frame) throw new Error("Suppressed drag must still schedule one animation frame.")
    act(() => frame(0))

    expect(document.querySelector("[data-sketch-inference]")).toBeNull()
    expect(document.querySelector("[data-sketch-external-inference-label]")).toBeNull()
    fireEvent.pointerUp(drawing, { pointerId: 3, shiftKey: true })

    const updated = sketchRecordSchema.parse(onDraftChange.mock.calls[0]?.[0])
    expect(updated.externalReferences).toEqual([])
    expect(updated.constraints).toHaveLength(target.constraints.length)
  })

  it("renders the latest drag immediately and coalesces stale in-flight solves", async () => {
    const firstPoint = pointEntities[0]
    if (!firstPoint) throw new Error("The rectangle fixture must contain a point.")
    let resolveInFlight: ((result: ActiveSketchSolveResult) => void) | null = null
    const solveSketch = vi
      .fn<NonNullable<React.ComponentProps<typeof SketchViewport>["solveSketch"]>>()
      .mockResolvedValueOnce(solveResult())
      .mockImplementationOnce(
        () =>
          new Promise<ActiveSketchSolveResult>((resolve) => {
            resolveInFlight = resolve
          }),
      )
      .mockResolvedValue(solveResult())
    const onDraftChange = vi.fn()
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback)
      return frames.length
    })
    render(<StatefulSketchViewport solveSketch={solveSketch} onDraftChange={onDraftChange} />)
    await screen.findByText("Fully constrained")
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    const pointSelector = `[data-sketch-entity-id="${firstPoint.id}"]`
    const pointElement = document.querySelector(pointSelector)
    if (!pointElement) throw new Error("The first sketch point must be rendered.")
    const moveAndFlush = (clientX: number, clientY: number) => {
      fireEvent.pointerMove(drawing, { clientX, clientY, pointerId: 1 })
      const frame = frames.shift()
      if (!frame) throw new Error("The point drag must schedule an animation frame.")
      act(() => frame(0))
    }

    fireEvent.pointerDown(pointElement, { pointerId: 1 })
    moveAndFlush(500, 240)
    await waitFor(() => expect(solveSketch).toHaveBeenCalledTimes(2))
    moveAndFlush(600, 180)

    expect(solveSketch).toHaveBeenCalledTimes(2)
    expect(document.querySelector(pointSelector)?.getAttribute("cx")).toBe("65")
    expect(document.querySelector(pointSelector)?.getAttribute("cy")).toBe("36")
    await act(async () => resolveInFlight?.(solveResult()))
    await waitFor(() => expect(solveSketch).toHaveBeenCalledTimes(3))
    expect(solveSketch).toHaveBeenLastCalledWith(
      7,
      expect.objectContaining({ id: sketch.id }),
      expect.objectContaining({
        draggedPoints: [{ entityId: firstPoint.id, x: 65, y: 36 }],
      }),
    )
    await act(async () => new Promise((resolve) => window.setTimeout(resolve, 50)))
    expect(solveSketch).toHaveBeenCalledTimes(3)
  })

  it("keeps the final drag target when the pointer is released before the frame", async () => {
    const firstPoint = pointEntities[0]
    if (!firstPoint) throw new Error("The rectangle fixture must contain a point.")
    const finalPoint = { x: 65, y: 36 }
    let resolveReleasedDrag: ((result: ActiveSketchSolveResult) => void) | null = null
    const solveSketch = vi
      .fn<NonNullable<React.ComponentProps<typeof SketchViewport>["solveSketch"]>>()
      .mockResolvedValueOnce(solveResult())
      .mockImplementationOnce(
        () =>
          new Promise<ActiveSketchSolveResult>((resolve) => {
            resolveReleasedDrag = resolve
          }),
      )
      .mockResolvedValue(solveResult(new Map([[firstPoint.id, finalPoint]])))
    const frames = new Map<number, FrameRequestCallback>()
    let frameId = 0
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frameId += 1
      frames.set(frameId, callback)
      return frameId
    })
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation((id) => {
      frames.delete(id)
    })
    render(<StatefulSketchViewport solveSketch={solveSketch} />)
    await screen.findByText("Fully constrained")
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    const pointSelector = `[data-sketch-entity-id="${firstPoint.id}"]`
    const pointElement = document.querySelector(pointSelector)
    if (!pointElement) throw new Error("The first sketch point must be rendered.")

    fireEvent.pointerDown(pointElement, { pointerId: 1 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 180, pointerId: 1 })
    fireEvent.pointerUp(drawing, { pointerId: 1 })

    expect(frames).toHaveLength(0)
    expect(document.querySelector(pointSelector)?.getAttribute("cx")).toBe("65")
    expect(document.querySelector(pointSelector)?.getAttribute("cy")).toBe("36")
    await waitFor(() => expect(solveSketch).toHaveBeenCalledTimes(2))
    expect(solveSketch).toHaveBeenLastCalledWith(
      7,
      expect.objectContaining({ id: sketch.id }),
      expect.objectContaining({
        draggedPoints: [{ entityId: firstPoint.id, ...finalPoint }],
      }),
    )

    await act(async () =>
      resolveReleasedDrag?.(solveResult(new Map([[firstPoint.id, finalPoint]]))),
    )
    await waitFor(() => expect(solveSketch).toHaveBeenCalledTimes(3))
    expect(document.querySelector(pointSelector)?.getAttribute("cx")).toBe("65")
    expect(document.querySelector(pointSelector)?.getAttribute("cy")).toBe("36")
  })

  it("cancels the queued drag frame when pointer input is interrupted", async () => {
    const firstPoint = pointEntities[0]
    if (!firstPoint) throw new Error("The rectangle fixture must contain a point.")
    const onDraftChange = vi.fn()
    const frames = new Map<number, FrameRequestCallback>()
    let frameId = 0
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frameId += 1
      frames.set(frameId, callback)
      return frameId
    })
    const cancelAnimationFrame = vi
      .spyOn(window, "cancelAnimationFrame")
      .mockImplementation((id) => {
        frames.delete(id)
      })
    render(
      <StatefulSketchViewport
        solveSketch={vi.fn(async () => solveResult())}
        onDraftChange={onDraftChange}
      />,
    )
    await screen.findByText("Fully constrained")
    const drawing = screen.getByRole("img", { name: "Editable sketch geometry" })
    vi.spyOn(drawing, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 800,
      height: 600,
      right: 800,
      bottom: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })
    const pointElement = document.querySelector(`[data-sketch-entity-id="${firstPoint.id}"]`)
    if (!pointElement) throw new Error("The first sketch point must be rendered.")

    fireEvent.pointerDown(pointElement, { pointerId: 1 })
    fireEvent.pointerMove(drawing, { clientX: 600, clientY: 180, pointerId: 1 })
    fireEvent.pointerCancel(drawing, { pointerId: 1 })

    expect(cancelAnimationFrame).toHaveBeenCalledWith(1)
    expect(frames).toHaveLength(0)
    expect(onDraftChange).toHaveBeenCalledTimes(1)
    await act(async () => new Promise((resolve) => window.setTimeout(resolve, 20)))
    expect(onDraftChange).toHaveBeenCalledTimes(1)
  })

  it("shows changed authored geometry immediately and resets stale solver continuation", async () => {
    const firstPoint = pointEntities[0]
    if (!firstPoint) throw new Error("The rectangle fixture must contain a point.")
    let resolveChangedDraft: ((result: ActiveSketchSolveResult) => void) | null = null
    const solveSketch = vi
      .fn<NonNullable<React.ComponentProps<typeof SketchViewport>["solveSketch"]>>()
      .mockResolvedValueOnce(solveResult())
      .mockImplementationOnce(
        () =>
          new Promise<ActiveSketchSolveResult>((resolve) => {
            resolveChangedDraft = resolve
          }),
      )
    const result = renderViewport({ draft: sketch, sketch, solveSketch })
    await screen.findByText("Fully constrained")
    const pointSelector = `[data-sketch-entity-id="${firstPoint.id}"]`
    expect(document.querySelector(pointSelector)?.getAttribute("cx")).toBe(String(firstPoint.x))
    const movedDraft = moveSketchPoint(sketch, firstPoint.id, { x: 80, y: 80 })

    result.rerender(viewportElement({ draft: movedDraft, sketch, solveSketch }))

    await screen.findByText("Solving the saved sketch locally…")
    expect(document.querySelector(pointSelector)?.getAttribute("cx")).toBe("80")
    await waitFor(() => expect(solveSketch).toHaveBeenCalledTimes(2))
    expect(solveSketch.mock.calls[1]?.[2]?.continuation).toBeNull()
    await act(async () => {
      resolveChangedDraft?.(solveResult(new Map([[firstPoint.id, { x: 12, y: 8 }]])))
    })
    await waitFor(() =>
      expect(document.querySelector(pointSelector)?.getAttribute("cx")).toBe("12"),
    )
  })

  it("resets solver continuation after a dimension value changes", async () => {
    const dimension = sketch.constraints.find(
      (constraint) => constraint.type === "horizontal-distance" && "value" in constraint,
    )
    if (!dimension) throw new Error("The rectangle fixture must contain a width dimension.")
    const solveSketch = vi
      .fn<NonNullable<React.ComponentProps<typeof SketchViewport>["solveSketch"]>>()
      .mockResolvedValueOnce(solveResult())
      .mockImplementationOnce(() => new Promise<ActiveSketchSolveResult>(() => undefined))
    const result = renderViewport({ draft: sketch, sketch, solveSketch })
    await screen.findByText("Fully constrained")
    expect(document.querySelector('[data-sketch-profile-index="0"]')).toBeTruthy()
    const changedDimension = sketchRecordSchema.parse({
      ...sketch,
      constraints: sketch.constraints.map((constraint) =>
        constraint.id === dimension.id
          ? { ...dimension, value: createLengthQuantity(dimension.value.value + 10) }
          : constraint,
      ),
    })

    result.rerender(viewportElement({ draft: changedDimension, sketch, solveSketch }))

    await screen.findByText("Solving the saved sketch locally…")
    await waitFor(() => expect(solveSketch).toHaveBeenCalledTimes(2))
    expect(solveSketch.mock.calls[1]?.[2]?.continuation).toBeNull()
  })
})

describe("sketch operation layer", () => {
  function renderTransformOverlay(
    props: Partial<SketchViewportTestProps> & Pick<SketchViewportTestProps, "onDraftChange">,
  ) {
    const fixture = lineSketchFixture("b2f0", [{ start: { x: -10, y: 0 }, end: { x: 10, y: 0 } }])
    const line = fixture.entities.find((entity) => entity.type === "line")
    if (!line) throw new Error("The transform fixture must contain a line.")
    const viewportProps: SketchViewportTestProps = {
      overlay: true,
      draft: fixture,
      editorTool: "transform",
      selectedEntityIds: [line.id],
      sketch: fixture,
      solveSketch: vi.fn(() => new Promise<ActiveSketchSolveResult>(() => undefined)),
      ...props,
    }
    const view = renderViewport(viewportProps)
    return {
      view,
      rerender: (next: Partial<SketchViewportTestProps>) =>
        view.rerender(viewportElement({ ...viewportProps, ...next })),
    }
  }

  it("renders operation panels above the sketch region and keeps keyboard focus in them", async () => {
    const user = userEvent.setup()
    const onDraftChange = vi.fn()
    const { rerender } = renderTransformOverlay({ onDraftChange })
    const panel = await screen.findByRole("form", { name: "Precise transform" })
    const layer = document.querySelector<HTMLElement>("[data-sketch-operation-layer]")
    if (!layer) throw new Error("Overlay sketch viewports must provide an operation layer.")
    // The layer is a sibling of the sketch section, so it can stack above the view controls.
    expect(layer.contains(panel)).toBe(true)
    expect(screen.getByRole("region", { name: "2D sketch workspace" }).contains(panel)).toBe(false)
    expect(layer.className).toContain("pointer-events-none")
    expect(panel.className).toContain("pointer-events-auto")

    const [first, second] = within(panel).getAllByRole("combobox")
    if (!first || !second) throw new Error("The transform panel must expose its fields.")
    await user.click(first)
    expect(document.activeElement).toBe(first)
    await user.tab()
    expect(document.activeElement).toBe(second)
    // Editing keys stay with the field instead of reaching the sketch canvas.
    await user.keyboard("{Backspace}{Delete}")
    expect(onDraftChange).not.toHaveBeenCalled()

    // Re-rendering the editor keeps the portaled panel mounted with its focus and draft value.
    await user.type(second, "7")
    const typed = (second as HTMLInputElement).value
    rerender({ onEditorToolChange: vi.fn() })
    expect(document.activeElement).toBe(second)
    expect((second as HTMLInputElement).value).toBe(typed)
  })

  it("hides and disables the layer while the 3D context owns navigation", async () => {
    const { rerender } = renderTransformOverlay({ onDraftChange: vi.fn() })
    await screen.findByRole("form", { name: "Precise transform" })
    rerender({ interactive: false })
    const layer = document.querySelector<HTMLElement>("[data-sketch-operation-layer]")
    expect(layer?.hasAttribute("inert")).toBe(true)
    expect(layer?.getAttribute("aria-hidden")).toBe("true")
    expect(layer?.className).toContain("opacity-0")
    expect(screen.queryByRole("form", { name: "Precise transform" })).toBeNull()
  })

  it("renders panels in place without an overlay layer", async () => {
    renderTransformOverlay({ onDraftChange: vi.fn(), overlay: false })
    const panel = await screen.findByRole("form", { name: "Precise transform" })
    expect(document.querySelector("[data-sketch-operation-layer]")).toBeNull()
    expect(screen.getByRole("region", { name: "2D sketch workspace" }).contains(panel)).toBe(true)
  })
})
