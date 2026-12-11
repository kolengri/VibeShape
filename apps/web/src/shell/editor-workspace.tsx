import type { SketchDisplayRecord } from "@vibeshape/application/sketch-display"
import {
  type SupportFrame,
  type SupportFrameGeometryRecord,
  sketchFrame,
} from "@vibeshape/application/support-frame"
import type { AssistantToolTargets } from "@vibeshape/automation-api/assistant"
import {
  boxFeatureParametersSchema,
  canonicalJson,
  coneFeatureParametersSchema,
  coneFeatureParametersV2Schema,
  cylinderFeatureParametersSchema,
  type DocumentSnapshot,
  type FeatureId,
  type FeatureRecord,
  MAX_SKETCH_PROFILE_SET_BOUNDARY_ENTITIES,
  MAX_SKETCH_PROFILE_SET_PROFILES,
  type PartId,
  pyramidFeatureParametersSchema,
  readExtrusionFeatureParameters,
  readRevolveFeatureParameters,
  type revolveFeatureParametersSchema,
  type SketchConstraintId,
  type SketchEntityId,
  type SketchExternalReferenceId,
  type SketchId,
  type SketchProfileSelector,
  type SketchRecord,
  sphereFeatureParametersSchema,
  torusFeatureParametersSchema,
} from "@vibeshape/domain"
import type { HistoryItemRef } from "@vibeshape/domain/document-node"
import { useTranslations } from "@vibeshape/i18n"
import type { SolvedSketchWire } from "@vibeshape/protocol"
import { Button } from "@vibeshape/ui/components/button"
import { Eye, EyeOff } from "@vibeshape/ui/components/icons"
import { cn } from "@vibeshape/ui/lib/cn"
import type {
  ViewerOriginPlane,
  ViewerOriginPlaneVisibility,
} from "@vibeshape/viewer/origin-planes"
import {
  type ViewerSelection,
  type ViewerSketchProfileSelectionIntent,
  type ViewerSketchReferenceCandidate,
  viewerSketchProfileKey,
} from "@vibeshape/viewer/three-viewport"
import {
  type ComponentProps,
  type ReactNode,
  useCallback,
  useEffect,
  useMemo,
  useState,
  useSyncExternalStore,
} from "react"
import { automationDraftViewportPreview } from "../automation/automation-draft-viewport"
import { automationReviews } from "../automation/automation-review-controller"
import { AutomationReviewPanel } from "../automation/automation-review-panel"
import { editorCommandIds, type ResolvedEditorCommand } from "../commands/editor-command"
import {
  commitAuthoredMetadata,
  type DocumentControllerState,
  getProjectRuntime,
  moveHistoryItem,
  removeFeature,
  removeSketch,
  resolveDocumentFeatureParameters,
  setFeatureSuppressed,
  solveActiveSketch,
  updateFeature,
  updateSketch,
} from "../document/document-controller"
import type { SketchCameraMode } from "../editor-session/editor-session-store"
import type {
  PartVisibilityControl,
  PartVisibilityOverrides,
} from "../editor-session/part-visibility"
import { sketchOperationActive } from "../editor-session/sketch-operation"
import { useEdgeTreatmentPicking } from "../features/edge-treatment/use-edge-treatment-picking"
import type { ExtrusionDistanceRequest } from "../features/extrusion/extrusion-distance-manipulator"
import {
  createExtrusionManipulator,
  type ExtrusionManipulator,
  extrusionProfileCentroid,
} from "../features/extrusion/extrusion-manipulator"
import { useHolePointPicking } from "../features/hole/use-hole-point-picking"
import type { ModelBodySelection } from "../features/part-design/model-bodies"
import type { ModelEdgeSelection } from "../features/part-design/model-edge-selection"
import {
  type ActivePartDesignTool,
  activeFeatureId,
  isExtrusionPartDesignTool,
  isPrimitivePartDesignTool,
  isRevolvePartDesignTool,
} from "../features/part-design/part-design-tool"
import type {
  PrimitivePlacement,
  PrimitivePlacementRequest,
} from "../features/part-design/primitive-placement"
import {
  ineligibleProfileSketchIds,
  isProfileFeatureTool,
  nextProfileFeatureSelection,
  profileFeatureToolKey,
  profileSelectorsEqual,
  profilesForFeatureTool,
  revolveAxisAfterProfileSelection,
} from "../features/part-design/profile-feature-selection"
import { usePatternPathPicking } from "../features/pattern/use-pattern-path-picking"
import type { PlacementManipulator } from "../features/placement/placement-manipulator"
import { useFeaturePreview } from "../features/preview/use-feature-preview"
import type { RevolveAngleRequest } from "../features/revolve/revolve-angle-manipulator"
import {
  type RevolveAxisCandidate,
  revolveModelEdgeAxisCandidates,
  revolveSketchLineAxisCandidates,
} from "../features/revolve/revolve-axis-candidates"
import { useShellFacePicking } from "../features/shell/use-shell-face-picking"
import {
  applyExternalModelCandidateSelection,
  applyExternalModelIntersection,
  applyExternalModelPierceCandidate,
  availableExternalModelGeometryCandidates,
  availableExternalModelPierceCandidates,
  type ExternalModelGeometryCandidate,
  type ExternalModelGeometryRecord,
  type ExternalModelLineCandidate,
  externalModelCurveLabelKind,
  planarFaceCanIntersectSketch,
  projectExternalModelGeometryCandidates,
  repairExternalModelGeometryCandidates,
} from "../features/sketch/external-model-geometry"
import {
  applyExternalSketchCandidateSelection,
  applyExternalSketchPierceCandidate,
  availableExternalSketchGeometryCandidates,
  availableExternalSketchPierceCandidates,
  type ExternalSketchContextGeometry,
  type ExternalSketchGeometryCandidate,
  type ExternalSketchPierceCandidate,
  earlierSketchesForDraft,
  externalSketchContextGeometry,
  externalSketchPierceCandidates,
} from "../features/sketch/external-sketch-points"
import {
  mergeSketchEditVisibility,
  type SketchEditContextVisibility,
  sketchEditContextVisibility,
} from "../features/sketch/sketch-edit-context"
import {
  SketchProjectionProvider,
  useSketchProjectionStoreApi,
} from "../features/sketch/sketch-projection-store"
import { selectedPlanarFaceReferenceFromController } from "../features/sketch/sketch-support"
import type {
  ActiveSketchTool,
  SketchDraftChangeMode,
  SketchEditorTool,
} from "../features/sketch/sketch-tool"
import { SketchViewport } from "../features/sketch/sketch-viewport"
import type { SplitManipulator } from "../features/split/split-manipulator"
import { SurfaceTexturePreviewProvider } from "../features/surface-texture/surface-texture-preview-context"
import { VariablesDialog } from "../features/variables/variables-dialog"
import { currentAuthoredParts, selectedAuthoredBody } from "./authored-tree-state"
import {
  GeometryViewport,
  type GeometryViewportSketchContext,
  viewerMeshes,
  viewerSketchDisplay,
} from "./geometry-viewport"
import { historyFeatureMeshes } from "./history-feature-meshes"
import { historyInsertionContext } from "./history-insertion-context"
import type { HistoryRevealRequest } from "./history-reveal-request"
import type { ModelEdgeViewportSelection as ViewportEdgeSelection } from "./model-edge-viewport"
import { ModelTree } from "./model-tree"
import type { ModelTreeSelection } from "./model-tree-selection"
import { ReferencePickProvider, useReferencePicking } from "./reference-pick-context"
import { TaskPanel } from "./task-panel"
import { useModelEdgeSelection } from "./use-model-edge-selection"
import { useViewerPreferences } from "./viewer-preferences"
import { SAFE_VIEWPORT_CENTER } from "./viewport-chrome-styles"
import { ViewportContextMenu } from "./viewport-context-menu"
import type { EditorWorkspaceName } from "./workspace"
import { WorkspacePanels } from "./workspace-panels"
import { WorkspaceTaskPanel } from "./workspace-task-context"

const EMPTY_GEOMETRY = [] as const
type RevolveAxis = ReturnType<typeof revolveFeatureParametersSchema.parse>["axis"]
type RevolveSelectionPurpose = "axis" | "profile"

function committedGeometry(controller: DocumentControllerState) {
  const rebuild = controller.report?.rebuild
  return rebuild?.ok ? rebuild.response.geometry : EMPTY_GEOMETRY
}

const PREVIEWED_FEATURE_TOOL_KINDS: ReadonlySet<ActivePartDesignTool["kind"]> = new Set([
  "create-subtract",
  "edit-subtract",
  "create-compound",
  "edit-compound",
  "create-union",
  "edit-union",
  "create-placement",
  "edit-placement",
  "create-mirror",
  "edit-mirror",
  "create-shell",
  "edit-shell",
  "create-draft",
  "edit-draft",
  "create-thicken",
  "edit-thicken",
  "create-scale",
  "edit-scale",
  "create-press-pull",
  "edit-press-pull",
  "create-split",
  "edit-split",
  "create-pattern",
  "edit-pattern",
  "create-connect-mounts",
  "edit-connect-mounts",
  "create-coil",
  "edit-coil",
  "create-fdm",
  "edit-fdm",
  "create-thread",
  "edit-thread",
  "create-loft",
  "edit-loft",
  "create-sweep",
  "edit-sweep",
  "create-hole",
  "edit-hole",
  "create-fillet",
  "edit-fillet",
  "create-chamfer",
  "edit-chamfer",
  "create-extrusion",
  "edit-extrusion",
  "create-datum-plane",
  "edit-datum-plane",
  "create-datum-point",
  "edit-datum-point",
  "create-revolve",
  "edit-revolve",
  "create-box",
  "edit-box",
  "create-cylinder",
  "edit-cylinder",
  "create-sphere",
  "edit-sphere",
  "create-cone",
  "create-pyramid",
  "edit-cone",
  "edit-pyramid",
  "create-torus",
  "edit-torus",
])

function isPreviewedFeatureToolActive(activeTool: ActivePartDesignTool | null) {
  return activeTool ? PREVIEWED_FEATURE_TOOL_KINDS.has(activeTool.kind) : false
}

function featurePreviewCandidate(
  activeTool: ActivePartDesignTool | null,
  candidate: FeatureRecord | null,
) {
  return isPreviewedFeatureToolActive(activeTool) ? candidate : null
}

type PrimitiveManipulator = Readonly<{
  featureId: FeatureId
  position: PrimitivePlacement
}>

type RevolveManipulator = Readonly<{
  angle: number
  axisDirection: PrimitivePlacement
  axisOrigin: PrimitivePlacement
  featureId: FeatureId
  rotationOrigin: PrimitivePlacement
}>

type RevolveAxisLine = Readonly<{
  direction: PrimitivePlacement
  origin: PrimitivePlacement
}>

function normalizedAxisLine(
  start: PrimitivePlacement,
  end: PrimitivePlacement,
): RevolveAxisLine | null {
  const direction: PrimitivePlacement = [end[0] - start[0], end[1] - start[1], end[2] - start[2]]
  const length = Math.hypot(...direction)
  return Number.isFinite(length) && length > 1e-9
    ? {
        direction: [direction[0] / length, direction[1] / length, direction[2] / length],
        origin: start,
      }
    : null
}

function revolveManipulatorAxis(
  axis: RevolveAxis,
  sketch: SketchDisplayRecord,
  candidates: readonly RevolveAxisCandidate[],
): RevolveAxisLine | null {
  if (axis.kind === "origin-axis") {
    return {
      direction: axis.axis === "x" ? sketch.frame.xAxis : sketch.frame.yAxis,
      origin: sketch.frame.origin,
    }
  }
  const candidate = candidates.find(({ axis: candidateAxis }) =>
    revolveAxisIntentsMatch(candidateAxis, axis),
  )
  return candidate ? normalizedAxisLine(candidate.start, candidate.end) : null
}

function profileRotationFrame(
  sketch: SketchDisplayRecord,
  profile: SketchProfileSelector,
  axis: RevolveAxisLine,
) {
  const displayProfile = sketch.profiles.find((candidate) =>
    profileSelectorsEqual(candidate.selector, profile),
  )
  if (!displayProfile) return null
  let best: Readonly<{
    axisOrigin: PrimitivePlacement
    distance: number
    rotationOrigin: PrimitivePlacement
  }> | null = null
  for (const segment of displayProfile.outerLoop.segments) {
    for (const [x, y] of segment.samples) {
      const point: PrimitivePlacement = [
        sketch.frame.origin[0] + sketch.frame.xAxis[0] * x + sketch.frame.yAxis[0] * y,
        sketch.frame.origin[1] + sketch.frame.xAxis[1] * x + sketch.frame.yAxis[1] * y,
        sketch.frame.origin[2] + sketch.frame.xAxis[2] * x + sketch.frame.yAxis[2] * y,
      ]
      const relative: PrimitivePlacement = [
        point[0] - axis.origin[0],
        point[1] - axis.origin[1],
        point[2] - axis.origin[2],
      ]
      const along =
        relative[0] * axis.direction[0] +
        relative[1] * axis.direction[1] +
        relative[2] * axis.direction[2]
      const axisOrigin: PrimitivePlacement = [
        axis.origin[0] + axis.direction[0] * along,
        axis.origin[1] + axis.direction[1] * along,
        axis.origin[2] + axis.direction[2] * along,
      ]
      const distance = Math.hypot(
        point[0] - axisOrigin[0],
        point[1] - axisOrigin[1],
        point[2] - axisOrigin[2],
      )
      if (!Number.isFinite(distance) || distance <= (best?.distance ?? 1e-6)) continue
      best = { axisOrigin, distance, rotationOrigin: point }
    }
  }
  return best
}

function activeRevolveCandidate(
  activeTool: ActivePartDesignTool | null,
  candidate: FeatureRecord | null,
  readOnly: boolean,
) {
  return !readOnly && candidate && isRevolvePartDesignTool(activeTool) ? candidate : null
}

function revolveManipulatorGeometry(
  candidate: FeatureRecord,
  axisCandidates: readonly RevolveAxisCandidate[],
  sketches: readonly SketchDisplayRecord[],
) {
  const parameters = readRevolveFeatureParameters(candidate)
  if (!parameters) return null
  const sketch = sketches.find(({ sketchId }) => sketchId === parameters.profile.sketchId)
  if (!sketch) return null
  const axis = revolveManipulatorAxis(parameters.axis, sketch, axisCandidates)
  const frame = axis ? profileRotationFrame(sketch, parameters.profile, axis) : null
  return axis && frame ? { axis, frame, parameters } : null
}

function requestedRevolveAngle(
  candidate: FeatureRecord,
  parameterAngle: number,
  angleRequest: RevolveAngleRequest | null,
) {
  const angle = angleRequest?.featureId === candidate.id ? angleRequest.angle : parameterAngle
  return Number.isFinite(angle) && angle > 0 && angle <= Math.PI * 2 ? angle : null
}

function revolveManipulator(
  activeTool: ActivePartDesignTool | null,
  candidate: FeatureRecord | null,
  angleRequest: RevolveAngleRequest | null,
  axisCandidates: readonly RevolveAxisCandidate[],
  sketches: readonly SketchDisplayRecord[],
  readOnly: boolean,
): RevolveManipulator | null {
  const activeCandidate = activeRevolveCandidate(activeTool, candidate, readOnly)
  if (!activeCandidate) return null
  const geometry = revolveManipulatorGeometry(activeCandidate, axisCandidates, sketches)
  if (!geometry) return null
  const angle = requestedRevolveAngle(
    activeCandidate,
    geometry.parameters.angle.value,
    angleRequest,
  )
  if (angle === null) return null
  return {
    angle,
    axisDirection: geometry.axis.direction,
    axisOrigin: geometry.frame.axisOrigin,
    featureId: activeCandidate.id,
    rotationOrigin: geometry.frame.rotationOrigin,
  }
}

