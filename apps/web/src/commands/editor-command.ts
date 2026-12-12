export const editorCommandIds = {
  renderPicture: "org.vibeshape.editor.render-picture",
  createDrawing: "org.vibeshape.editor.create-drawing",
  lightweighting: "org.vibeshape.editor.lightweighting",
  quickLightweighting: "org.vibeshape.editor.quick-lightweighting",
  generativeDesign: "org.vibeshape.editor.generative-design",
  createConnectMounts: "org.vibeshape.editor.part-design.create-connect-mounts",
  createCoil: "org.vibeshape.editor.part-design.create-coil",
  createFdm: "org.vibeshape.editor.part-design.create-fdm",
  placePart: "org.vibeshape.editor.part-design.place-part",
  mirrorPart: "org.vibeshape.editor.part-design.mirror-part",
  shellPart: "org.vibeshape.editor.part-design.shell-part",
  draftPart: "org.vibeshape.editor.part-design.draft-part",
  thickenPart: "org.vibeshape.editor.part-design.thicken-part",
  scalePart: "org.vibeshape.editor.part-design.scale-part",
  splitPart: "org.vibeshape.editor.part-design.split-part",
  patternPart: "org.vibeshape.editor.part-design.pattern-part",
  threadPart: "org.vibeshape.editor.part-design.thread-part",
  compoundParts: "org.vibeshape.editor.part-design.compound-parts",
  unionParts: "org.vibeshape.editor.part-design.union-parts",

  openShortcutHelp: "org.vibeshape.editor.shortcuts.help",
  cancelActive: "org.vibeshape.editor.cancel-active",
  documentUndo: "org.vibeshape.editor.document.undo",
  documentRedo: "org.vibeshape.editor.document.redo",
  createHole: "org.vibeshape.editor.part-design.create-hole",
  createFillet: "org.vibeshape.editor.part-design.create-fillet",
  createChamfer: "org.vibeshape.editor.part-design.create-chamfer",
  createBox: "org.vibeshape.editor.part-design.create-box",
  createCylinder: "org.vibeshape.editor.part-design.create-cylinder",
  createSphere: "org.vibeshape.editor.part-design.create-sphere",
  createCone: "org.vibeshape.editor.part-design.create-cone",
  createPyramid: "org.vibeshape.editor.part-design.create-pyramid",
  createTorus: "org.vibeshape.editor.part-design.create-torus",
  createDatumPlane: "org.vibeshape.editor.reference-geometry.create-datum-plane",
  createDatumPoint: "org.vibeshape.editor.reference-geometry.create-datum-point",
  createExtrusion: "org.vibeshape.editor.part-design.create-extrusion",
  createRevolve: "org.vibeshape.editor.part-design.create-revolve",
  createLoft: "org.vibeshape.editor.part-design.create-loft",
  createSweep: "org.vibeshape.editor.part-design.create-sweep",
  createSketch: "org.vibeshape.editor.sketch.create",
  createSubtract: "org.vibeshape.editor.part-design.create-subtract",
  measure: "org.vibeshape.editor.measurements.measure",
  pressPull: "org.vibeshape.editor.part-design.press-pull",
  surfaceTexture: "org.vibeshape.editor.surface-texture",
  sketchDimension: "org.vibeshape.editor.sketch.tool.dimension",
  sketchConstraintCoincident: "org.vibeshape.editor.sketch.constraint.coincident",
  sketchConstraintConcentric: "org.vibeshape.editor.sketch.constraint.concentric",
  sketchConstraintEqual: "org.vibeshape.editor.sketch.constraint.equal",
  sketchConstraintFixed: "org.vibeshape.editor.sketch.constraint.fixed",
  sketchConstraintHorizontal: "org.vibeshape.editor.sketch.constraint.horizontal",
  sketchConstraintMidpoint: "org.vibeshape.editor.sketch.constraint.midpoint",
  sketchConstraintParallel: "org.vibeshape.editor.sketch.constraint.parallel",
  sketchConstraintPerpendicular: "org.vibeshape.editor.sketch.constraint.perpendicular",
  sketchConstraintPointOnCurve: "org.vibeshape.editor.sketch.constraint.point-on-curve",
  sketchConstraintPointOnLine: "org.vibeshape.editor.sketch.constraint.point-on-line",
  sketchConstraintSymmetric: "org.vibeshape.editor.sketch.constraint.symmetric",
  sketchConstraintTangent: "org.vibeshape.editor.sketch.constraint.tangent",
  sketchConstraintVertical: "org.vibeshape.editor.sketch.constraint.vertical",
  sketchAlignedRectangle: "org.vibeshape.editor.sketch.tool.aligned-rectangle",
  sketchArc: "org.vibeshape.editor.sketch.tool.arc",
  sketchMidpointLine: "org.vibeshape.editor.sketch.tool.midpoint-line",
  sketchThreePointArc: "org.vibeshape.editor.sketch.tool.three-point-arc",
  sketchThreePointCircle: "org.vibeshape.editor.sketch.tool.three-point-circle",
  toggleAllSketchVisibility: "org.vibeshape.editor.sketch.view.toggle-all-visibility",
  sketchCenterRectangle: "org.vibeshape.editor.sketch.tool.center-rectangle",
  sketchCenteredAlignedRectangle: "org.vibeshape.editor.sketch.tool.centered-aligned-rectangle",
  sketchCenteredSlot: "org.vibeshape.editor.sketch.tool.centered-slot",
  sketchCircle: "org.vibeshape.editor.sketch.tool.circle",
  sketchEllipse: "org.vibeshape.editor.sketch.tool.ellipse",
  sketchText: "org.vibeshape.editor.sketch.text",
  sketchBezier: "org.vibeshape.editor.sketch.tool.cubic-bezier",
  sketchSpline: "org.vibeshape.editor.sketch.tool.spline",
  sketchEllipticalArc: "org.vibeshape.editor.sketch.tool.elliptical-arc",
  sketchCircularPattern: "org.vibeshape.editor.sketch.modify.circular-pattern",
  sketchCircumscribedPolygon: "org.vibeshape.editor.sketch.tool.circumscribed-polygon",
  sketchConstruction: "org.vibeshape.editor.sketch.toggle-construction",
  sketchExtend: "org.vibeshape.editor.sketch.modify.extend",
  sketchLine: "org.vibeshape.editor.sketch.tool.line",
  sketchLinearPattern: "org.vibeshape.editor.sketch.modify.linear-pattern",
  sketchMirror: "org.vibeshape.editor.sketch.modify.mirror",
  sketchFillet: "org.vibeshape.editor.sketch.modify.fillet",
  sketchChamfer: "org.vibeshape.editor.sketch.modify.chamfer",
  sketchOffset: "org.vibeshape.editor.sketch.modify.offset",
  sketchNavigateView: "org.vibeshape.editor.sketch.view.navigate",
  sketchOrbitView: "org.vibeshape.editor.sketch.view.orbit",
  sketchFinalContext: "org.vibeshape.editor.sketch.view.final-context",
  sketchInscribedPolygon: "org.vibeshape.editor.sketch.tool.inscribed-polygon",
  sketchPoint: "org.vibeshape.editor.sketch.tool.point",
  sketchRectangle: "org.vibeshape.editor.sketch.tool.rectangle",
  sketchSlot: "org.vibeshape.editor.sketch.tool.slot",
  sketchSlotAroundLine: "org.vibeshape.editor.sketch.tool.slot-around-line",
  sketchRedo: "org.vibeshape.editor.sketch.redo",
  sketchNormalView: "org.vibeshape.editor.sketch.view.normal",
  sketchSelect: "org.vibeshape.editor.sketch.tool.select",
  sketchTangentArc: "org.vibeshape.editor.sketch.tool.tangent-arc",
  sketchSplit: "org.vibeshape.editor.sketch.modify.split",
  sketchTransform: "org.vibeshape.editor.sketch.modify.transform",
  sketchTrim: "org.vibeshape.editor.sketch.modify.trim",
  sketchUse: "org.vibeshape.editor.sketch.reference.use",
  sketchUndo: "org.vibeshape.editor.sketch.undo",
  workspaceModel: "org.vibeshape.editor.workspace.model",
  workspaceSketch: "org.vibeshape.editor.workspace.sketch",
} as const