function extrusionManipulatorParameters(
  activeTool: ActivePartDesignTool | null,
  candidate: FeatureRecord | null,
  readOnly: boolean,
) {
  if (readOnly || !candidate || !isExtrusionPartDesignTool(activeTool)) return null
  return readExtrusionFeatureParameters(candidate)
}

function useExtrusionManipulator(
  activeTool: ActivePartDesignTool | null,
  candidate: FeatureRecord | null,
  distanceRequest: ExtrusionDistanceRequest | null,
  sketches: readonly SketchDisplayRecord[],
  readOnly: boolean,
): ExtrusionManipulator | null {
  const parameters = extrusionManipulatorParameters(activeTool, candidate, readOnly)
  const sketch = parameters
    ? sketches.find(({ sketchId }) => sketchId === parameters.profile.sketchId)
    : undefined
  const profileKey = parameters ? viewerSketchProfileKey(parameters.profile) : null
  // Immutable display identity keeps depth-only edits out of profile tessellation.
  const centroid = useMemo(
    () => (sketch ? extrusionProfileCentroid(viewerSketchDisplay(sketch), profileKey) : null),
    [sketch, profileKey],
  )
  if (!parameters || !candidate) return null
  return createExtrusionManipulator(
    candidate.id,
    parameters,
    centroid,
    sketch?.frame,
    distanceRequest,
  )
}

function primitiveManipulator(
  activeTool: ActivePartDesignTool | null,
  candidate: FeatureRecord | null,
  placementRequest: PrimitivePlacementRequest | null,
  readOnly: boolean,
): PrimitiveManipulator | null {
  if (!isPrimitivePartDesignTool(activeTool) || !candidate || readOnly) return null
  const coneSchema = coneFeatureParametersV2Schema.or(coneFeatureParametersSchema)
  const schemas = {
    "create-box": boxFeatureParametersSchema,
    "edit-box": boxFeatureParametersSchema,
    "create-cylinder": cylinderFeatureParametersSchema,
    "edit-cylinder": cylinderFeatureParametersSchema,
    "create-sphere": sphereFeatureParametersSchema,
    "edit-sphere": sphereFeatureParametersSchema,
    "create-cone": coneSchema,
    "create-pyramid": pyramidFeatureParametersSchema,
    "edit-cone": coneSchema,
    "edit-pyramid": pyramidFeatureParametersSchema,
    "create-torus": torusFeatureParametersSchema,
    "edit-torus": torusFeatureParametersSchema,
  } as const
  const schema = schemas[activeTool.kind]
  const parameters = schema.safeParse(candidate.parameters)
  if (!parameters.success) return null
  const { origin } = parameters.data
  return {
    featureId: candidate.id,
    position:
      placementRequest?.featureId === candidate.id
        ? placementRequest.position
        : [origin.x.value, origin.y.value, origin.z.value],
  }
}

function primitiveTranslationGizmoProps(
  manipulator: PrimitiveManipulator | null,
  onPositionChange: (featureId: FeatureId, position: PrimitivePlacement) => void,
) {
  if (!manipulator) return {}
  return {
    translationGizmo: {
      ...manipulator,
      onPositionChange: (position: PrimitivePlacement) =>
        onPositionChange(manipulator.featureId, position),
    },
  }
}

function extrusionAxialGizmoProps(
  manipulator: ExtrusionManipulator | null,
  onDistanceChange: (featureId: FeatureId, distance: number, side?: "first" | "second") => void,
) {
  if (!manipulator) return {}
  return {
    axialGizmo: {
      direction: manipulator.direction,
      distance: manipulator.distance,
      featureId: manipulator.featureId,
      onDistanceChange: (distance: number) =>
        onDistanceChange(manipulator.featureId, distance * manipulator.distanceScale),
      origin: manipulator.origin,
      ...(manipulator.secondDistance !== null
        ? {
            opposite: {
              distance: manipulator.secondDistance,
              onDistanceChange: (distance: number) =>
                onDistanceChange(manipulator.featureId, distance, "second"),
            },
          }
        : {}),
    },
  }
}

function revolveAngularGizmoProps(
  manipulator: RevolveManipulator | null,
  onAngleChange: (featureId: FeatureId, angle: number) => void,
) {
  if (!manipulator) return {}
  return {
    angularGizmo: {
      ...manipulator,
      maxAngle: Math.PI * 2,
      minAngle: Math.PI / 180,
      onAngleChange: (angle: number) => onAngleChange(manipulator.featureId, angle),
    },
  }
}

type WorkspaceContentProps = Readonly<{
  emptyModelCommands?: readonly ResolvedEditorCommand[] | undefined
  viewControls?: ReactNode
  actions: Readonly<{
    onBodySelectionChange?: (body: ModelBodySelection | null) => void
    onBodyPreselectionChange?: (body: ModelBodySelection | null) => void
    onSelectionChange: (selection: ViewerSelection | null) => void
    onSavedSketchProfileSelect: (
      profile: SketchProfileSelector | null,
      profiles: readonly SketchProfileSelector[],
      intent: ViewerSketchProfileSelectionIntent,
    ) => boolean
    onExtrusionDistanceChange: (
      featureId: FeatureId,
      distance: number,
      side?: "first" | "second",
    ) => void
    onRevolveAngleChange: (featureId: FeatureId, angle: number) => void
    onRevolveAxisChange: (axis: RevolveAxis) => void
    onPrimitivePlacementChange: (featureId: FeatureId, position: PrimitivePlacement) => void
    onSketchDraftChange: (sketch: SketchRecord, mode?: SketchDraftChangeMode) => void
    onSketchEditorToolChange: (tool: SketchEditorTool) => void
    onSketchFailedConstraintsChange: (constraintIds: readonly SketchConstraintId[]) => void
    onSketchPlaneSelect: (plane: SketchRecord["plane"]) => void
    onOriginPlaneSelect: (plane: ViewerOriginPlane | null) => void
    onSketchProfileSelect: (profile: SketchProfileSelector) => void
    onSketchProfilesChange: (profiles: readonly SketchProfileSelector[]) => void
    onSketchReferenceDimensionLabelsChange: (labels: Readonly<Record<string, string>>) => void
    onSketchRedo: () => void
    onSketchConstraintSelectionChange: (constraintId: SketchConstraintId | null) => void
    onSketchSelectionChange: (entityIds: readonly SketchEntityId[]) => void
    onSketchFinalContextChange: (visible: boolean) => void
    onSketchOrbitStart?: (() => void) | undefined
    onSketchUndo: () => void
  }>
  controller: DocumentControllerState
  model: Readonly<{
    extrusionManipulator: ExtrusionManipulator | null
    axialGizmoPending: boolean
    featurePreview: ReturnType<typeof useFeaturePreview>
    primitiveManipulator: PrimitiveManipulator | null
    revolveManipulator: RevolveManipulator | null
    placementManipulator: PlacementManipulator | null
    splitManipulator: SplitManipulator | null
    hiddenFeatureIds: readonly FeatureId[]
    partVisibilityOverrides?: PartVisibilityOverrides | undefined
    hiddenSketchIds: readonly SketchId[]
    ineligibleProfileSketchIds: readonly SketchId[]
    historyProfilePreview: SketchProfileSelector | null
    idleOriginPlaneSelectionAvailable: boolean
    originPlaneVisibility: ViewerOriginPlaneVisibility
    preselectedSketchId?: SketchId | null | undefined
    preselectedSketchIds?: readonly SketchId[] | undefined
    preselectedBody?: ModelBodySelection | null
    selectedBody?: ModelBodySelection | null
    selectedSketchIds?: readonly string[] | undefined
    selectedBodies?: readonly ModelBodySelection[] | undefined
    preselectedBodies?: readonly ModelBodySelection[] | undefined
    preselectedFeatureId: FeatureId | null
    selectedOriginPlane: ViewerOriginPlane | null
    selectedFeatureId: FeatureId | null
    selection: ViewerSelection | null
    revolveAxisCandidates: readonly RevolveAxisCandidate[]
    revolveAxisSelectionActive: boolean
    savedProfilePickerActive: boolean
    featureSelectionContext: GeometryViewportSketchContext | undefined
    edgeSelection: ViewportEdgeSelection | undefined
  }>
  sketch: Readonly<{
    activeTool: ActiveSketchTool | null
    cameraMode: SketchCameraMode
    construction: boolean
    draft: SketchRecord | null
    editorTool: SketchEditorTool
    repairReferenceId: SketchExternalReferenceId | null
    selectedConstraintId: SketchConstraintId | null
    selectedEntityIds: readonly SketchEntityId[]
    selectedProfile: SketchProfileSelector | null
    selectedProfiles: readonly SketchProfileSelector[]
    selectedSketch: SketchRecord | null
    showFinalContext: boolean
  }>
  workspace: EditorWorkspaceName
}>

function SketchWorkspaceContent({
  actions,
  controller,
  model,
  onDisplayChange,
  sketch,
  supportFeatures,
  externalContextGeometry,
  externalModelCandidates,
  externalPointCandidates,
  pierceCandidates,
  modelPierceCandidateCount,
  frame,
}: Pick<WorkspaceContentProps, "actions" | "controller" | "model" | "sketch"> & {
  externalModelCandidates: readonly ExternalModelGeometryCandidate[]
  externalPointCandidates: readonly ExternalSketchGeometryCandidate[]
  pierceCandidates: readonly ExternalSketchPierceCandidate[]
  modelPierceCandidateCount: number
  externalContextGeometry: readonly ExternalSketchContextGeometry[]
  onDisplayChange: (display: SketchDisplayRecord | null) => void
  supportFeatures: readonly FeatureRecord[]
  frame: ReturnType<typeof resolvedWorkspaceSketchFrame>
}) {
  return (
    <SketchViewport
      state={{
        construction: sketch.construction,
        controller,
        draft: sketch.draft,
        editorTool: sketch.editorTool,
        externalContextGeometry,
        externalModelCandidates,
        externalPointCandidates,
        pierceCandidateCount: pierceCandidates.length + modelPierceCandidateCount,
        originPlaneVisibility: model.originPlaneVisibility,
        repairReferenceId: sketch.repairReferenceId,
        selectedConstraintId: sketch.selectedConstraintId,
        selectedEntityIds: sketch.selectedEntityIds,
        selectedProfile: sketch.selectedProfile,
        sketch: sketch.selectedSketch,
        supportFeatures,
        projectionFrame: frame,
      }}
      actions={{
        onDisplayChange,
        onDraftChange: actions.onSketchDraftChange,
        onEditorToolChange: actions.onSketchEditorToolChange,
        onFailedConstraintsChange: actions.onSketchFailedConstraintsChange,
        onProfileSelect: actions.onSketchProfileSelect,
        onProfilesChange: actions.onSketchProfilesChange,
        onReferenceDimensionLabelsChange: actions.onSketchReferenceDimensionLabelsChange,
        onRedo: actions.onSketchRedo,
        onConstraintSelectionChange: actions.onSketchConstraintSelectionChange,
        onSelectionChange: actions.onSketchSelectionChange,
        onUndo: actions.onSketchUndo,
      }}
      interactive={sketch.cameraMode === "normal" || spatialOrbitSketchEditing(sketch)}
      spatial={spatialOrbitSketchEditing(sketch)}
      overlay
    />
  )
}

function idleOriginPlaneSelection(
  model: WorkspaceContentProps["model"],
  sketch: WorkspaceContentProps["sketch"],
  actions: WorkspaceContentProps["actions"],
) {
  if (sketch.activeTool || !model.idleOriginPlaneSelectionAvailable) return undefined
  return {
    selectedPlane: model.selectedOriginPlane,
    onSelect: actions.onOriginPlaneSelect,
  }
}

function workspaceBodySelectionProps(
  model: WorkspaceContentProps["model"],
  actions: WorkspaceContentProps["actions"],
) {
  return {
    preselectedSketchId: model.preselectedSketchId,
    preselectedSketchIds: model.preselectedSketchIds,
    selectedSketchIds: model.selectedSketchIds,
    preselectedBody: model.preselectedBody ?? null,
    selectedBody: model.selectedBody ?? null,
    selectedBodies: model.selectedBodies,
    preselectedBodies: model.preselectedBodies,
    ...(actions.onBodySelectionChange
      ? { onBodySelectionChange: actions.onBodySelectionChange }
      : {}),
    ...(actions.onBodyPreselectionChange
      ? { onBodyPreselectionChange: actions.onBodyPreselectionChange }
      : {}),
  }
}

function modelingSketchContextProps(
  actions: WorkspaceContentProps["actions"],
  sketch: WorkspaceContentProps["sketch"],
  activeSketchDisplay: SketchDisplayRecord | null | undefined,
  sketchContext: GeometryViewportSketchContext | undefined,
): Pick<
  ComponentProps<typeof GeometryViewport>,
  "activeSketchDisplay" | "sketchContext" | "originPlaneSelection"
> {
  return {
    ...(activeSketchDisplay
      ? { activeSketchDisplay: viewerSketchDisplay(activeSketchDisplay, sketch.draft) }
      : {}),
    ...(sketchContext ? { sketchContext } : {}),
    ...(sketch.activeTool?.kind === "select-sketch-plane" && sketch.draft
      ? {
          originPlaneSelection: {
            mode: sketch.activeTool.returnTo ? "replace" : "create",
            selectedPlane: sketch.draft.support ? null : sketch.draft.plane,
            onSelect: actions.onSketchPlaneSelect,
          },
        }
      : {}),
  }
}

function modelingFeatureInteractionProps(
  { actions, model, sketch }: Pick<WorkspaceContentProps, "actions" | "model" | "sketch">,
  referencePicking: boolean,
): Pick<
  ComponentProps<typeof GeometryViewport>,
  | "featurePreview"
  | "axialGizmo"
  | "angularGizmo"
  | "translationGizmo"
  | "toolPlane"
  | "axialGizmoPending"
  | "sketchProfilePreview"
  | "idleOriginPlaneSelection"
  | "sketchProfileSelection"
> {
  if (referencePicking) return { axialGizmoPending: false }
  return {
    featurePreview: model.featurePreview,
    ...extrusionAxialGizmoProps(model.extrusionManipulator, actions.onExtrusionDistanceChange),
    ...revolveAngularGizmoProps(model.revolveManipulator, actions.onRevolveAngleChange),
    ...primitiveTranslationGizmoProps(
      model.primitiveManipulator,
      actions.onPrimitivePlacementChange,
    ),
    ...(model.placementManipulator ?? {}),
    ...(model.splitManipulator ?? {}),
    axialGizmoPending: model.axialGizmoPending,
    sketchProfilePreview: model.historyProfilePreview,
    idleOriginPlaneSelection: idleOriginPlaneSelection(model, sketch, actions),
    sketchProfileSelection: {
      excludedSketchIds: model.ineligibleProfileSketchIds,
      keyboardPickerActive: model.savedProfilePickerActive,
      selectedProfiles: sketch.activeTool ? [] : sketch.selectedProfiles,
      onSelect: actions.onSavedSketchProfileSelect,
    },
  }
}

function ModelingWorkspaceContent({
  emptyModelCommands,
  viewControls,
  actions,
  controller,
  externalContextGeometry,
  model,
  sketch,
  sketchContext,
  activeSketchDisplay,
  editVisibility,
}: Pick<
  WorkspaceContentProps,
  "actions" | "controller" | "emptyModelCommands" | "model" | "sketch" | "viewControls"
> & {
  activeSketchDisplay?: SketchDisplayRecord | null
  editVisibility: Readonly<{
    featureIds: readonly FeatureId[]
    sketchIds: readonly SketchId[]
  }>
  externalContextGeometry: readonly ExternalSketchContextGeometry[]
  sketchContext?: GeometryViewportSketchContext | undefined
}) {
  const printPreferences = useViewerPreferences((state) => state)
  const referencePicking = sketchContext?.faceIntersectionSelection?.selectionMeshes !== undefined
  const projectedSketchIds = useMemo(
    () =>
      sketch.cameraMode === "normal"
        ? [...new Set(externalContextGeometry.map(({ sourceSketchId }) => sourceSketchId))]
        : [],
    [externalContextGeometry, sketch.cameraMode],
  )
  const hiddenSketchIds = useMemo(
    () =>
      mergeSketchEditVisibility(
        {
          featureIds: [],
          sketchIds: [...model.hiddenSketchIds, ...projectedSketchIds],
        },
        editVisibility,
      ).sketchIds,
    [editVisibility, model.hiddenSketchIds, projectedSketchIds],
  )
  return (
    <GeometryViewport
      emptyModelCommands={emptyModelCommands}
      viewControls={viewControls}
      controller={controller}
      printerProfile={printPreferences.printerProfile}
      printBedVisible={printPreferences.printBedVisible}
      groundGridVisible={printPreferences.groundGridVisible}
      {...modelingFeatureInteractionProps({ actions, model, sketch }, referencePicking)}
      contextualHiddenFeatureIds={editVisibility.featureIds}
      hiddenFeatureIds={model.hiddenFeatureIds}
      partVisibilityOverrides={model.partVisibilityOverrides}
      hiddenSketchIds={hiddenSketchIds}
      originPlaneVisibility={{
        visibility: model.originPlaneVisibility,
      }}
      preselectedFeatureId={model.preselectedFeatureId}
      {...workspaceBodySelectionProps(model, actions)}
      selectedFeatureId={model.selectedFeatureId}
      selection={model.selection}
      edgeSelection={model.edgeSelection}
      onSelectionChange={actions.onSelectionChange}
      {...modelingSketchContextProps(actions, sketch, activeSketchDisplay, sketchContext)}
    />
  )
}

export function ModelingSketchViewportStack({
  modeling,
  sketch,
  sketchActive,
  status,
}: Readonly<{
  modeling: ReactNode
  sketch: ReactNode
  sketchActive: boolean
  status?: ReactNode
}>) {
  return (
    <div
      className="relative grid min-h-0 min-w-0"
      data-sketch-shortcut-surface={sketchActive ? "" : undefined}
    >
      {modeling}
      {sketchActive ? sketch : null}
      {sketchActive ? status : null}
    </div>
  )
}

export function activeSketchDisplayForCamera(
  display: SketchDisplayRecord | null,
  cameraMode: SketchCameraMode,
  analyticalOrbitOverlayOwnsSketch = false,
) {
  return cameraMode !== "normal" && !analyticalOrbitOverlayOwnsSketch ? display : null
}

function spatialOrbitSketchEditing(sketch: WorkspaceContentProps["sketch"]) {
  return (
    sketch.cameraMode === "orbit" &&
    sketch.editorTool !== "use" &&
    sketch.editorTool !== "pierce" &&
    sketch.editorTool !== "intersection"
  )
}

function useExternalSketchSolutions(
  snapshot: DocumentSnapshot | undefined,
  draftId: SketchId | undefined,
  hiddenSketchIds: readonly SketchId[],
) {
  const [solutions, setSolutions] = useState<ReadonlyMap<SketchId, SolvedSketchWire>>(new Map())
  useEffect(() => {
    if (!snapshot || !draftId) {
      setSolutions(new Map())
      return
    }
    const hidden = new Set(hiddenSketchIds)
    const sources = earlierSketchesForDraft(snapshot, draftId).filter(({ id }) => !hidden.has(id))
    let active = true
    void Promise.all(
      sources.map(async (source) => {
        const result = await solveActiveSketch(snapshot.revision, source.id)
        return result.ok ? ([source.id, result.response.solution] as const) : null
      }),
    ).then((entries) => {
      if (!active) return
      setSolutions(
        new Map(entries.filter((entry): entry is NonNullable<typeof entry> => entry !== null)),
      )
    })
    return () => {
      active = false
    }
  }, [draftId, hiddenSketchIds, snapshot])
  return solutions
}

function resolvedWorkspaceSketchFrame(
  snapshot: DocumentSnapshot | undefined,
  draft: SketchRecord | null,
  supportFeatures: readonly FeatureRecord[],
  geometry: readonly SupportFrameGeometryRecord[],
) {
  return snapshot && draft
    ? sketchFrame(draft, snapshot, supportFeatures, new Set(), geometry)
    : null
}

function resolvedWorkspaceFeatures(snapshot: DocumentSnapshot | undefined) {
  return snapshot ? resolveDocumentFeatureParameters(snapshot) : EMPTY_GEOMETRY
}

function workspaceEditVisibility(
  snapshot: DocumentSnapshot | undefined,
  activeSketchId: SketchId | undefined,
  sketchActive: boolean,
) {
  return sketchActive && snapshot && activeSketchId
    ? sketchEditContextVisibility(snapshot, activeSketchId)
    : { featureIds: [], sketchIds: [] }
}

function workspaceDisplayVisibility(
  rollbackVisibility: Readonly<{
    featureIds: readonly FeatureId[]
    sketchIds: readonly SketchId[]
  }>,
  activeSketchId: SketchId | undefined,
  showFinalContext: boolean,
) {
  if (!showFinalContext || !activeSketchId) return rollbackVisibility
  return { featureIds: [], sketchIds: [activeSketchId] }
}

function shouldOfferSketchFinalContext({
  finalModelAvailable,
  rollbackFeatureCount,
  rollbackModelCount,
  showFinalContext,
}: Readonly<{
  finalModelAvailable: boolean
  rollbackFeatureCount: number
  rollbackModelCount: number
  showFinalContext: boolean
}>) {
  return (
    !showFinalContext && finalModelAvailable && rollbackFeatureCount > 0 && rollbackModelCount === 0
  )
}

function useWorkspaceExternalGeometry(
  snapshot: DocumentSnapshot | undefined,
  draft: SketchRecord | null,
  hiddenSketchIds: readonly SketchId[],
  supportFeatures: readonly FeatureRecord[],
  solutions: ReadonlyMap<SketchId, SolvedSketchWire>,
  geometry: readonly SupportFrameGeometryRecord[],
) {
  const t = useTranslations("app.shell.viewport")
  return useMemo(() => {
    if (!snapshot || !draft) return []
    const hidden = new Set(hiddenSketchIds)
    return externalSketchContextGeometry(
      snapshot,
      draft,
      {
        curve: (sketch, kind, ordinal) =>
          t("externalCurveContext", {
            kind: kind === "elliptical-arc" ? "ellipticalArc" : kind,
            ordinal,
            sketch,
          }),
        line: (sketch, ordinal) => t("externalLineCandidate", { sketch, ordinal }),
        point: (sketch, ordinal) => t("externalPointCandidate", { sketch, ordinal }),
      },
      supportFeatures,
      solutions,
      geometry,
    ).filter(({ sourceSketchId }) => !hidden.has(sourceSketchId))
  }, [draft, geometry, hiddenSketchIds, snapshot, solutions, supportFeatures, t])
}

function useWorkspacePierceCandidates(
  snapshot: DocumentSnapshot | undefined,
  draft: SketchRecord | null,
  hiddenSketchIds: readonly SketchId[],
  supportFeatures: readonly FeatureRecord[],
  solutions: ReadonlyMap<SketchId, SolvedSketchWire>,
  geometry: readonly SupportFrameGeometryRecord[],
) {
  const t = useTranslations("app.shell.viewport")
  return useMemo(() => {
    if (!snapshot || !draft) return []
    const hidden = new Set(hiddenSketchIds)
    return externalSketchPierceCandidates(
      snapshot,
      draft,
      {
        curve: (sketch, kind, ordinal) =>
          t("externalCurveContext", {
            kind: kind === "elliptical-arc" ? "ellipticalArc" : kind,
            ordinal,
            sketch,
          }),
        line: (sketch, ordinal) => t("externalLineCandidate", { sketch, ordinal }),
        point: (sketch, ordinal) => t("externalPointCandidate", { sketch, ordinal }),
      },
      supportFeatures,
      solutions,
      geometry,
    ).filter(({ sourceSketchId }) => !hidden.has(sourceSketchId))
  }, [draft, geometry, hiddenSketchIds, snapshot, solutions, supportFeatures, t])
}

function usableExternalGeometryCandidates(
  geometry: readonly ExternalSketchContextGeometry[],
): readonly ExternalSketchGeometryCandidate[] {
  return geometry.filter(
    (item): item is ExternalSketchGeometryCandidate =>
      item.kind !== "curve" || item.projectedType !== null,
  )
}

function sketchEditContextActive(
  workspace: EditorWorkspaceName,
  activeTool: ActiveSketchTool | null,
) {
  if (workspace === "sketch") return true
  return (
    activeTool?.kind === "select-sketch-plane" && activeTool.returnTo?.tool.kind === "edit-sketch"
  )
}

function viewerReferenceCandidate(
  candidate: ExternalSketchGeometryCandidate,
): ViewerSketchReferenceCandidate {
  if (candidate.kind === "line") {
    return {
      kind: "line",
      label: candidate.label,
      start: candidate.start.world,
      end: candidate.end.world,
      sourceLineId: candidate.sourceLineId,
      sourceSketchId: candidate.sourceSketchId,
    }
  }
  if (candidate.kind === "curve") {
    return {
      kind: "curve",
      label: candidate.label,
      points: candidate.points.map(({ world }) => world),
      sourceEntityId: candidate.sourceEntityId,
      sourceSketchId: candidate.sourceSketchId,
      sourceType: candidate.sourceType,
    }
  }
  return {
    kind: "point",
    label: candidate.label,
    position: candidate.world,
    sourcePointId: candidate.sourcePointId,
    sourceSketchId: candidate.sourceSketchId,
  }
}

function viewerModelReferenceCandidate(
  candidate: Exclude<ExternalModelGeometryCandidate, { kind: "model-spline" }>,
): ViewerSketchReferenceCandidate {
  if (candidate.kind === "model-line") {
    return {
      candidateId: candidate.candidateId,
      end: candidate.end.world,
      featureId: candidate.featureId,
      kind: "model-line",
      label: candidate.label,
      start: candidate.start.world,
    }
  }
  if (candidate.kind === "model-curve") {
    return {
      candidateId: candidate.candidateId,
      featureId: candidate.featureId,
      kind: "model-curve",
      label: candidate.label,
      points: candidate.points.map(({ world }) => world),
      sourceType: candidate.sourceType,
    }
  }
  return {
    candidateId: candidate.candidateId,
    featureId: candidate.featureId,
    kind: "model-point",
    label: candidate.label,
    position: candidate.position,
  }
}

function matchingExternalCandidate(
  candidates: readonly ExternalSketchGeometryCandidate[],
  hit: ViewerSketchReferenceCandidate,
) {
  if (hit.kind === "model-point" || hit.kind === "model-line" || hit.kind === "model-curve") {
    return undefined
  }
  return candidates.find((candidate) => {
    if (candidate.sourceSketchId !== hit.sourceSketchId || candidate.kind !== hit.kind) return false
    if (candidate.kind === "line") {
      return hit.kind === "line" && candidate.sourceLineId === hit.sourceLineId
    }
    if (candidate.kind === "curve") {
      return hit.kind === "curve" && candidate.sourceEntityId === hit.sourceEntityId
    }
    return hit.kind === "point" && candidate.sourcePointId === hit.sourcePointId
  })
}

function useWorkspaceSketchContext(
  active: boolean,
  frame: ReturnType<typeof resolvedWorkspaceSketchFrame>,
  mode: SketchCameraMode,
  editorTool: SketchEditorTool,
  useCandidates: readonly ViewerSketchReferenceCandidate[],
  onUseSelect: (candidate: ViewerSketchReferenceCandidate) => void,
  pierceCandidates: readonly ViewerSketchReferenceCandidate[],
  onPierceSelect: (candidate: ViewerSketchReferenceCandidate) => void,
  onIntersectionSelect: (selection: ViewerSelection) => void,
  projectionStore: ReturnType<typeof useSketchProjectionStoreApi>,
  onSketchOrbitStart: (() => void) | undefined,
) {
  return useMemo<GeometryViewportSketchContext | undefined>(() => {
    if (!active) return undefined
    // Navigation keeps the camera on the canvas and suspends sketch picking.
    if (mode === "navigate") return { frame, mode: "orbit" }
    if (mode === "navigate-held") return { frame, mode: "orbit", pointerOrbit: true }
    return {
      frame,
      mode,
      onOrientationNavigationStart: mode === "normal" ? onSketchOrbitStart : undefined,
      ...(projectionStore ? { projectionStore } : {}),
      ...(editorTool === "use"
        ? {
            referenceSelection: {
              candidates: useCandidates,
              onSelect: onUseSelect,
              purpose: "use",
            },
          }
        : {}),
      ...(editorTool === "pierce"
        ? {
            referenceSelection: {
              candidates: pierceCandidates,
              onSelect: onPierceSelect,
              purpose: "pierce",
            },
          }
        : {}),
      ...(editorTool === "intersection"
        ? { faceIntersectionSelection: { onSelect: onIntersectionSelect } }
        : {}),
    }
  }, [
    active,
    editorTool,
    frame,
    mode,
    onIntersectionSelect,
    onPierceSelect,
    onSketchOrbitStart,
    onUseSelect,
    pierceCandidates,
    projectionStore,
    useCandidates,
  ])
}

function useSelectModelIntersection(
  controller: DocumentControllerState,
  draft: SketchRecord | null,
  targetFrame: SupportFrame | null,
  onDraftChange: (draft: SketchRecord) => void,
  onEditorToolChange: (tool: SketchEditorTool) => void,
) {
  return useCallback(
    (selection: ViewerSelection) => {
      if (!draft || !targetFrame) return
      const reference = selectedPlanarFaceReferenceFromController(controller, selection)
      if (!reference || !planarFaceCanIntersectSketch(reference, targetFrame)) return
      onDraftChange(applyExternalModelIntersection(draft, reference))
      onEditorToolChange("select")
    },
    [controller, draft, onDraftChange, onEditorToolChange, targetFrame],
  )
}