export type EditorCommandId = (typeof editorCommandIds)[keyof typeof editorCommandIds]

export type EditorCommandGroup = "workspace" | "modeling" | "sketch" | "history"

export type EditorCommandToolbarGroup =
  | "workspace"
  | "model-primary"
  | "model-part"
  | "model-inspection"
  | "model-primitives"
  | "sketch-tools"
  | "sketch-precision"
  | "sketch-mode"
  | "sketch-modify"
  | "sketch-view"
  | "history"

export type EditorCommandSketchFamilyId =
  | "arc"
  | "circle"
  | "constraint"
  | "line"
  | "polygon"
  | "rectangle"
  | "slot"
  | "spline"

type EditorCommandSketchPresentationBase = Readonly<{
  compactToolbar?: "visible" | "overflow"
  shortcutOrder?: number
}>

export type EditorCommandSketchPresentation = EditorCommandSketchPresentationBase &
  (
    | Readonly<{
        family: EditorCommandSketchFamilyId
        familyDefault?: true
        familyOrder: number
      }>
    | Readonly<{
        family?: never
        familyDefault?: never
        familyOrder?: never
      }>
  )

export type EditorCommandIcon =
  | "render-picture"
  | "drawing"
  | "generative-design"
  | "fdm-tools"
  | "sketch-fillet"
  | "sketch-chamfer"
  | "sketch-transform"
  | "navigate-view"
  | "lightweighting"
  | "quick-lightweighting"
  | "shell"
  | "draft"
  | "thicken"
  | "scale"
  | "thread"
  | "compound"
  | "union"
  | "connect-mounts"
  | "surface-texture"
  | "keyboard"
  | "aligned-rectangle"
  | "arc"
  | "box"
  | "cancel"
  | "circle"
  | "ellipse"
  | "spline"
  | "interpolated-spline"
  | "text"
  | "elliptical-arc"
  | "circular-pattern"
  | "circumscribed-polygon"
  | "center-rectangle"
  | "centered-aligned-rectangle"
  | "centered-slot"
  | "construction"
  | "constraint-coincident"
  | "constraint-concentric"
  | "constraint-equal"
  | "constraint-fixed"
  | "constraint-horizontal"
  | "constraint-midpoint"
  | "constraint-parallel"
  | "constraint-perpendicular"
  | "constraint-point-on-curve"
  | "constraint-point-on-line"
  | "constraint-symmetric"
  | "constraint-tangent"
  | "constraint-vertical"
  | "hole"
  | "fillet"
  | "chamfer"
  | "cylinder"
  | "sphere"
  | "cone"
  | "pyramid"
  | "torus"
  | "datum-plane"
  | "datum-point"
  | "dimension"
  | "measure"
  | "extrude"
  | "revolve"
  | "loft"
  | "sweep"
  | "coil"
  | "extend"
  | "line"
  | "linear-pattern"
  | "mirror"
  | "offset"
  | "orbit-view"
  | "final-context"
  | "inscribed-polygon"
  | "midpoint-line"
  | "model"
  | "normal-view"
  | "point"
  | "rectangle"
  | "redo"
  | "select"
  | "sketch"
  | "slot"
  | "slot-around-line"
  | "split"
  | "split-body"
  | "transform"
  | "subtract"
  | "tangent-arc"
  | "trim"
  | "use-external-geometry"
  | "undo"
  | "three-point-arc"
  | "three-point-circle"
  | "sketch-visibility"