function useSelectExternalGeometry(
  sketchCandidates: readonly ExternalSketchGeometryCandidate[],
  modelCandidates: readonly ExternalModelGeometryCandidate[],
  draft: SketchRecord | null,
  selectedEntityIds: readonly SketchEntityId[],
  onDraftChange: (draft: SketchRecord) => void,
  onEditorToolChange: (tool: SketchEditorTool) => void,
  repairReferenceId: SketchExternalReferenceId | null,
) {
  return useCallback(
    (hit: ViewerSketchReferenceCandidate) => {
      if (!draft) return
      const modelCandidate = modelCandidates.find(
        (candidate) =>
          candidate.kind === hit.kind &&
          (hit.kind === "model-point" || hit.kind === "model-line" || hit.kind === "model-curve") &&
          candidate.featureId === hit.featureId &&
          candidate.candidateId === hit.candidateId,
      )
      const sketchCandidate = matchingExternalCandidate(sketchCandidates, hit)
      const next = modelCandidate
        ? applyExternalModelCandidateSelection(
            draft,
            modelCandidate,
            selectedEntityIds,
            repairReferenceId,
          )
        : sketchCandidate
          ? applyExternalSketchCandidateSelection(
              draft,
              sketchCandidate,
              selectedEntityIds,
              repairReferenceId,
            )
          : draft
      if (next !== draft) {
        onDraftChange(next)
        if (repairReferenceId) onEditorToolChange("select")
      }
    },
    [
      draft,
      modelCandidates,
      onDraftChange,
      onEditorToolChange,
      repairReferenceId,
      selectedEntityIds,
      sketchCandidates,
    ],
  )
}

function selectedModelPierceDraft(
  modelCandidates: readonly ExternalModelGeometryCandidate[],
  modelGeometryRecords: readonly ExternalModelGeometryRecord[],
  draft: SketchRecord,
  hit: Extract<ViewerSketchReferenceCandidate, { kind: "model-line" }>,
  selectedEntityIds: readonly SketchEntityId[],
  repairReferenceId: SketchExternalReferenceId | null,
) {
  const candidate = modelCandidates.find(
    (value): value is Extract<ExternalModelGeometryCandidate, { kind: "model-line" }> =>
      value.kind === "model-line" &&
      value.candidateId === hit.candidateId &&
      value.featureId === hit.featureId,
  )
  if (!candidate?.piercePoint) return draft
  return repairReferenceId
    ? applyExternalModelCandidateSelection(draft, candidate, selectedEntityIds, repairReferenceId)
    : applyExternalModelPierceCandidate(draft, candidate, selectedEntityIds, modelGeometryRecords)
}

function selectedSketchPierceDraft(
  candidates: readonly ExternalSketchPierceCandidate[],
  draft: SketchRecord,
  hit: Extract<ViewerSketchReferenceCandidate, { kind: "line" }>,
  selectedEntityIds: readonly SketchEntityId[],
  repairReferenceId: SketchExternalReferenceId | null,
) {
  const candidate = candidates.find(
    (value) =>
      value.sourceSketchId === hit.sourceSketchId && value.sourceLineId === hit.sourceLineId,
  )
  if (!candidate) return draft
  return repairReferenceId
    ? applyExternalSketchCandidateSelection(draft, candidate, selectedEntityIds, repairReferenceId)
    : applyExternalSketchPierceCandidate(draft, candidate, selectedEntityIds)
}

function useSelectPierce(
  candidates: readonly ExternalSketchPierceCandidate[],
  modelCandidates: readonly ExternalModelGeometryCandidate[],
  modelGeometryRecords: readonly ExternalModelGeometryRecord[],
  draft: SketchRecord | null,
  selectedEntityIds: readonly SketchEntityId[],
  onDraftChange: (draft: SketchRecord) => void,
  onEditorToolChange: (tool: SketchEditorTool) => void,
  repairReferenceId: SketchExternalReferenceId | null,
) {
  return useCallback(
    (hit: ViewerSketchReferenceCandidate) => {
      if (!draft) return
      const next =
        hit.kind === "model-line"
          ? selectedModelPierceDraft(
              modelCandidates,
              modelGeometryRecords,
              draft,
              hit,
              selectedEntityIds,
              repairReferenceId,
            )
          : hit.kind === "line"
            ? selectedSketchPierceDraft(
                candidates,
                draft,
                hit,
                selectedEntityIds,
                repairReferenceId,
              )
            : draft
      if (next === draft) return
      onDraftChange(next)
      onEditorToolChange("select")
    },
    [
      candidates,
      draft,
      modelCandidates,
      modelGeometryRecords,
      onDraftChange,
      onEditorToolChange,
      repairReferenceId,
      selectedEntityIds,
    ],
  )
}

function SketchContextStatus({
  offerFinalContext,
  showFinalContext,
  onFinalContextChange,
}: Readonly<{
  offerFinalContext: boolean
  showFinalContext: boolean
  onFinalContextChange: (visible: boolean) => void
}>) {
  const t = useTranslations("app.shell.viewport")
  if (!showFinalContext && !offerFinalContext) return null
  return (
    <div
      className={cn(
        "absolute bottom-24 z-30 flex max-h-[calc(100%-10rem)] w-lg -translate-x-1/2 flex-wrap items-center gap-2 overflow-y-auto",
        "rounded-md border border-border/80 bg-background/90 px-3 py-2 text-xs shadow-sm backdrop-blur",
        SAFE_VIEWPORT_CENTER,
      )}
      data-testid={showFinalContext ? "sketch-final-context-status" : "sketch-rollback-guidance"}
    >
      <span className="min-w-0 flex-1 basis-48 break-words text-muted-foreground" role="status">
        {showFinalContext ? (
          <>
            <span className="font-medium text-foreground">{t("finalContextLabel")}</span>
            <span aria-hidden="true"> · </span>
            {t("finalContextDisplayOnly")}
          </>
        ) : (
          t("rollbackContextUnavailable")
        )}
      </span>
      <Button
        size="sm"
        type="button"
        variant="secondary"
        className="h-auto min-h-8 max-w-full whitespace-normal"
        onClick={() => onFinalContextChange(!showFinalContext)}
      >
        {showFinalContext ? (
          <EyeOff className="size-3.5" aria-hidden="true" />
        ) : (
          <Eye className="size-3.5" aria-hidden="true" />
        )}
        {showFinalContext ? t("hideFinalContext") : t("showFinalContext")}
      </Button>
    </div>
  )
}

function WorkspaceContentView({
  activeSketchDisplay,
  editVisibility,
  externalContextGeometry,
  externalModelCandidates,
  externalPointCandidates,
  pierceCandidates,
  modelPierceCandidateCount,
  frame,
  props,
  sketchActive,
  sketchContext,
  supportFeatures,
  onDisplayChange,
  offerFinalContext,
  showFinalContext,
}: Readonly<{
  activeSketchDisplay: SketchDisplayRecord | null
  editVisibility: Readonly<{ featureIds: readonly FeatureId[]; sketchIds: readonly SketchId[] }>
  externalContextGeometry: readonly ExternalSketchContextGeometry[]
  externalModelCandidates: readonly ExternalModelGeometryCandidate[]
  externalPointCandidates: readonly ExternalSketchGeometryCandidate[]
  pierceCandidates: readonly ExternalSketchPierceCandidate[]
  modelPierceCandidateCount: number
  props: WorkspaceContentProps
  sketchActive: boolean
  sketchContext: GeometryViewportSketchContext | undefined
  supportFeatures: readonly FeatureRecord[]
  frame: ReturnType<typeof resolvedWorkspaceSketchFrame>
  onDisplayChange: (display: SketchDisplayRecord | null) => void
  offerFinalContext: boolean
  showFinalContext: boolean
}>) {
  const visibleActiveSketchDisplay = activeSketchDisplayForCamera(
    activeSketchDisplay,
    props.sketch.cameraMode,
    sketchActive && spatialOrbitSketchEditing(props.sketch),
  )
  const sketchOverlayContextGeometry =
    props.sketch.cameraMode === "normal" ? externalContextGeometry : EMPTY_GEOMETRY
  return (
    <ModelingSketchViewportStack
      modeling={
        <ModelingWorkspaceContent
          emptyModelCommands={props.emptyModelCommands}
          viewControls={props.viewControls}
          actions={props.actions}
          controller={props.controller}
          externalContextGeometry={externalContextGeometry}
          model={props.model}
          sketch={props.sketch}
          editVisibility={editVisibility}
          activeSketchDisplay={visibleActiveSketchDisplay}
          sketchContext={sketchContext}
        />
      }
      sketch={
        <SketchWorkspaceContent
          actions={props.actions}
          controller={props.controller}
          model={props.model}
          onDisplayChange={onDisplayChange}
          sketch={props.sketch}
          frame={frame}
          supportFeatures={supportFeatures}
          externalContextGeometry={sketchOverlayContextGeometry}
          externalModelCandidates={externalModelCandidates}
          externalPointCandidates={externalPointCandidates}
          pierceCandidates={pierceCandidates}
          modelPierceCandidateCount={modelPierceCandidateCount}
        />
      }
      sketchActive={sketchActive && !props.controller.assistantCheckpointPresentation}
      status={
        <SketchContextStatus
          offerFinalContext={offerFinalContext}
          showFinalContext={showFinalContext}
          onFinalContextChange={props.actions.onSketchFinalContextChange}
        />
      }
    />
  )
}

function useProjectedWorkspaceModelCandidates(
  controller: DocumentControllerState,
  snapshot: DocumentSnapshot | undefined,
  frame: SupportFrame | null,
  visibleModelFeatureIds: readonly FeatureId[],
) {
  const t = useTranslations("app.shell.viewport")
  return useMemo(() => {
    const rebuild = controller.report?.rebuild
    if (!snapshot || !frame || !rebuild?.ok) return []
    return projectExternalModelGeometryCandidates(
      rebuild.response.geometry,
      snapshot.features,
      visibleModelFeatureIds,
      frame,
      {
        curve: (feature, kind, ordinal) =>
          t("externalModelCurveCandidate", {
            feature,
            kind: externalModelCurveLabelKind(kind),
            ordinal,
          }),
        line: (feature, ordinal) => t("externalModelLineCandidate", { feature, ordinal }),
        point: (feature, ordinal) => t("externalModelPointCandidate", { feature, ordinal }),
      },
    )
  }, [controller.report?.rebuild, frame, snapshot, t, visibleModelFeatureIds])
}

function useAvailableWorkspaceModelCandidates(
  controller: DocumentControllerState,
  draft: SketchRecord | null,
  projectedCandidates: readonly ExternalModelGeometryCandidate[],
  repairReferenceId: SketchExternalReferenceId | null,
) {
  return useMemo(() => {
    const rebuild = controller.report?.rebuild
    if (!draft || !rebuild?.ok) return []
    return repairExternalModelGeometryCandidates(
      availableExternalModelGeometryCandidates(
        projectedCandidates,
        rebuild.response.geometry,
        draft,
      ),
      draft,
      repairReferenceId,
    )
  }, [controller.report?.rebuild, draft, projectedCandidates, repairReferenceId])
}

function useWorkspaceSketchGeometry(props: WorkspaceContentProps) {
  const snapshot = props.controller.report?.snapshot
  const supportFeatures = useMemo(() => resolvedWorkspaceFeatures(snapshot), [snapshot])
  const geometry = committedGeometry(props.controller)
  const externalSketchSolutions = useExternalSketchSolutions(
    snapshot,
    props.sketch.draft?.id,
    props.model.hiddenSketchIds,
  )
  const frame = useMemo(
    () => resolvedWorkspaceSketchFrame(snapshot, props.sketch.draft, supportFeatures, geometry),
    [
      props.sketch.draft?.id,
      props.sketch.draft?.plane,
      props.sketch.draft?.support,
      snapshot,
      supportFeatures,
      geometry,
    ],
  )
  const sketchActive = props.workspace === "sketch"
  const editContextActive = sketchEditContextActive(props.workspace, props.sketch.activeTool)
  const activeSketchId = props.sketch.draft?.id
  const rollbackVisibility = useMemo(
    () => workspaceEditVisibility(snapshot, activeSketchId, editContextActive),
    [activeSketchId, editContextActive, snapshot],
  )
  const displayVisibility = useMemo(
    () =>
      workspaceDisplayVisibility(rollbackVisibility, activeSketchId, props.sketch.showFinalContext),
    [activeSketchId, props.sketch.showFinalContext, rollbackVisibility],
  )
  const externalContextGeometry = useWorkspaceExternalGeometry(
    snapshot,
    props.sketch.draft,
    props.model.hiddenSketchIds,
    supportFeatures,
    externalSketchSolutions,
    geometry,
  )
  const externalPointCandidates = useMemo(
    () => usableExternalGeometryCandidates(externalContextGeometry),
    [externalContextGeometry],
  )
  const pierceCandidates = useWorkspacePierceCandidates(
    snapshot,
    props.sketch.draft,
    props.model.hiddenSketchIds,
    supportFeatures,
    externalSketchSolutions,
    geometry,
  )
  return {
    displayVisibility,
    externalContextGeometry,
    externalPointCandidates,
    frame,
    pierceCandidates,
    rollbackVisibility,
    sketchActive,
    snapshot,
    supportFeatures,
  }
}

function useWorkspaceModelGeometry({
  frame,
  props,
  rollbackVisibility,
  snapshot,
}: Readonly<{
  frame: SupportFrame | null
  props: WorkspaceContentProps
  rollbackVisibility: SketchEditContextVisibility
  snapshot: DocumentSnapshot | undefined
}>) {
  const visibleModelFeatureIds = useMemo(
    () =>
      viewerMeshes(
        props.controller,
        props.model.hiddenFeatureIds,
        rollbackVisibility.featureIds,
        props.model.partVisibilityOverrides,
      )
        .filter(({ appearance }) => appearance !== "datum")
        .map(({ featureId }) => featureId as FeatureId),
    [
      props.controller,
      props.model.hiddenFeatureIds,
      rollbackVisibility.featureIds,
      props.model.partVisibilityOverrides,
    ],
  )
  const finalModelAvailable = useMemo(
    () =>
      viewerMeshes(
        props.controller,
        props.model.hiddenFeatureIds,
        [],
        props.model.partVisibilityOverrides,
      ).some(({ appearance }) => appearance !== "datum"),
    [props.controller, props.model.hiddenFeatureIds, props.model.partVisibilityOverrides],
  )
  const projectedCandidates = useProjectedWorkspaceModelCandidates(
    props.controller,
    snapshot,
    frame,
    visibleModelFeatureIds,
  )
  const modelGeometryRecords = props.controller.report?.rebuild.ok
    ? props.controller.report.rebuild.response.geometry
    : []
  const modelPierceCandidates = useMemo(
    () =>
      frame && props.sketch.draft
        ? availableExternalModelPierceCandidates(
            projectedCandidates,
            props.sketch.draft,
            props.sketch.repairReferenceId,
            frame,
          )
        : [],
    [frame, projectedCandidates, props.sketch.draft, props.sketch.repairReferenceId],
  )
  return {
    externalModelCandidates: useAvailableWorkspaceModelCandidates(
      props.controller,
      props.sketch.draft,
      projectedCandidates,
      props.sketch.repairReferenceId,
    ),
    modelGeometryRecords,
    modelPierceCandidates,
    offerFinalContext: shouldOfferSketchFinalContext({
      finalModelAvailable,
      rollbackFeatureCount: rollbackVisibility.featureIds.length,
      rollbackModelCount: visibleModelFeatureIds.length,
      showFinalContext: props.sketch.showFinalContext,
    }),
  }
}

function useWorkspaceReferenceSelection({
  externalModelCandidates,
  modelGeometryRecords,
  modelPierceCandidates,
  externalPointCandidates,
  pierceCandidates,
  frame,
  props,
  sketchActive,
}: Readonly<{
  externalModelCandidates: readonly ExternalModelGeometryCandidate[]
  modelGeometryRecords: readonly ExternalModelGeometryRecord[]
  modelPierceCandidates: readonly ExternalModelLineCandidate[]
  externalPointCandidates: readonly ExternalSketchGeometryCandidate[]
  pierceCandidates: readonly ExternalSketchPierceCandidate[]
  frame: SupportFrame | null
  props: WorkspaceContentProps
  sketchActive: boolean
}>) {
  const modelUseCandidates = useMemo(
    () =>
      externalModelCandidates.filter(
        (candidate) => candidate.kind !== "model-line" || candidate.projectable !== false,
      ),
    [externalModelCandidates],
  )
  const projectionStore = useSketchProjectionStoreApi()
  const viewerPointCandidates = useMemo<readonly ViewerSketchReferenceCandidate[]>(
    () => [
      ...externalPointCandidates.map(viewerReferenceCandidate),
      // Model splines are offered in the plane-normal sketch view only.
      ...modelUseCandidates.flatMap((candidate) =>
        candidate.kind === "model-spline" ? [] : [viewerModelReferenceCandidate(candidate)],
      ),
    ],
    [externalPointCandidates, modelUseCandidates],
  )
  const viewerPierceCandidates = useMemo<readonly ViewerSketchReferenceCandidate[]>(
    () => [
      ...pierceCandidates.map(viewerReferenceCandidate),
      ...modelPierceCandidates.map(viewerModelReferenceCandidate),
    ],
    [modelPierceCandidates, pierceCandidates],
  )
  const selectExternalPoint = useSelectExternalGeometry(
    externalPointCandidates,
    modelUseCandidates,
    props.sketch.draft,
    props.sketch.selectedEntityIds,
    props.actions.onSketchDraftChange,
    props.actions.onSketchEditorToolChange,
    props.sketch.repairReferenceId,
  )
  const selectModelIntersection = useSelectModelIntersection(
    props.controller,
    props.sketch.draft,
    frame,
    props.actions.onSketchDraftChange,
    props.actions.onSketchEditorToolChange,
  )
  const selectPierce = useSelectPierce(
    pierceCandidates,
    modelPierceCandidates,
    modelGeometryRecords,
    props.sketch.draft,
    props.sketch.selectedEntityIds,
    props.actions.onSketchDraftChange,
    props.actions.onSketchEditorToolChange,
    props.sketch.repairReferenceId,
  )
  return useWorkspaceSketchContext(
    sketchActive,
    frame,
    props.sketch.cameraMode,
    props.sketch.editorTool,
    viewerPointCandidates,
    selectExternalPoint,
    viewerPierceCandidates,
    selectPierce,
    selectModelIntersection,
    projectionStore,
    props.actions.onSketchOrbitStart,
  )
}

function useRevolveAxisReferenceSelection(props: WorkspaceContentProps) {
  return useMemo<GeometryViewportSketchContext | undefined>(() => {
    if (!props.model.revolveAxisSelectionActive) return undefined
    return {
      frame: null,
      mode: "orbit",
      referenceSelection: {
        candidates: props.model.revolveAxisCandidates,
        onSelect: (candidate) => {
          const match = props.model.revolveAxisCandidates.find((axisCandidate) =>
            candidate.kind === "line" && axisCandidate.kind === "line"
              ? axisCandidate.sourceSketchId === candidate.sourceSketchId &&
                axisCandidate.sourceLineId === candidate.sourceLineId
              : candidate.kind === "model-line" && axisCandidate.kind === "model-line"
                ? axisCandidate.featureId === candidate.featureId &&
                  axisCandidate.candidateId === candidate.candidateId
                : false,
          )
          if (match) props.actions.onRevolveAxisChange(match.axis)
        },
        purpose: "revolve-axis",
      },
    }
  }, [
    props.actions.onRevolveAxisChange,
    props.model.revolveAxisCandidates,
    props.model.revolveAxisSelectionActive,
  ])
}

function WorkspaceContent(props: WorkspaceContentProps) {
  const referencePicking = useReferencePicking()
  const [activeSketchDisplay, setActiveSketchDisplay] = useState<SketchDisplayRecord | null>(null)
  const sketchGeometry = useWorkspaceSketchGeometry(props)
  const modelGeometry = useWorkspaceModelGeometry({
    frame: sketchGeometry.frame,
    props,
    rollbackVisibility: sketchGeometry.rollbackVisibility,
    snapshot: sketchGeometry.snapshot,
  })
  const externalPointCandidates = availableExternalSketchGeometryCandidates(
    sketchGeometry.externalPointCandidates,
    props.sketch.draft,
    props.sketch.repairReferenceId,
  )
  const pierceCandidates = availableExternalSketchPierceCandidates(
    sketchGeometry.pierceCandidates,
    props.sketch.draft,
    props.sketch.repairReferenceId,
  )
  const externalModelUseCandidates = modelGeometry.externalModelCandidates.filter(
    (candidate) => candidate.kind !== "model-line" || candidate.projectable !== false,
  )
  const modelPierceCandidateCount = sketchGeometry.frame
    ? modelGeometry.modelPierceCandidates.length
    : 0
  const sketchReferenceContext = useWorkspaceReferenceSelection({
    externalModelCandidates: modelGeometry.externalModelCandidates,
    modelGeometryRecords: modelGeometry.modelGeometryRecords,
    modelPierceCandidates: modelGeometry.modelPierceCandidates,
    externalPointCandidates,
    pierceCandidates,
    frame: sketchGeometry.frame,
    props,
    sketchActive: sketchGeometry.sketchActive,
  })
  const revolveAxisContext = useRevolveAxisReferenceSelection(props)
  const sketchContext =
    referencePicking?.viewportContext ??
    sketchReferenceContext ??
    revolveAxisContext ??
    props.model.featureSelectionContext
  return (
    <WorkspaceContentView
      activeSketchDisplay={activeSketchDisplay}
      editVisibility={sketchGeometry.displayVisibility}
      externalContextGeometry={sketchGeometry.externalContextGeometry}
      externalModelCandidates={externalModelUseCandidates}
      externalPointCandidates={externalPointCandidates}
      pierceCandidates={pierceCandidates}
      modelPierceCandidateCount={modelPierceCandidateCount}
      props={props}
      sketchActive={sketchGeometry.sketchActive}
      sketchContext={sketchContext}
      frame={sketchGeometry.frame}
      supportFeatures={sketchGeometry.supportFeatures}
      onDisplayChange={setActiveSketchDisplay}
      offerFinalContext={modelGeometry.offerFinalContext}
      showFinalContext={props.sketch.showFinalContext}
    />
  )
}

export type EditorWorkspaceActions = Readonly<{
  clearSelection?: () => void
  insertHistoryAt?: (item: HistoryItemRef, side: "above" | "below") => Promise<boolean>
  returnHistoryToEnd?: () => Promise<boolean>
  acknowledgeExtrusionDistance: (featureId: FeatureId) => void
  acknowledgeRevolveAngle: (featureId: FeatureId) => void
  beginSketchSupportReplacement: () => void
  closeTool: () => void
  completeTool: () => void
  createConnectMounts: () => void
  createCoil?: () => void
  createFdm?: () => void
  createHole: () => void
  createFillet: () => void
  createChamfer: () => void
  createBox: () => void
  createCylinder: () => void
  createSphere: () => void
  createCone: () => void
  createPyramid: () => void
  createTorus: () => void
  createDatumPlane: () => void
  createDatumPoint: () => void
  createExtrusion: () => Promise<boolean>
  createRevolve: () => Promise<boolean>
  createLoft: () => void
  createSweep: () => void
  createSketch: () => void
  createSubtract: () => void
  measure: () => void
  surfaceTexture: (featureId?: FeatureId, outputRole?: string) => void
  editFeature: (featureId: FeatureId) => void
  editSketch: (sketchId: SketchId) => void | boolean | Promise<boolean>
  preselectBody?: (body: ModelBodySelection | null) => void
  selectBody?: (body: ModelBodySelection | null) => void
  selectPart?: (partId: PartId | null) => void
  selectModelTreeItems?: (items: readonly ModelTreeSelection[]) => void
  combineParts?: (operation: "compound" | "union") => void
  placePart?: (partId: PartId) => void
  shellPart?: (partId: PartId) => void
  draftPart?: (partId: PartId) => void
  thickenPart?: (partId: PartId) => void
  scalePart?: (partId: PartId) => void
  splitPart?: (partId: PartId) => void
  patternPart?: (partId: PartId) => void
  threadPart?: (partId: PartId) => void
  mirrorPart?: (partId: PartId) => void
  preselectSketch?: (sketchId: SketchId | null) => void
  preselectFeature: (featureId: FeatureId | null) => void
  select: (selection: ViewerSelection | null) => void
  selectSavedSketchProfile: (
    profile: SketchProfileSelector,
    profiles: readonly SketchProfileSelector[],
  ) => void
  selectOriginPlane: (plane: ViewerOriginPlane | null) => void
  selectSketchPlane: (plane: SketchRecord["plane"]) => void
  redoSketchDraft: () => void
  setFeatureVisibility: (featureId: FeatureId, visible: boolean) => void
  setExtrusionDistance: (featureId: FeatureId, distance: number, side?: "first" | "second") => void
  setOriginPlaneVisibility: (plane: ViewerOriginPlane, visible: boolean) => void
  setPrimitivePlacement: (featureId: FeatureId, position: PrimitivePlacement) => void
  setRevolveAngle: (featureId: FeatureId, angle: number) => void
  setSketchVisibility: (sketchId: SketchId, visible: boolean) => void
  toggleAllSketchVisibility: () => void
  setSketchConstruction: (construction: boolean) => void
  setSketchDraft: (sketch: SketchRecord, mode?: SketchDraftChangeMode) => void
  setSketchEditorTool: (tool: SketchEditorTool) => void
  setSketchFailedConstraintIds: (constraintIds: readonly SketchConstraintId[]) => void
  setSketchProfiles: (profiles: readonly SketchProfileSelector[]) => void
  setSketchReferenceDimensionLabels: (labels: Readonly<Record<string, string>>) => void
  setSketchReferenceRepair: (referenceId: SketchExternalReferenceId | null) => void
  setSketchSelectedConstraintId: (constraintId: SketchConstraintId | null) => void
  setSketchSelectedEntityIds: (entityIds: readonly SketchEntityId[]) => void
  setSketchSelectedProfile: (profile: SketchProfileSelector | null) => void
  sketchSaved: (
    sketch: SketchRecord,
    presentation?: Readonly<{
      profiles: readonly SketchProfileSelector[]
      selectedProfile: SketchProfileSelector | null
    }>,
  ) => void
  switchWorkspace: (workspace: EditorWorkspaceName) => void
  undoSketchDraft: () => void
}>

type EditorWorkspaceProps = Readonly<{
  commands?: readonly ResolvedEditorCommand[]
  selectedModelEdges?: ModelEdgeSelection | null | undefined
  modelEdgeSelectionEnabled?: boolean | undefined
  onModelEdgeToggle?: ((selection: ModelEdgeSelection) => void) | undefined
  onModelEdgeSelectionChange?: ((selection: ModelEdgeSelection | null) => void) | undefined
  assistantToolTargets?: AssistantToolTargets | null | undefined
  viewControls?: ReactNode
  actions: EditorWorkspaceActions
  activeTool: ActivePartDesignTool | null
  activeSketchId: SketchId | null
  activeSketchTool: ActiveSketchTool | null
  controller: DocumentControllerState
  hiddenFeatureIds: readonly FeatureId[]
  partVisibility?: PartVisibilityControl | undefined
  hiddenSketchIds: readonly SketchId[]
  originPlaneVisibility: ViewerOriginPlaneVisibility
  onSketchFinalContextChange: (visible: boolean) => void
  onSketchOrbitStart?: (() => void) | undefined
  preselectedSketchId?: SketchId | null | undefined
  preselectedBody?: ModelBodySelection | null
  selectedBody?: ModelBodySelection | null
  selectedPartId?: PartId | null
  modelTreeSelection?: readonly ModelTreeSelection[] | undefined
  preselectedFeatureId: FeatureId | null
  extrusionDistanceRequest: ExtrusionDistanceRequest | null
  primitivePlacementRequest: PrimitivePlacementRequest | null
  revolveAngleRequest: RevolveAngleRequest | null
  selectedOriginPlane: ViewerOriginPlane | null
  selection: ViewerSelection | null
  sketchConstruction: boolean
  sketchCameraMode: SketchCameraMode
  sketchFinalContext: boolean
  sketchDraft: SketchRecord | null
  sketchEditorTool: SketchEditorTool
  sketchFailedConstraintIds: readonly SketchConstraintId[]
  sketchProfiles: readonly SketchProfileSelector[]
  sketchReferenceDimensionLabels: Readonly<Record<string, string>>
  sketchRepairReferenceId: SketchExternalReferenceId | null
  sketchSelectedConstraintId: SketchConstraintId | null
  sketchSelectedEntityIds: readonly SketchEntityId[]
  sketchSelectedProfile: SketchProfileSelector | null
  workspace: EditorWorkspaceName
}>

function useEditorFeaturePreview(
  controller: DocumentControllerState,
  activeTool: ActivePartDesignTool | null,
) {
  const [candidate, setCandidate] = useState<{
    tool: ActivePartDesignTool | null
    feature: FeatureRecord | null
  } | null>(null)
  const setPreviewFeature = useCallback(
    (feature: FeatureRecord | null) => setCandidate({ tool: activeTool, feature }),
    [activeTool],
  )
  const featurePreview = useFeaturePreview(
    controller.report?.snapshot ?? null,
    featurePreviewCandidate(activeTool, candidate?.tool === activeTool ? candidate.feature : null),
    committedGeometry(controller),
    isPreviewedFeatureToolActive(activeTool),
    controller.report?.rebuild.ok ? controller.report.rebuild.response : null,
    activeTool?.kind === "create-placement" || activeTool?.kind === "edit-placement",
  )
  return { featurePreview, setPreviewFeature }
}

function useRevolveAxisCandidates(
  controller: DocumentControllerState,
  activeTool: ActivePartDesignTool | null,
  profile: SketchProfileSelector | null,
  hiddenFeatureIds: readonly FeatureId[],
  selectedAxis: RevolveAxis | null,
) {
  const t = useTranslations("app.shell.viewport")
  const snapshot = controller.report?.snapshot
  const sketchId =
    activeTool?.kind === "create-revolve" || activeTool?.kind === "edit-revolve"
      ? profile?.sketchId
      : null
  const [candidates, setCandidates] = useState<readonly RevolveAxisCandidate[]>([])
  useEffect(() => {
    const sketch = snapshot?.sketches.find(({ id }) => id === sketchId)
    const rebuild = controller.report?.rebuild
    if (!snapshot || !sketch || !rebuild?.ok) {
      setCandidates([])
      return
    }
    let active = true
    void solveActiveSketch(snapshot.revision, sketch.id).then((result) => {
      if (!active) return
      if (!result.ok) {
        setCandidates([])
        return
      }
      const features = resolveDocumentFeatureParameters(snapshot)
      const frame = sketchFrame(sketch, snapshot, features, new Set(), rebuild.response.geometry)
      const editedFeatureIndex =
        activeTool?.kind === "edit-revolve"
          ? snapshot.features.findIndex(({ id }) => id === activeTool.featureId)
          : snapshot.features.length
      const earlierFeatures = snapshot.features.slice(0, Math.max(0, editedFeatureIndex))
      const selectedSourceId =
        selectedAxis?.kind === "model-edge" ? selectedAxis.reference.featureId : null
      const hidden = new Set(hiddenFeatureIds)
      const visibleAxisSourceIds = earlierFeatures.flatMap(({ id }) =>
        !hidden.has(id) || id === selectedSourceId ? [id] : [],
      )
      const modelCandidates = frame
        ? projectExternalModelGeometryCandidates(
            rebuild.response.geometry,
            snapshot.features,
            visibleAxisSourceIds,
            frame,
            {
              curve: (feature, kind, ordinal) =>
                t("externalModelCurveCandidate", {
                  feature,
                  kind: externalModelCurveLabelKind(kind),
                  ordinal,
                }),
              line: (feature, ordinal) => t("externalModelLineCandidate", { feature, ordinal }),
              point: (feature, ordinal) => t("externalModelPointCandidate", { feature, ordinal }),
            },
          ).filter((candidate) => candidate.kind === "model-line")
        : []
      setCandidates([
        ...revolveSketchLineAxisCandidates(
          snapshot,
          sketch,
          result.response.solution,
          features,
          rebuild.response.geometry,
          (sketchLabel, ordinal) => t("revolveAxisLineCandidate", { sketch: sketchLabel, ordinal }),
        ),
        ...revolveModelEdgeAxisCandidates(modelCandidates),
      ])
    })
    return () => {
      active = false
    }
  }, [
    activeTool,
    controller.report?.rebuild,
    hiddenFeatureIds,
    selectedAxis,
    sketchId,
    snapshot,
    t,
  ])
  return candidates
}