export type EditorCommandLabelKey =
  | "renderPicture"
  | "createDrawing"
  | "pressPull"
  | "quickLightweighting"
  | "generativeDesign"
  | "lightweighting"
  | "createConnectMounts"
  | "createCoil"
  | "createFdm"
  | "placePart"
  | "mirrorPart"
  | "shellPart"
  | "draftPart"
  | "thickenPart"
  | "scalePart"
  | "splitPart"
  | "patternPart"
  | "threadPart"
  | "compoundParts"
  | "unionParts"
  | "surfaceTexture"
  | "openShortcutHelp"
  | "createHole"
  | "cancelActive"
  | "documentUndo"
  | "documentRedo"
  | "createFillet"
  | "createChamfer"
  | "createBox"
  | "createCylinder"
  | "createSphere"
  | "createCone"
  | "createPyramid"
  | "createTorus"
  | "createDatumPlane"
  | "createDatumPoint"
  | "createExtrusion"
  | "createRevolve"
  | "createLoft"
  | "createSweep"
  | "createSketch"
  | "createSubtract"
  | "measure"
  | "sketchAlignedRectangle"
  | "sketchArc"
  | "sketchMidpointLine"
  | "sketchThreePointArc"
  | "sketchThreePointCircle"
  | "sketchCenterRectangle"
  | "sketchCenteredAlignedRectangle"
  | "sketchCenteredSlot"
  | "sketchCircle"
  | "sketchEllipse"
  | "sketchSpline"
  | "sketchBezier"
  | "sketchText"
  | "sketchEllipticalArc"
  | "sketchCircularPattern"
  | "sketchCircumscribedPolygon"
  | "sketchConstruction"
  | "sketchConstraintCoincident"
  | "sketchConstraintConcentric"
  | "sketchConstraintEqual"
  | "sketchConstraintFixed"
  | "sketchConstraintHorizontal"
  | "sketchConstraintMidpoint"
  | "sketchConstraintParallel"
  | "sketchConstraintPerpendicular"
  | "sketchConstraintPointOnCurve"
  | "sketchConstraintPointOnLine"
  | "sketchConstraintSymmetric"
  | "sketchConstraintTangent"
  | "sketchConstraintVertical"
  | "sketchDimension"
  | "sketchExtend"
  | "sketchLine"
  | "sketchLinearPattern"
  | "sketchMirror"
  | "sketchFillet"
  | "sketchChamfer"
  | "sketchOffset"
  | "sketchNavigateView"
  | "sketchOrbitView"
  | "sketchFinalContext"
  | "sketchInscribedPolygon"
  | "sketchPoint"
  | "sketchRectangle"
  | "sketchSlot"
  | "sketchSlotAroundLine"
  | "sketchRedo"
  | "sketchNormalView"
  | "sketchSelect"
  | "sketchSplit"
  | "sketchTransform"
  | "sketchTangentArc"
  | "sketchTrim"
  | "sketchUse"
  | "sketchUndo"
  | "toggleAllSketchVisibility"
  | "workspaceModel"
  | "workspaceSketch"