function defaultRevolveAxis(
  activeTool: ActivePartDesignTool | null,
  snapshot: DocumentSnapshot | undefined,
): RevolveAxis | null {
  if (activeTool?.kind === "create-revolve") return { kind: "origin-axis", axis: "x" }
  if (activeTool?.kind !== "edit-revolve") return null
  const feature = snapshot?.features.find(({ id }) => id === activeTool.featureId)
  return feature ? (readRevolveFeatureParameters(feature)?.axis ?? null) : null
}

function revolveToolKey(activeTool: ActivePartDesignTool | null) {
  if (activeTool?.kind === "create-revolve") return profileFeatureToolKey(activeTool)
  if (activeTool?.kind === "edit-revolve") return `edit:${activeTool.featureId}`
  return "inactive"
}

function useRevolveAxisSelection(
  activeTool: ActivePartDesignTool | null,
  snapshot: DocumentSnapshot | undefined,
) {
  const key = revolveToolKey(activeTool)
  const fallback = useMemo(() => defaultRevolveAxis(activeTool, snapshot), [activeTool, snapshot])
  const [state, setState] = useState<Readonly<{ key: string; value: RevolveAxis | null }>>(() => ({
    key,
    value: fallback,
  }))
  useEffect(() => {
    if (key !== "inactive") return
    setState((current) => (current.key === "inactive" ? current : { key: "inactive", value: null }))
  }, [key])
  const value = state.key === key ? state.value : fallback
  const setValue = useCallback((axis: RevolveAxis) => setState({ key, value: axis }), [key])
  return { value, setValue }
}

function defaultRevolveSelectionPurpose(
  activeTool: ActivePartDesignTool | null,
): RevolveSelectionPurpose {
  return activeTool?.kind === "create-revolve" && activeTool.profiles.length === 0
    ? "profile"
    : "axis"
}

function useRevolveSelectionPurpose(activeTool: ActivePartDesignTool | null) {
  const key = revolveToolKey(activeTool)
  const [state, setState] = useState(() => ({
    key,
    value: defaultRevolveSelectionPurpose(activeTool),
  }))
  useEffect(() => {
    if (key !== "inactive") return
    setState((current) =>
      current.key === "inactive" ? current : { key: "inactive", value: "axis" },
    )
  }, [key])
  const value = state.key === key ? state.value : defaultRevolveSelectionPurpose(activeTool)
  const setValue = useCallback(
    (purpose: RevolveSelectionPurpose) => setState({ key, value: purpose }),
    [key],
  )
  return { value, setValue }
}

function useProfileFeatureSelection(
  activeTool: ActivePartDesignTool | null,
  snapshot: DocumentSnapshot | undefined,
) {
  const key = profileFeatureToolKey(activeTool)
  const fallback = useMemo(
    () => profilesForFeatureTool(activeTool, snapshot),
    [activeTool, snapshot],
  )
  const initialLimit =
    (activeTool?.kind === "create-extrusion" || activeTool?.kind === "create-revolve") &&
    activeTool.requiresProfileSubset === true
  const [state, setState] = useState<{
    key: string
    value: readonly SketchProfileSelector[]
    requiresSubset: boolean
  } | null>(null)
  useEffect(() => {
    if (key === "inactive") setState(null)
  }, [key])
  const value = state?.key === key ? state.value : fallback
  const requiresSubset = state?.key === key ? state.requiresSubset : initialLimit
  const setValue = useCallback(
    (profiles: readonly SketchProfileSelector[] | null) =>
      setState({ key, value: profiles ?? value, requiresSubset: profiles === null }),
    [key, value],
  )
  return { value, setValue, requiresSubset }
}

function editedSketchId(activeTool: ActiveSketchTool | null) {
  if (activeTool?.kind === "edit-sketch") return activeTool.sketchId
  if (
    activeTool?.kind === "select-sketch-plane" &&
    activeTool.returnTo?.tool.kind === "edit-sketch"
  ) {
    return activeTool.returnTo.tool.sketchId
  }
  return null
}

function EditorModelTree({
  props,
  surface,
  revealRequest,
  onRevealFeature,
  onRevealHistoryItem,
  profilePreview,
  onProfilePreview,
}: {
  props: EditorWorkspaceProps
  surface: "browser" | "timeline"
  revealRequest: HistoryRevealRequest | null
  onRevealFeature: (featureId: FeatureId) => void
  onRevealHistoryItem: (item: HistoryItemRef) => void
  profilePreview: SketchProfileSelector | null
  onProfilePreview: ((profile: SketchProfileSelector | null) => void) | undefined
}) {
  const { actions, activeSketchId, activeSketchTool, activeTool, controller, workspace } = props
  const metadataBlocked = Boolean(activeTool || activeSketchTool)
  const repairSketchSupport = async (sketchId: SketchId) => {
    if ((await actions.editSketch(sketchId)) === false) return
    actions.beginSketchSupportReplacement()
  }
  return (
    <ModelTree
      surface={surface}
      origin={{
        selected: props.selectedOriginPlane,
        visibility: props.originPlaneVisibility,
        onSelect: (plane) => {
          actions.setOriginPlaneVisibility(plane, true)
          actions.selectOriginPlane(plane)
        },
        onVisibilityChange: actions.setOriginPlaneVisibility,
        disabled: metadataBlocked,
      }}
      highlightedBody={props.preselectedBody}
      modelTreeSelection={props.modelTreeSelection}
      onModelTreeSelectionChange={actions.selectModelTreeItems}
      highlightedFeatureId={props.preselectedBody?.featureId ?? props.preselectedFeatureId}
      {...workspaceToolTreeHighlights(props)}
      selectedResultFeatureId={props.selectedBody?.featureId ?? props.selection?.featureId ?? null}
      revealRequest={revealForSurface(revealRequest, surface)}
      onRevealFeature={onRevealFeature}
      onRevealHistoryItem={onRevealHistoryItem}
      onHistoryReturnToEnd={actions.returnHistoryToEnd}
      onSourceProfilePreview={onProfilePreview}
      sourcePreviewSketchId={profilePreview?.sketchId}
      activeWorkspace={workspace}
      activeFeatureId={activeFeatureId(activeTool)}
      activeSketchId={activeSketchId}
      sketchOperationActive={sketchOperationActive({
        activeSketchTool: props.activeSketchTool,
        draft: props.sketchDraft,
      })}
      controller={controller}
      hiddenFeatureIds={props.hiddenFeatureIds}
      hiddenSketchIds={props.hiddenSketchIds}
      activeBody={props.selectedBody}
      selectedPartId={props.selectedPartId}
      onPartSelect={actions.selectPart}
      onSurfaceTexture={actions.surfaceTexture}
      onAuthoredMetadata={commitAuthoredMetadata}
      authoredMetadataBlocked={metadataBlocked}
      partVisibility={props.partVisibility}
      onBodyActivate={actions.selectBody}
      onBodyPreselectionChange={actions.preselectBody}
      onFeatureActivate={actions.editFeature}
      onFeatureRename={updateFeature}
      onFeatureDeleted={actions.closeTool}
      onFeatureRemove={removeFeature}
      onFeaturePreselectionChange={actions.preselectFeature}
      onSketchPreselectionChange={actions.preselectSketch}
      onFeatureSuppressionChange={setFeatureSuppressed}
      onFeatureVisibilityChange={actions.setFeatureVisibility}
      onHistoryMove={moveHistoryItem}
      onHistoryInsert={actions.insertHistoryAt}
      onSketchActivate={actions.editSketch}
      onSketchSupportRepair={repairSketchSupport}
      onSketchDeleted={actions.closeTool}
      onSketchRemove={removeSketch}
      onSketchRename={updateSketch}
      onSketchVisibilityChange={actions.setSketchVisibility}
      onAllSketchVisibilityToggle={actions.toggleAllSketchVisibility}
      onWorkspaceChange={actions.switchWorkspace}
      sketchRenameBlockedId={editedSketchId(activeSketchTool)}
    />
  )
}

function savedProfileSelectionAction(
  props: EditorWorkspaceProps,
  onFeatureProfileChange: (
    profile: SketchProfileSelector,
    intent: ViewerSketchProfileSelectionIntent,
  ) => boolean,
) {
  return (
    profile: SketchProfileSelector | null,
    profiles: readonly SketchProfileSelector[],
    intent: ViewerSketchProfileSelectionIntent,
  ) => {
    if (isProfileFeatureTool(props.activeTool)) {
      return profile !== null && onFeatureProfileChange(profile, intent)
    }
    if (profile) props.actions.selectSavedSketchProfile(profile, profiles)
    else props.actions.setSketchSelectedProfile(null)
    return true
  }
}

function editorSketchSelection(
  activeTool: ActivePartDesignTool | null,
  featureProfiles: readonly SketchProfileSelector[],
  selectedProfile: SketchProfileSelector | null,
  revolveAxisSelection: RevolveAxis | null,
  revolveSelectionPurpose: RevolveSelectionPurpose,
) {
  const revolveAxisSelectionActive =
    revolveAxisSelection !== null && revolveSelectionPurpose === "axis"
  if (isProfileFeatureTool(activeTool)) {
    return {
      selectedProfile: featureProfiles[0] ?? null,
      selectedProfiles: featureProfiles,
      revolveAxisSelectionActive,
      savedProfilePickerActive: !revolveAxisSelectionActive,
    }
  }
  return {
    selectedProfile,
    selectedProfiles: selectedProfile ? [selectedProfile] : [],
    revolveAxisSelectionActive,
    savedProfilePickerActive: false,
  }
}

function rebuiltSketchDisplays(controller: DocumentControllerState) {
  const rebuild = controller.report?.rebuild
  return rebuild?.ok ? rebuild.response.sketches : []
}

function workspaceBodySelectionActions(actions: EditorWorkspaceActions) {
  return {
    ...(actions.selectBody ? { onBodySelectionChange: actions.selectBody } : {}),
    ...(actions.preselectBody ? { onBodyPreselectionChange: actions.preselectBody } : {}),
  }
}

function workspaceToolTargets(props: EditorWorkspaceProps) {
  const targets = props.assistantToolTargets
  return !props.controller.assistantCheckpointPresentation &&
    targets?.projectId === props.controller.report?.snapshot.id
    ? targets
    : null
}

function workspaceSelectedBodies(
  props: EditorWorkspaceProps,
  parts: ReturnType<typeof currentAuthoredParts>,
) {
  const featureMeshes = props.modelTreeSelection?.some((item) => item.kind === "feature")
    ? viewerMeshes(props.controller, props.hiddenFeatureIds, [], props.partVisibility?.overrides)
    : []
  return props.modelTreeSelection?.length
    ? props.modelTreeSelection.flatMap((item) => {
        if (item.kind === "body") return [item]
        if (item.kind === "feature") {
          return historyFeatureMeshes(
            props.controller.report?.snapshot.features ?? [],
            featureMeshes,
            item.id,
          ).map(({ featureId, outputRole }) => ({
            featureId: featureId as FeatureId,
            ...(outputRole === undefined ? {} : { outputRole }),
          }))
        }
        if (item.kind !== "part") return []
        const body = selectedAuthoredBody(parts, item.id, props.partVisibility?.overrides)
        return body ? [body] : []
      })
    : undefined
}

function workspaceToolTreeHighlights(props: EditorWorkspaceProps) {
  const targets = workspaceToolTargets(props)
  return {
    highlightedFeatureIds: targets?.featureIds,
    highlightedSketchIds: targets?.sketchIds,
  }
}

function workspaceHoveredPartBodies(
  props: EditorWorkspaceProps,
  parts: ReturnType<typeof currentAuthoredParts>,
  featureIds: ReadonlyMap<string, FeatureId>,
) {
  if (props.preselectedBody) return []
  return parts.flatMap((resolved) => {
    const { part } = resolved
    const related = part.bodyHistory.some(
      (body) => body.featureId === props.preselectedFeatureId || featureIds.has(body.featureId),
    )
    const body =
      related && selectedAuthoredBody([resolved], part.id, props.partVisibility?.overrides)
    return body ? [body] : []
  })
}

function workspaceBodyHighlights(
  props: EditorWorkspaceProps,
  featurePreview?: ReturnType<typeof useFeaturePreview>,
) {
  const targets = workspaceToolTargets(props)
  const highlighted = new Map<string, FeatureId>(targets?.featureIds.map((id) => [id, id]))
  const parts = currentAuthoredParts(historyInsertionContext(props.controller))
  const sourceMeshes =
    featurePreview?.status === "ready" || featurePreview?.retained
      ? featurePreview.meshes
      : viewerMeshes(props.controller, props.hiddenFeatureIds, [], props.partVisibility?.overrides)
  const toolBodies = targets
    ? sourceMeshes.flatMap((mesh) => {
        const featureId = highlighted.get(mesh.featureId)
        return featureId
          ? [
              {
                featureId,
                ...(mesh.outputRole === undefined ? {} : { outputRole: mesh.outputRole }),
              },
            ]
          : []
      })
    : []
  const preselectedBodies = [
    ...workspaceHoveredPartBodies(props, parts, highlighted),
    ...toolBodies,
  ]
  return {
    selectedBodies: workspaceSelectedBodies(props, parts),
    preselectedBodies: preselectedBodies.length ? preselectedBodies : undefined,
  }
}