export type EditorCommandDisabledReason =
  | "selectBodyFace"
  | "activeFeature"
  | "activeSketch"
  | "documentLoading"
  | "documentUnavailable"
  | "hideFinalContext"
  | "noActiveCommand"
  | "noSketchRedo"
  | "noDocumentRedo"
  | "noSavedSketches"
  | "noSketchUndo"
  | "noDocumentUndo"
  | "readOnly"
  | "saving"
  | "requiresExistingSketch"
  | "requiresSketch"
  | "selectProfile"
  | "selectHolePoints"
  | "selectSolid"
  | "selectTwoSolids"
  | "selectSketchLine"

export type EditorCommandShortcut = Readonly<{
  key: string
  modifiers?: readonly ("alt" | "mod" | "shift")[]
}>

export type EditorCommandDescriptor = Readonly<{
  group: EditorCommandGroup
  icon: EditorCommandIcon
  id: EditorCommandId
  labelKey: EditorCommandLabelKey
  ownerModuleId: string
  sketchPresentation?: EditorCommandSketchPresentation
  shortcut?: EditorCommandShortcut
  toolbarGroup?: EditorCommandToolbarGroup
}>

export type EditorCommandEligibility =
  | Readonly<{ enabled: true }>
  | Readonly<{ enabled: false; reason: EditorCommandDisabledReason }>

export type EditorCommandHandler<Context> = Readonly<{
  execute: (context: Context) => unknown
  getEligibility: (context: Context) => EditorCommandEligibility
  id: EditorCommandId
  isActive?: (context: Context) => boolean
  isToolbarVisible?: (context: Context) => boolean
  ownerModuleId: string
}>

export type ResolvedEditorCommand = Readonly<{
  active: boolean | undefined
  descriptor: EditorCommandDescriptor
  eligibility: EditorCommandEligibility
  invoke: () => unknown
  toolbarVisible: boolean
}>