function EditorContent({
  historyProfilePreview,
  featureSelectionContext,
  edgeSelection,
  featureProfileSelections,
  featureProfileHiddenSketchIds,
  featurePreview,
  manipulatorFeature,
  placementManipulator,
  splitManipulator,
  onFeatureProfileChange,
  revolveAxisCandidates,
  revolveAxisSelection,
  revolveSelectionPurpose,
  onRevolveAxisChange,
  props,
}: {
  historyProfilePreview: SketchProfileSelector | null
  featureSelectionContext: GeometryViewportSketchContext | undefined
  edgeSelection: ViewportEdgeSelection | undefined
  featureProfileSelections: readonly SketchProfileSelector[]
  featureProfileHiddenSketchIds: readonly SketchId[]
  featurePreview: ReturnType<typeof useFeaturePreview>
  manipulatorFeature: FeatureRecord | null
  placementManipulator: PlacementManipulator | null
  splitManipulator: SplitManipulator | null
  onFeatureProfileChange: (
    profile: SketchProfileSelector,
    intent: ViewerSketchProfileSelectionIntent,
  ) => boolean
  revolveAxisCandidates: readonly RevolveAxisCandidate[]
  revolveAxisSelection: RevolveAxis | null
  revolveSelectionPurpose: RevolveSelectionPurpose
  onRevolveAxisChange: (axis: RevolveAxis) => void
  props: EditorWorkspaceProps
}) {
  const { actions, activeSketchId, activeSketchTool, controller, selection, workspace } = props
  const readOnly = controller.report?.mode === "read-only"
  const extrusion = useExtrusionManipulator(
    props.activeTool,
    manipulatorFeature,
    props.extrusionDistanceRequest,
    rebuiltSketchDisplays(controller),
    readOnly,
  )
  const selectedSketch =
    controller.report?.snapshot.sketches.find(({ id }) => id === activeSketchId) ?? null
  const { selectedBodies, preselectedBodies } = workspaceBodyHighlights(props, featurePreview)
  const sketchSelection = editorSketchSelection(
    props.activeTool,
    featureProfileSelections,
    props.sketchSelectedProfile,
    revolveAxisSelection,
    revolveSelectionPurpose,
  )
  return (
    <WorkspaceContent
      emptyModelCommands={props.commands}
      viewControls={props.viewControls}
      actions={{
        onExtrusionDistanceChange: actions.setExtrusionDistance,
        onRevolveAngleChange: actions.setRevolveAngle,
        onSelectionChange: actions.select,
        ...workspaceBodySelectionActions(actions),
        onSavedSketchProfileSelect: savedProfileSelectionAction(props, onFeatureProfileChange),
        onRevolveAxisChange,
        onPrimitivePlacementChange: actions.setPrimitivePlacement,
        onSketchDraftChange: actions.setSketchDraft,
        onSketchEditorToolChange: actions.setSketchEditorTool,
        onSketchFailedConstraintsChange: actions.setSketchFailedConstraintIds,
        onSketchPlaneSelect: actions.selectSketchPlane,
        onOriginPlaneSelect: actions.selectOriginPlane,
        onSketchProfileSelect: actions.setSketchSelectedProfile,
        onSketchProfilesChange: actions.setSketchProfiles,
        onSketchReferenceDimensionLabelsChange: actions.setSketchReferenceDimensionLabels,
        onSketchRedo: actions.redoSketchDraft,
        onSketchConstraintSelectionChange: actions.setSketchSelectedConstraintId,
        onSketchSelectionChange: actions.setSketchSelectedEntityIds,
        onSketchFinalContextChange: props.onSketchFinalContextChange,
        onSketchOrbitStart: props.onSketchOrbitStart,
        onSketchUndo: actions.undoSketchDraft,
      }}
      controller={controller}
      model={{
        historyProfilePreview,
        featureSelectionContext,
        edgeSelection,
        axialGizmoPending: isExtrusionPartDesignTool(props.activeTool),
        extrusionManipulator: extrusion,
        featurePreview,
        placementManipulator,
        splitManipulator,
        primitiveManipulator: primitiveManipulator(
          props.activeTool,
          manipulatorFeature,
          props.primitivePlacementRequest,
          readOnly,
        ),
        revolveManipulator: revolveManipulator(
          props.activeTool,
          manipulatorFeature,
          props.revolveAngleRequest,
          revolveAxisCandidates,
          rebuiltSketchDisplays(props.controller),
          readOnly,
        ),
        hiddenFeatureIds: props.hiddenFeatureIds,
        partVisibilityOverrides: props.partVisibility?.overrides,
        hiddenSketchIds: [...props.hiddenSketchIds, ...featureProfileHiddenSketchIds],
        ineligibleProfileSketchIds: featureProfileHiddenSketchIds,
        idleOriginPlaneSelectionAvailable: props.activeTool === null,
        originPlaneVisibility: props.originPlaneVisibility,
        preselectedFeatureId: props.preselectedFeatureId,
        preselectedSketchId: props.preselectedSketchId,
        preselectedSketchIds: workspaceToolTargets(props)?.sketchIds,
        preselectedBody: props.preselectedBody ?? null,
        selectedBody: props.selectedBody ?? null,
        selectedBodies,
        selectedSketchIds: props.modelTreeSelection
          ?.filter((item) => item.kind === "sketch")
          .map((item) => item.id),
        preselectedBodies,
        selectedOriginPlane: props.selectedOriginPlane,
        selectedFeatureId: activeFeatureId(props.activeTool),
        selection,
        revolveAxisCandidates,
        revolveAxisSelectionActive: sketchSelection.revolveAxisSelectionActive,
        savedProfilePickerActive: sketchSelection.savedProfilePickerActive,
      }}
      workspace={workspace}
      sketch={{
        activeTool: activeSketchTool,
        cameraMode: props.sketchCameraMode,
        construction: props.sketchConstruction,
        draft: props.sketchDraft,
        editorTool: props.sketchEditorTool,
        repairReferenceId: props.sketchRepairReferenceId,
        selectedConstraintId: props.sketchSelectedConstraintId,
        selectedEntityIds: props.sketchSelectedEntityIds,
        selectedProfile: sketchSelection.selectedProfile,
        selectedProfiles: sketchSelection.selectedProfiles,
        selectedSketch,
        showFinalContext: props.sketchFinalContext,
      }}
    />
  )
}

function EditorTaskPanel({
  edgeTreatmentPicking,
  preview,
  holePicking,
  patternPathPicking,
  shellPicking,
  featureProfileSelections,
  onFeatureProfileRemove,
  onFeatureProfilesClear,
  onPlacementManipulatorChange,
  onSplitManipulatorChange,
  onRevolveAxisChange,
  onRevolveSelectionPurposeChange,
  props,
  revolveAxisCandidates,
  revolveAxisSelection,
  revolveSelectionPurpose,
  review,
}: {
  preview: ReturnType<typeof useWorkspaceFeaturePreview>
  edgeTreatmentPicking: ReturnType<typeof useEdgeTreatmentPicking>
  holePicking: ReturnType<typeof useHolePointPicking>
  patternPathPicking: ReturnType<typeof usePatternPathPicking>
  shellPicking: ReturnType<typeof useShellFacePicking>
  featureProfileSelections: readonly SketchProfileSelector[]
  onFeatureProfileRemove: (profile: SketchProfileSelector) => void
  onFeatureProfilesClear: () => void
  onPlacementManipulatorChange: (value: PlacementManipulator | null) => void
  onSplitManipulatorChange: (value: SplitManipulator | null) => void
  onRevolveAxisChange: (axis: RevolveAxis) => void
  onRevolveSelectionPurposeChange: (purpose: RevolveSelectionPurpose) => void
  props: EditorWorkspaceProps
  revolveAxisCandidates: readonly RevolveAxisCandidate[]
  revolveAxisSelection: RevolveAxis | null
  revolveSelectionPurpose: RevolveSelectionPurpose
  review: ReturnType<typeof automationReviews.getSnapshot>
}) {
  const { actions } = props
  if (review) return <AutomationReviewPanel review={review} />
  const selectedAxisLabel = taskPanelRevolveAxisLabel(revolveAxisSelection, revolveAxisCandidates)
  return (
    <TaskPanel
      onPlacementManipulatorChange={onPlacementManipulatorChange}
      onSplitManipulatorChange={onSplitManipulatorChange}
      holePickingRequest={holePicking.request}
      onHolePickingContextChange={holePicking.onContextChange}
      patternPathPickRequest={patternPathPicking.request}
      onPatternPathPickingContextChange={patternPathPicking.onContextChange}
      edgeTreatmentPickRequest={edgeTreatmentPicking.request}
      onEdgeTreatmentPickingContextChange={edgeTreatmentPicking.onContextChange}
      shellPickRequest={shellPicking.request}
      onShellPickingContextChange={shellPicking.onContextChange}
      activeSketchId={props.activeSketchId}
      activeSketchTool={props.activeSketchTool}
      activeTool={props.activeTool}
      controller={props.controller}
      {...taskPanelMeasurementSelection(props)}
      featurePreviewStatus={preview.featurePreview.status}
      featurePreviewDiagnostic={preview.featurePreview.diagnostic}
      featurePreviewDiagnostics={preview.featurePreview.diagnostics}
      featureProfileSelections={featureProfileSelections}
      onFeatureProfileRemove={onFeatureProfileRemove}
      onFeatureProfilesClear={onFeatureProfilesClear}
      workspace={props.workspace}
      onCloseTool={actions.closeTool}
      onCompleteTool={actions.completeTool}
      onCreateBox={actions.createBox}
      onCreateCylinder={actions.createCylinder}
      onCreateSphere={actions.createSphere}
      onCreateCone={actions.createCone}
      onCreatePyramid={actions.createPyramid}
      onCreateTorus={actions.createTorus}
      onCreateExtrusion={actions.createExtrusion}
      onCreateRevolve={actions.createRevolve}
      onCreateSketch={actions.createSketch}
      onCreateSubtract={actions.createSubtract}
      extrusionDistanceRequest={props.extrusionDistanceRequest}
      onFeaturePreviewChange={preview.onFeaturePreviewChange}
      primitivePlacementRequest={props.primitivePlacementRequest}
      revolveAngleRequest={props.revolveAngleRequest}
      onRevolveAxisChange={onRevolveAxisChange}
      onRevolveAxisSelectionRequest={() => onRevolveSelectionPurposeChange("axis")}
      onRevolveProfileSelectionRequest={() => onRevolveSelectionPurposeChange("profile")}
      revolveAxisLineLabel={selectedAxisLabel}
      revolveAxisSelection={revolveAxisSelection ?? undefined}
      revolveProfileSelectionActive={revolveSelectionPurpose === "profile"}
      sketchDraft={props.sketchDraft}
      sketchFailedConstraintIds={props.sketchFailedConstraintIds}
      sketchProfiles={props.sketchProfiles}
      sketchReferenceDimensionLabels={props.sketchReferenceDimensionLabels}
      sketchRepairReferenceId={props.sketchRepairReferenceId}
      sketchSelectedConstraintId={props.sketchSelectedConstraintId}
      sketchSelectedEntityIds={props.sketchSelectedEntityIds}
      sketchSelectedProfile={props.sketchSelectedProfile}
      onSketchDraftChange={actions.setSketchDraft}
      onSketchSelectedConstraintChange={actions.setSketchSelectedConstraintId}
      onSketchSelectedProfileChange={actions.setSketchSelectedProfile}
      onSketchSaved={actions.sketchSaved}
      onSketchPlaneSelect={actions.selectSketchPlane}
      onSketchReferenceRepairChange={actions.setSketchReferenceRepair}
      onSketchSupportReplace={actions.beginSketchSupportReplacement}
    />
  )
}

function selectedMeasurementBodyForTaskPanel(props: EditorWorkspaceProps) {
  return {
    featureId: props.selectedBody?.featureId ?? props.selection?.featureId ?? null,
    outputRole: props.selectedBody?.outputRole ?? props.selection?.outputRole,
  }
}

function revolveAxisIntentsMatch(left: RevolveAxis, right: RevolveAxis) {
  if (left.kind !== right.kind) return false
  if (left.kind === "origin-axis") return right.kind === "origin-axis" && left.axis === right.axis
  if (left.kind === "sketch-line") {
    return right.kind === "sketch-line" && sketchLineAxesMatch(left, right)
  }
  return right.kind === "model-edge" && modelEdgeAxesMatch(left, right)
}

function sketchLineAxesMatch(
  left: Extract<RevolveAxis, { kind: "sketch-line" }>,
  right: Extract<RevolveAxis, { kind: "sketch-line" }>,
) {
  return left.sketchId === right.sketchId && left.entityId === right.entityId
}

function modelEdgeAxesMatch(
  left: Extract<RevolveAxis, { kind: "model-edge" }>,
  right: Extract<RevolveAxis, { kind: "model-edge" }>,
) {
  if (left.reference.featureId !== right.reference.featureId) return false
  if (left.reference.semanticRole && right.reference.semanticRole) {
    return left.reference.semanticRole === right.reference.semanticRole
  }
  if (left.reference.lineageToken && right.reference.lineageToken) {
    return left.reference.lineageToken === right.reference.lineageToken
  }
  return canonicalJson(left.reference.signature) === canonicalJson(right.reference.signature)
}

function idleModelWorkspace(props: EditorWorkspaceProps) {
  return props.activeTool === null && props.activeSketchTool === null && props.workspace === "model"
}

function useModelFeaturePicking(props: EditorWorkspaceProps) {
  const idleEdges = useModelEdgeSelection({
    controller: props.controller,
    enabled: idleModelWorkspace(props),
    selected: props.selectedModelEdges ?? null,
    hiddenFeatureIds: props.hiddenFeatureIds,
    visibility: props.partVisibility?.overrides,
    onToggle: props.onModelEdgeToggle,
    onChange: props.onModelEdgeSelectionChange,
  })
  const holePicking = useHolePointPicking(props.controller, props.activeTool, props.hiddenSketchIds)
  const patternPathPicking = usePatternPathPicking(
    props.controller,
    props.activeTool,
    props.hiddenSketchIds,
  )
  const edgeTreatmentPicking = useEdgeTreatmentPicking(
    props.controller,
    props.activeTool,
    props.hiddenFeatureIds,
  )
  const shellPicking = useShellFacePicking(
    props.controller,
    props.activeTool,
    props.hiddenFeatureIds,
  )
  return {
    holePicking,
    patternPathPicking,
    edgeTreatmentPicking,
    shellPicking,
    edgeSelection: props.modelEdgeSelectionEnabled ? undefined : idleEdges?.edgeSelection,
    viewportContext:
      [holePicking, patternPathPicking, edgeTreatmentPicking, shellPicking]
        .map(({ viewportContext }) => viewportContext)
        .find((context) => context !== undefined) ??
      (props.modelEdgeSelectionEnabled ? idleEdges : undefined),
  }
}

function useHistorySourcePreview(props: EditorWorkspaceProps) {
  const snapshot = props.controller.report?.snapshot
  const [profile, setProfile] = useState<SketchProfileSelector | null>(null)
  const enabled = idleModelWorkspace(props)
  useEffect(() => {
    setProfile(null)
  }, [props.activeTool, props.activeSketchTool, props.workspace, snapshot?.id, snapshot?.revision])
  return { profile: enabled ? profile : null, onPreview: enabled ? setProfile : undefined }
}

function useWorkspaceFeaturePreview(
  props: EditorWorkspaceProps,
  review: ReturnType<typeof automationReviews.getSnapshot>,
) {
  const draftPresentation = useSyncExternalStore(
    automationReviews.subscribe,
    automationReviews.getDraftViewportSnapshot,
    automationReviews.getDraftViewportSnapshot,
  )
  const { featurePreview: formPreview, setPreviewFeature } = useEditorFeaturePreview(
    props.controller,
    props.activeTool,
  )
  const [manipulatorCandidate, setManipulatorCandidate] = useState<Readonly<{
    tool: ActivePartDesignTool | null
    feature: FeatureRecord
  }> | null>(null)
  const activeTool = props.activeTool
  const acknowledgeExtrusionDistance = props.actions.acknowledgeExtrusionDistance
  const acknowledgeRevolveAngle = props.actions.acknowledgeRevolveAngle
  const onFeaturePreviewChange = useCallback(
    (feature: FeatureRecord | null) => {
      setPreviewFeature(feature)
      if (feature) {
        // Preview invalidation must not detach the active gesture during the form debounce.
        setManipulatorCandidate({ tool: activeTool, feature })
        acknowledgeExtrusionDistance(feature.id)
        acknowledgeRevolveAngle(feature.id)
      }
    },
    [acknowledgeExtrusionDistance, acknowledgeRevolveAngle, activeTool, setPreviewFeature],
  )
  const manipulatorFeature =
    manipulatorCandidate?.tool === activeTool ? manipulatorCandidate.feature : null
  const featurePreview: ReturnType<typeof useFeaturePreview> =
    automationDraftViewportPreview(
      review,
      props.controller.report?.snapshot ?? null,
      props.activeTool || props.activeSketchTool ? null : draftPresentation,
    ) ?? formPreview
  return { featurePreview, manipulatorFeature, onFeaturePreviewChange }
}

export function EditorWorkspace(props: EditorWorkspaceProps) {
  const documentId = props.controller.report?.snapshot.id
  useEffect(
    () => () => {
      if (documentId) getProjectRuntime(documentId)?.clearAssistantCheckpointPreview()
    },
    [documentId],
  )
  useEffect(() => {
    if (
      documentId &&
      props.controller.assistantCheckpointPresentation &&
      (props.activeTool || props.activeSketchTool)
    )
      getProjectRuntime(documentId)?.clearAssistantCheckpointPreview()
  }, [
    documentId,
    props.activeSketchTool,
    props.activeTool,
    props.controller.assistantCheckpointPresentation,
  ])
  return (
    <SurfaceTexturePreviewProvider active={props.activeTool?.kind === "surface-texture"}>
      <EditorWorkspaceContent {...props} commands={props.commands ?? []} />
    </SurfaceTexturePreviewProvider>
  )
}

function useHistoryInsertionWorkspaceProps(fullProps: EditorWorkspaceProps) {
  const insertionReport = useMemo(
    () => historyInsertionContext(fullProps.controller).report,
    [fullProps.controller.report, fullProps.controller.historyInsertion],
  )
  return {
    ...fullProps,
    controller:
      insertionReport === fullProps.controller.report
        ? fullProps.controller
        : { ...fullProps.controller, report: insertionReport },
  }
}

function useWorkspaceProfileActions(
  activeTool: EditorWorkspaceProps["activeTool"],
  featureProfileSelection: ReturnType<typeof useProfileFeatureSelection>,
  revolveAxisSelection: ReturnType<typeof useRevolveAxisSelection>,
  revolveSelectionPurpose: ReturnType<typeof useRevolveSelectionPurpose>,
) {
  const selectingExtrusion =
    activeTool?.kind === "create-extrusion" || activeTool?.kind === "edit-extrusion"
  const selectingRevolve =
    activeTool?.kind === "create-revolve" || activeTool?.kind === "edit-revolve"
  const selectFeatureProfile = useCallback(
    (profile: SketchProfileSelector, intent: ViewerSketchProfileSelectionIntent) => {
      const previousProfile = featureProfileSelection.value[0] ?? null
      const nextProfiles = nextProfileFeatureSelection(
        featureProfileSelection.value,
        profile,
        selectingExtrusion ? "toggle" : intent,
        selectingExtrusion,
      )
      featureProfileSelection.setValue(nextProfiles)
      if (!nextProfiles) return false
      if (!selectingRevolve) return true
      const nextAxis = revolveAxisAfterProfileSelection(
        revolveAxisSelection.value,
        previousProfile,
        nextProfiles[0] ?? profile,
      )
      if (nextAxis) revolveAxisSelection.setValue(nextAxis)
      revolveSelectionPurpose.setValue("axis")
      return true
    },
    [
      featureProfileSelection,
      selectingExtrusion,
      selectingRevolve,
      revolveAxisSelection,
      revolveSelectionPurpose,
    ],
  )
  const removeFeatureProfile = useCallback(
    (profile: SketchProfileSelector) => {
      featureProfileSelection.setValue(
        featureProfileSelection.value.filter(
          (candidate) => !profileSelectorsEqual(candidate, profile),
        ),
      )
    },
    [featureProfileSelection],
  )
  const clearFeatureProfiles = useCallback(
    () => featureProfileSelection.setValue([]),
    [featureProfileSelection],
  )
  return { selectFeatureProfile, removeFeatureProfile, clearFeatureProfiles }
}

function useTaskManipulatorBinding<T>(
  tool: ActivePartDesignTool | null,
  revision: number | undefined,
) {
  const [binding, setBinding] = useState<{
    tool: ActivePartDesignTool | null
    revision: number | undefined
    value: T | null
  } | null>(null)
  const onChange = useCallback(
    (value: T | null) => setBinding({ tool, revision, value }),
    [tool, revision],
  )
  return {
    value: binding?.tool === tool && binding.revision === revision ? binding.value : null,
    onChange,
  }
}

function useWorkspaceFeatureSelection(props: EditorWorkspaceProps) {
  const snapshot = props.controller.report?.snapshot
  const featureProfileSelection = useProfileFeatureSelection(props.activeTool, snapshot)
  const revolveAxisSelection = useRevolveAxisSelection(props.activeTool, snapshot)
  const revolveSelectionPurpose = useRevolveSelectionPurpose(props.activeTool)
  const revolveAxisCandidates = useRevolveAxisCandidates(
    props.controller,
    props.activeTool,
    featureProfileSelection.value[0] ?? null,
    props.hiddenFeatureIds,
    revolveAxisSelection.value,
  )
  const featureProfileHiddenSketchIds = useMemo(
    () => (snapshot ? ineligibleProfileSketchIds(snapshot, props.activeTool) : []),
    [props.activeTool, snapshot],
  )
  const { selectFeatureProfile, removeFeatureProfile, clearFeatureProfiles } =
    useWorkspaceProfileActions(
      props.activeTool,
      featureProfileSelection,
      revolveAxisSelection,
      revolveSelectionPurpose,
    )
  return {
    featureProfileSelection,
    revolveAxisSelection,
    revolveSelectionPurpose,
    revolveAxisCandidates,
    featureProfileHiddenSketchIds,
    selectFeatureProfile,
    removeFeatureProfile,
    clearFeatureProfiles,
  }
}

function useWorkspaceManipulatorBindings(props: EditorWorkspaceProps) {
  const snapshot = props.controller.report?.snapshot
  const kind = props.activeTool?.kind
  const placementBinding = useTaskManipulatorBinding<PlacementManipulator>(
    props.activeTool,
    snapshot?.revision,
  )
  const splitBinding = useTaskManipulatorBinding<SplitManipulator>(
    props.activeTool,
    snapshot?.revision,
  )
  return {
    placementBinding,
    splitBinding,
    placement:
      kind === "create-placement" || kind === "edit-placement" ? placementBinding.value : null,
    split: kind === "create-split" || kind === "edit-split" ? splitBinding.value : null,
  }
}

function idleModelViewportAvailable(
  props: EditorWorkspaceProps,
  review: ReturnType<typeof automationReviews.getSnapshot>,
) {
  return idleModelWorkspace(props) && !review && !props.controller.assistantCheckpointPresentation
}

function eligibleEmptyModelCommands(commands: readonly ResolvedEditorCommand[], enabled: boolean) {
  if (!enabled) return []
  return commands.filter(
    ({ descriptor, eligibility }) =>
      eligibility.enabled &&
      (descriptor.id === editorCommandIds.createSketch ||
        descriptor.id === editorCommandIds.createBox),
  )
}

function revealForSurface<T extends { destination?: "browser" | "timeline" }>(
  request: T | null,
  surface: "browser" | "timeline",
) {
  return request && (request.destination ?? "browser") === surface ? request : null
}

function ProfileSelectionLimit({ visible }: { visible: boolean }) {
  const t = useTranslations("app.shell.taskPanel")
  if (!visible) return null
  return (
    <p role="status" className="px-3 py-2 text-sm text-muted-foreground">
      {t("profileSelectionLimit", {
        profiles: MAX_SKETCH_PROFILE_SET_PROFILES,
        entities: MAX_SKETCH_PROFILE_SET_BOUNDARY_ENTITIES,
      })}
    </p>
  )
}

function EditorWorkspaceContent(
  fullProps: EditorWorkspaceProps & { commands: readonly ResolvedEditorCommand[] },
) {
  const [revealRequest, setRevealRequest] = useState<HistoryRevealRequest | null>(null)
  const revealFeature = (featureId: FeatureId, destination: "browser" | "timeline" = "browser") =>
    setRevealRequest((previous) => ({
      featureId,
      destination,
      sequence: (previous?.sequence ?? 0) + 1,
    }))
  const revealHistoryItem = (historyItem: HistoryItemRef) =>
    setRevealRequest((previous) => ({
      historyItem,
      destination: "timeline",
      sequence: (previous?.sequence ?? 0) + 1,
    }))
  const props = useHistoryInsertionWorkspaceProps(fullProps)
  const review = useSyncExternalStore(
    automationReviews.subscribe,
    automationReviews.getSnapshot,
    automationReviews.getSnapshot,
  )
  const idleViewport = idleModelViewportAvailable(props, review)
  const {
    holePicking,
    patternPathPicking,
    edgeTreatmentPicking,
    shellPicking,
    viewportContext,
    edgeSelection,
  } = useModelFeaturePicking(props)
  const taskPanelT = useTranslations("app.shell.taskPanel")
  const preview = useWorkspaceFeaturePreview(props, review)
  const { featurePreview, manipulatorFeature } = preview
  const { placementBinding, splitBinding, placement, split } =
    useWorkspaceManipulatorBindings(props)
  const historySourcePreview = useHistorySourcePreview(props)
  const {
    featureProfileSelection,
    revolveAxisSelection,
    revolveSelectionPurpose,
    revolveAxisCandidates,
    featureProfileHiddenSketchIds,
    selectFeatureProfile,
    removeFeatureProfile,
    clearFeatureProfiles,
  } = useWorkspaceFeatureSelection(props)
  return (
    <SketchProjectionProvider>
      <ViewportContextMenu
        controller={props.controller}
        commands={fullProps.commands}
        actions={props.actions}
        enabled={idleViewport}
        selectedBody={props.selectedBody}
        selection={props.selection}
        partVisibility={props.partVisibility}
        hiddenFeatureIds={props.hiddenFeatureIds}
        onReveal={revealFeature}
      >
        <ReferencePickProvider
          controller={props.controller}
          activityKey={
            !review && props.activeTool && !props.activeSketchTool
              ? taskPanelActivityKey(props, review)
              : null
          }
          editingFeatureId={props.activeTool ? (activeFeatureId(props.activeTool) ?? null) : null}
          hiddenFeatureIds={props.hiddenFeatureIds}
          partVisibilityOverrides={props.partVisibility?.overrides}
        >
          <WorkspacePanels
            taskPanelActive={taskPanelActivityKey(props, review) !== null}
            revealTreeRequest={revealForSurface(revealRequest, "browser")?.sequence}
            allowTransparency={props.workspace !== "variables"}
            left={
              <EditorModelTree
                surface="browser"
                revealRequest={revealRequest}
                onRevealFeature={revealFeature}
                onRevealHistoryItem={revealHistoryItem}
                props={fullProps}
                profilePreview={historySourcePreview.profile}
                onProfilePreview={historySourcePreview.onPreview}
              />
            }
            bottom={
              <EditorModelTree
                surface="timeline"
                revealRequest={revealRequest}
                onRevealFeature={revealFeature}
                onRevealHistoryItem={revealHistoryItem}
                props={fullProps}
                profilePreview={historySourcePreview.profile}
                onProfilePreview={historySourcePreview.onPreview}
              />
            }
            right={
              <WorkspaceTaskPanel
                activeTaskKey={taskPanelActivityKey(props, review)}
                autoExpandActiveTask={!props.activeSketchTool && !props.activeSketchId}
                collapseLabel={taskPanelT("collapsePanel")}
                expandLabel={taskPanelT("expandPanel")}
              >
                <ProfileSelectionLimit visible={featureProfileSelection.requiresSubset} />
                <EditorTaskPanel
                  preview={preview}
                  holePicking={holePicking}
                  patternPathPicking={patternPathPicking}
                  edgeTreatmentPicking={edgeTreatmentPicking}
                  shellPicking={shellPicking}
                  featureProfileSelections={featureProfileSelection.value}
                  onFeatureProfileRemove={removeFeatureProfile}
                  onFeatureProfilesClear={clearFeatureProfiles}
                  onPlacementManipulatorChange={placementBinding.onChange}
                  onSplitManipulatorChange={splitBinding.onChange}
                  onRevolveAxisChange={revolveAxisSelection.setValue}
                  onRevolveSelectionPurposeChange={revolveSelectionPurpose.setValue}
                  props={props}
                  revolveAxisCandidates={revolveAxisCandidates}
                  revolveAxisSelection={revolveAxisSelection.value}
                  revolveSelectionPurpose={revolveSelectionPurpose.value}
                  review={review}
                />
              </WorkspaceTaskPanel>
            }
          >
            <EditorContent
              historyProfilePreview={historySourcePreview.profile}
              featureSelectionContext={viewportContext}
              edgeSelection={edgeSelection}
              featureProfileHiddenSketchIds={featureProfileHiddenSketchIds}
              featureProfileSelections={featureProfileSelection.value}
              featurePreview={featurePreview}
              manipulatorFeature={manipulatorFeature}
              placementManipulator={placement}
              splitManipulator={split}
              onFeatureProfileChange={selectFeatureProfile}
              onRevolveAxisChange={revolveAxisSelection.setValue}
              props={{
                ...props,
                commands: eligibleEmptyModelCommands(fullProps.commands, idleViewport),
              }}
              revolveAxisCandidates={revolveAxisCandidates}
              revolveAxisSelection={revolveAxisSelection.value}
              revolveSelectionPurpose={revolveSelectionPurpose.value}
            />
          </WorkspacePanels>
        </ReferencePickProvider>
      </ViewportContextMenu>
      <VariablesDialog
        controller={props.controller}
        open={props.workspace === "variables"}
        onOpenChange={(open) => {
          if (!open) props.actions.switchWorkspace("model")
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault()
          document.querySelector<HTMLElement>('[data-workspace="variables"]')?.focus()
        }}
      />
    </SketchProjectionProvider>
  )
}

function taskPanelActivityKey(
  props: EditorWorkspaceProps,
  review: ReturnType<typeof automationReviews.getSnapshot>,
) {
  if (review) return `automation-review:${review.id}`
  if (props.activeSketchTool) {
    return props.activeSketchTool.kind === "edit-sketch"
      ? `sketch:${props.activeSketchTool.sketchId}`
      : `sketch:${props.activeSketchTool.kind}`
  }
  if (props.activeSketchId) return `sketch:${props.activeSketchId}`
  if (props.activeTool) {
    return `feature:${props.activeTool.kind}:${activeFeatureId(props.activeTool) ?? "create"}`
  }
  return props.workspace === "variables" ? "variables" : null
}

function taskPanelMeasurementSelection(props: EditorWorkspaceProps) {
  const selected = selectedMeasurementBodyForTaskPanel(props)
  return {
    selectedFeatureId: selected.featureId,
    selectedFace: props.selection,
    ...(selected.outputRole === undefined ? {} : { selectedOutputRole: selected.outputRole }),
  }
}
function taskPanelRevolveAxisLabel(
  selection: RevolveAxis | null,
  candidates: readonly RevolveAxisCandidate[],
) {
  return selection
    ? candidates.find(({ axis }) => revolveAxisIntentsMatch(axis, selection))?.label
    : undefined
}