export type EditorCommandRegistry<Context> = Readonly<{
  descriptors: readonly EditorCommandDescriptor[]
  resolve: (context: Context) => readonly ResolvedEditorCommand[]
}>

export type EditorCommandRegistryDiagnostic = Readonly<{
  code:
    | "duplicate-descriptor"
    | "duplicate-handler"
    | "invalid-presentation"
    | "missing-handler"
    | "orphan-handler"
    | "owner-mismatch"
  message: string
}>

export type EditorCommandRegistryResult<Context> =
  | Readonly<{ ok: true; registry: EditorCommandRegistry<Context> }>
  | Readonly<{ ok: false; diagnostic: EditorCommandRegistryDiagnostic }>

const enabled = { enabled: true } as const

export function editorCommandEnabled(): EditorCommandEligibility {
  return enabled
}

export function editorCommandDisabled(
  reason: EditorCommandDisabledReason,
): EditorCommandEligibility {
  return { enabled: false, reason }
}

function registryFailure(
  code: EditorCommandRegistryDiagnostic["code"],
  message: string,
): Readonly<{ ok: false; diagnostic: EditorCommandRegistryDiagnostic }> {
  return { ok: false, diagnostic: { code, message } }
}

type SketchPresentationValidationState = {
  familyDefaults: Map<EditorCommandSketchFamilyId, EditorCommandId>
  familyOrders: Map<string, EditorCommandId>
  families: Set<EditorCommandSketchFamilyId>
  shortcutOrders: Map<number, EditorCommandId>
}

function invalidPresentation(message: string): EditorCommandRegistryDiagnostic {
  return { code: "invalid-presentation", message }
}

function validateCompactToolbarPresentation(
  descriptor: EditorCommandDescriptor,
  presentation: EditorCommandSketchPresentation,
): EditorCommandRegistryDiagnostic | null {
  if (presentation.compactToolbar !== undefined && descriptor.toolbarGroup !== "sketch-modify") {
    return invalidPresentation(
      `Editor command ${descriptor.id} places compact sketch-toolbar metadata outside sketch-modify.`,
    )
  }
  return null
}

function validateShortcutPresentation(
  descriptor: EditorCommandDescriptor,
  presentation: EditorCommandSketchPresentation,
  state: SketchPresentationValidationState,
): EditorCommandRegistryDiagnostic | null {
  if (presentation.shortcutOrder === undefined) return null
  if (!Number.isSafeInteger(presentation.shortcutOrder) || presentation.shortcutOrder < 0) {
    return invalidPresentation(
      `Editor command ${descriptor.id} has an invalid sketch shortcut order.`,
    )
  }
  const existing = state.shortcutOrders.get(presentation.shortcutOrder)
  if (existing) {
    return invalidPresentation(
      `Editor commands ${existing} and ${descriptor.id} share sketch shortcut order ${presentation.shortcutOrder}.`,
    )
  }
  state.shortcutOrders.set(presentation.shortcutOrder, descriptor.id)
  return null
}

function validateFamilyPresentation(
  descriptor: EditorCommandDescriptor,
  presentation: EditorCommandSketchPresentation,
  state: SketchPresentationValidationState,
): EditorCommandRegistryDiagnostic | null {
  if (!presentation.family) return null
  const expectedToolbarGroup =
    presentation.family === "constraint" ? "sketch-precision" : "sketch-tools"
  if (descriptor.toolbarGroup !== expectedToolbarGroup) {
    return invalidPresentation(
      `Editor command ${descriptor.id} places sketch-family metadata outside ${expectedToolbarGroup}.`,
    )
  }
  if (!Number.isSafeInteger(presentation.familyOrder) || presentation.familyOrder < 0) {
    return invalidPresentation(
      `Editor command ${descriptor.id} has an invalid order in sketch family ${presentation.family}.`,
    )
  }
  state.families.add(presentation.family)
  const familyOrderKey = `${presentation.family}:${presentation.familyOrder}`
  const existingFamilyCommand = state.familyOrders.get(familyOrderKey)
  if (existingFamilyCommand) {
    return invalidPresentation(
      `Editor commands ${existingFamilyCommand} and ${descriptor.id} share order ${presentation.familyOrder} in sketch family ${presentation.family}.`,
    )
  }
  state.familyOrders.set(familyOrderKey, descriptor.id)
  if (!presentation.familyDefault) return null
  const existingDefault = state.familyDefaults.get(presentation.family)
  if (existingDefault) {
    return invalidPresentation(
      `Sketch family ${presentation.family} has multiple defaults: ${existingDefault} and ${descriptor.id}.`,
    )
  }
  state.familyDefaults.set(presentation.family, descriptor.id)
  return null
}

function validateSketchPresentation(
  descriptor: EditorCommandDescriptor,
  state: SketchPresentationValidationState,
): EditorCommandRegistryDiagnostic | null {
  const presentation = descriptor.sketchPresentation
  if (!presentation) return null
  return (
    validateCompactToolbarPresentation(descriptor, presentation) ??
    validateShortcutPresentation(descriptor, presentation, state) ??
    validateFamilyPresentation(descriptor, presentation, state)
  )
}

function validateSketchPresentations(
  descriptors: readonly EditorCommandDescriptor[],
): EditorCommandRegistryDiagnostic | null {
  const state: SketchPresentationValidationState = {
    familyDefaults: new Map(),
    familyOrders: new Map(),
    families: new Set(),
    shortcutOrders: new Map(),
  }
  for (const descriptor of descriptors) {
    const diagnostic = validateSketchPresentation(descriptor, state)
    if (diagnostic) return diagnostic
  }
  for (const family of state.families) {
    if (!state.familyDefaults.has(family)) {
      return invalidPresentation(`Sketch family ${family} has no default command.`)
    }
  }
  return null
}

export function createEditorCommandRegistry<Context>(
  descriptors: readonly EditorCommandDescriptor[],
  handlers: readonly EditorCommandHandler<Context>[],
): EditorCommandRegistryResult<Context> {
  const descriptorsById = new Map<EditorCommandId, EditorCommandDescriptor>()
  for (const descriptor of descriptors) {
    if (descriptorsById.has(descriptor.id)) {
      return registryFailure(
        "duplicate-descriptor",
        `Editor command descriptor ${descriptor.id} is registered twice.`,
      )
    }
    descriptorsById.set(descriptor.id, descriptor)
  }

  const presentationDiagnostic = validateSketchPresentations(descriptors)
  if (presentationDiagnostic) return { ok: false, diagnostic: presentationDiagnostic }

  const handlersById = new Map<EditorCommandId, EditorCommandHandler<Context>>()
  for (const handler of handlers) {
    if (handlersById.has(handler.id)) {
      return registryFailure(
        "duplicate-handler",
        `Editor command handler ${handler.id} is registered twice.`,
      )
    }
    const descriptor = descriptorsById.get(handler.id)
    if (!descriptor) {
      return registryFailure(
        "orphan-handler",
        `Editor command handler ${handler.id} has no descriptor.`,
      )
    }
    if (handler.ownerModuleId !== descriptor.ownerModuleId) {
      return registryFailure(
        "owner-mismatch",
        `Editor command handler ${handler.id} does not belong to ${descriptor.ownerModuleId}.`,
      )
    }
    handlersById.set(handler.id, handler)
  }

  const descriptorWithoutHandler = descriptors.find(({ id }) => !handlersById.has(id))
  if (descriptorWithoutHandler) {
    return registryFailure(
      "missing-handler",
      `Editor command ${descriptorWithoutHandler.id} has no trusted handler.`,
    )
  }

  return {
    ok: true,
    registry: {
      descriptors,
      resolve: (context) =>
        descriptors.map((descriptor) => {
          const handler = handlersById.get(descriptor.id)
          if (!handler) {
            throw new Error(`Editor command ${descriptor.id} lost its composed handler.`)
          }
          const eligibility = handler.getEligibility(context)
          return {
            active: handler.isActive?.(context),
            descriptor,
            eligibility,
            invoke: () => (eligibility.enabled ? handler.execute(context) : undefined),
            toolbarVisible:
              descriptor.toolbarGroup !== undefined &&
              (handler.isToolbarVisible?.(context) ?? true),
          }
        }),
    },
  }
}
