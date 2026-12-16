# Design and UX Guidelines

## Purpose

This document is the implementation contract for VibeShape's product design and interaction behavior. It governs the application shell, project library, modeling tools, sketcher, print workflow, empty states, errors, and accessibility.

The objective is not to make CAD look like a consumer dashboard. The objective is to make exact modeling **predictable, inspectable, reversible, and fast to operate** without hiding geometry failures or local-storage risks.

Normative terms follow the definitions in the [documentation overview](../README.md): **MUST**, **SHOULD**, and **MAY**.

## Product Experience Principles

1. **The model is the focus.** The viewport receives the largest area and the strongest visual hierarchy. Chrome recedes until it is needed.
2. **Design intent stays visible.** Features, references, dimensions, solver state, and rebuild failures are inspectable instead of being hidden behind direct manipulation.
3. **Preview before commit.** A modeling command shows its effect before it creates one atomic undo entry.
4. **Failure is explicit and recoverable.** VibeShape never silently repairs topology, discards parameters, or replaces geometry with a guessed result.
5. **One command, many entry points.** Toolbar, menu, context menu, command palette, and shortcut invoke the same application command and eligibility rules.
6. **Local state is described honestly.** Local autosave and explicit project-file exports are separate facts. Explain storage scope in Projects and Help; autosave is not presented as backup.
7. **Precision beats decoration.** Motion, color, icons, and spacing communicate state and hierarchy; they do not decorate empty space.
8. **Expert speed does not remove beginner clarity.** Frequent commands are compact and keyboard-friendly, while labels, previews, constraints, and diagnostics remain understandable.
9. **Accessibility is structural.** Keyboard behavior, focus, names, status announcements, zoom, and non-color cues are designed with the component, not added after it.
10. **Progressive disclosure protects the core workflow.** Default panels show the parameters needed to finish the current task; advanced controls remain discoverable without dominating the form.
11. **Spatial work stays spatial.** Geometry selection, inference, preview, dimension placement, constraint application, and direct modification complete in the viewport. Panels provide exact alternatives, diagnostics, and advanced parameters without interrupting the pointer workflow.

## Experience Targets

| Outcome | Product target |
|---|---|
| First useful result | A new user creates and exports the reference bracket in under 15 minutes without external documentation |
| Command predictability | Apply commits once; Cancel and `Escape` leave the document unchanged |
| Error recovery | Invalid operations preserve inputs and selections and provide at least one relevant next action |
| Keyboard coverage | The complete reference-bracket flow is possible without a pointer, except free-form sketch drawing |
| Local-first clarity | Users can tell whether work is only in browser storage or also exported as a file |
| Rebuild transparency | A failed or ambiguous downstream feature identifies its owner and affected dependents |
| Responsiveness | Pointer, keyboard, and camera input remain responsive while geometry work runs in the worker |
| Accessibility | Application chrome targets WCAG 2.2 AA and follows applicable ARIA Authoring Practices patterns |

These are acceptance targets, not marketing claims. They require task testing and automated coverage before release.

## Information Architecture

### Stable Application Regions

The desktop authoring shell has seven persistent regions:

| Region | Responsibility | Must not contain |
|---|---|---|
| Application bar | Project identity, save/export state, undo/redo, global commands | Feature-specific parameter forms |
| Command toolbar | High-frequency creation, modeling, view, and analysis commands | Project settings or destructive project actions |
| Model tree | Authored parts, terminal bodies, sketches, visibility, object selection | Feature chronology or log output |
| Feature history | Ordered operations, edit/insertion point, suppression, dependencies, feature diagnostics | Object organization or unrelated undo checkpoints |
| Viewport | Geometry, selections, sketching, dimensions, manipulators, transient previews | Long-form diagnostics or settings forms |
| Task panel | Active command parameters, properties, contextual help, diagnostics | Global navigation or the primary path for spatial selection and annotation placement |
| Status bar | Units, selection filter, solver/rebuild state, progress summary | Primary actions or critical errors that require a decision |

The active command may change the task panel and viewport overlays, but it MUST NOT move global project actions or silently replace the model tree.

An idle workspace has no onboarding task panel: Create sketch and the modeling toolbar are the starting actions. The viewport reclaims the task panel's width or compact-sheet height until a task or saved-sketch selection needs parameters. Automatic hiding preserves the saved panel width and collapse preference, mounted viewport, and active form. A toolbar menu with exactly one remaining command becomes that command's direct icon, with the same accessible name, prerequisites, shortcut, and handler.

Model-tree and task windows fit their content height up to the available workspace height. When
content exceeds that limit, the body scrolls while the heading and lifecycle footer remain visible,
except in [short task windows](#short-task-windows) that cannot fit a usable body beside the footer.
AI chat overlays the full-size viewport, like the model tree and task panel. Opening or closing
chat MUST NOT resize, shift, or remount the viewport canvas. On desktop, chat stays anchored to the
right edge of the workspace, below the command toolbar and above History; an active compact
parameter window opens beside it without moving chat. Toolbar, History, and status span the full
workspace width. Opening chat does not reduce the width used to choose the task panel presentation.
The grid marks left, right, and bottom placement regions, each accepting multiple elements.
Element settings determine placement: full-height elements take a separate side column, while
content-sized elements stack by their measured size and continue in another column when necessary.
Opening, closing, or redistributing elements preserves their mounted content and active drafts.
Clicking a model-tree, task, or chat heading folds its card to the heading; clicking again restores
it. The title is a keyboard-operable button with expanded state. Header actions remain independent,
and folding preserves fields, scroll positions, chat drafts, and connections.
The toolbar, History, status, and viewport controls remain usable alongside occupied regions.
Below 640 CSS px, chat uses its configured lower placement. Folding also shrinks its grid slot to
the heading height, returning the remaining space to the workspace. While that unfolded lower sheet
is shown, operational notifications stack at the top so they never cover its Send or session actions. Width preferences and resizing remain
independent of content height.

### Primary Workspaces

VibeShape uses explicit workspaces rather than hidden modes:

- **Model** — feature creation, body operations, inspection, and measurements
- **Sketch** — sketch geometry, constraints, dimensions, and solver state
- **Print** — print orientation, build-volume context, checks, report, and export

Entering a workspace changes the visible tools and task-panel content. The application bar, project identity, save state, model tree, and escape behavior remain stable. Workspace changes MUST be announced visually and programmatically.

### Default Desktop Geometry

The target reference canvas is 1440 × 900 CSS px. The supported authoring minimum is 1024 × 720 CSS px.

| Element | Default | Allowed range |
|---|---:|---:|
| Application bar | 40 px | 40–44 px |
| Command toolbar | 36 px | One row of 32 px controls with equal space above and below |
| Status bar | 24 px | 24–28 px |
| Model tree | 240 px | 200–420 px |
| Task panel | 320 px | 280–480 px |
| Side-panel background opacity | 94% | 0–100%; compact sheets stay opaque |
| Feature history | One bottom row on desktop, with 32 px operation slots | Details uses 192 px cards with 24 px control and source rows; each source link shares a row with its link marker. Diagnostics may expand the card. Metadata uses tooltips; source links stay interactive |
| Panel resize hit area | 8 px | At least 8 px |

Panel sizes are user preferences. Double-clicking a separator restores its default. The thin resize separator has an equivalent keyboard path plus labeled collapse and reset controls that meet the pointer-target baseline. Edge pixels are never the only resize or restore mechanism.

The sketch toolbar keeps the same height as the model toolbar. Its scrollable row hides the native scrollbar and fades only the edges with additional tools. Wheel, trackpad and keyboard navigation must reach every control without reducing the 32 × 32 px pointer targets. AI chat reserves its own region beneath the application bar; the toolbar, History, status bar, and work panels fit beside it.

Long tool menus (more than six commands) open a bounded searchable picker. Search retains command
icons, shortcuts, active state, and prerequisite explanations, and invokes the same registered
command. Arrow Down opens the picker from its toolbar trigger; Escape restores focus. The compact
model toolbar uses this picker for its complete command set. Smaller menus remain conventional
menus, and a single remaining command stays a direct action.

The model browser supports name/type search across Parts, unowned bodies, sketches, planes, and
History operations. Results include source paths to distinguish repeated names and use the existing
selection and preselection handlers. The search field is the only control above the tree; names and
types are matched through the query. Origin planes use their existing selection action. An explicit notice
identifies selected items outside the result set. Clearing search restores the mounted tree and its
collapse state. Search does not change History insertion eligibility or object identity.

Reference fields retain their graphical pick action and provide a searchable list alternative.
Searchable fields also cover assembly definitions/occurrences/frame bindings, metric thread presets,
FDM tool/sketch/body choices, and analytical measurement elements. Shown provenance and keywords
participate in search. The list is height-bounded, supports keyboard selection and Escape, and keeps
native form validity/submission behavior. Single-choice modes such as result operation, FDM axis, hole direction, extent and measurement
point share an adaptive control. A row of radio buttons sits beside the label or uses the full
panel width. When the complete row cannot fit, a dropdown preserves the current choice.
Independent options use switches. Lists of selectable faces, edges and points keep checkboxes. Direct geometry picking for measurement
elements and assembly frame bindings remains a separate workflow limitation.

The application bar's **Workspace layout settings** popover provides independent model-tree and task-panel width, visibility, and background-opacity controls, plus **Reset layout**. Pointer and keyboard resizing use the shared `react-resizable-panels` adapter; separators provide an 8 px hit area. Widths are saved after interactive resizing, not on every pointer movement. A versioned, validated local-storage preference record survives document switches and reloads, but is not part of project history or exported files. Unavailable storage falls back to in-memory preferences.

Panels are opaque by default. On desktop, explicitly lowering a panel's background opacity reveals the same 3D/sketch viewport beneath it; text, inputs, buttons, and focus indicators remain opaque. This is a user-controlled visibility option, not a decorative glass treatment. View controls stay inset into the unobscured central region, and panel interactions never fall through to the model. Resizing, hiding, and changing opacity preserve the mounted viewport and task form. Below 1024 px, the task panel remains the existing bottom sheet and both panel backgrounds stay opaque; desktop task width/visibility and opacity preferences are retained for the return to desktop.

The Variables workspace keeps opaque panels so table controls cannot be covered. The rendered orientation axes follow the same horizontal and bottom safe-area offsets as their DOM legend; observing that display-only offset schedules a redraw without replacing meshes, changing the camera, or rebuilding geometry.

Task-panel forms MUST fit the 280 px minimum without horizontal scrolling. Grid, fieldset, and flex descendants use explicit `min-width: 0`; long semantic selections and graphical-pick prompts truncate visually while retaining their complete accessible name and tooltip.

At widths below 1024 px, VibeShape MAY offer view, inspect, and export behavior, but it does not promise full authoring. It MUST explain the limitation instead of rendering an unusable compressed editor.

## Visual Design System

### Overall Direction

- Use the shadcn/ui `new-york` direction with Radix primitives.
- Ship dark, light, and system themes; dark is the initial default for the CAD workspace, not a hard-coded requirement.
- Use neutral or zinc foundational surfaces with one restrained primary accent.
- The viewport fills the editor below the application bar and above the status bar, including the space beneath the command toolbar, model browser, task panel, History, and their gutters. These tools float over the same mounted canvas. AI chat occupies a separate right grid column: opening it narrows the complete editor, including the command toolbar, History, and status bar, without covering the canvas or discarding task inputs.
- Present the command toolbar, model browser, task panel, assistant, and History as separate working regions with 8 px gutters, subtle borders, and 10 px corners. Keep internal controls compact and avoid nested cards. Resize gutters retain their full 8 px hit area and show their accent on hover, keyboard focus, and drag.
- Do not use glassmorphism, large gradients, ornamental shadows, animated backgrounds, or oversized marketing typography in the editor.
- Use elevation only for temporary layers such as menus, popovers, tooltips, dialogs, and drag previews.
- Preserve the same semantic hierarchy in both themes; dark mode is not an inverted afterthought.

### Spacing and Density

Use a 4 px base grid. Default editor spacing is compact:

| Token | Value | Use |
|---|---:|---|
| `space-1` | 4 px | Icon-to-label gap, dense internal separation |
| `space-2` | 8 px | Control groups and compact padding |
| `space-3` | 12 px | Form-row and panel-section gap |
| `space-4` | 16 px | Panel padding and major group separation |
| `space-6` | 24 px | Empty states and dialogs only |

Do not mix comfortable dashboard spacing into the editor. A settings or onboarding screen MAY use a more comfortable density, but a single page must not switch density arbitrarily.

Forms in dialogs, settings, and task panels MUST preserve a common label/control column boundary
across their sections. Inline actions belong inside the control column; placing a button beside
an entire field must not narrow that row's grid or shift its control to the left. Long values,
help, validation, disabled states, theme changes, and 200% zoom must preserve this alignment.

Pointer targets MUST be at least 24 × 24 CSS px or have the spacing required by WCAG 2.2. Primary toolbar targets SHOULD be 32 × 32 px. A later touch-authoring mode MUST use at least 44 × 44 px targets and cannot be created by simply scaling the desktop shell.

Button sizing is owned by the shared `Button` primitive:

| Context | Text action | Icon action |
|---|---|---|
| Application bar, toolbar, viewport controls, forms, dialogs, and primary actions | `default` / `sm`: 32 px high, 12 px horizontal padding, 14 px text | `icon` / `icon-sm`: 32 × 32 px, 16 px icon |
| Panel-header actions, browser group headings, dense list and History rows, status bar, and inline sketch editors | `xs`: 24 px high, 12 px text | `icon-xs`: 24 × 24 px, 12 px icon |
| Multiline selection rows and visual library tiles | `content`: natural height, at least 32 px, wrapping text | Use the ordinary icon action beside the content |

Actions in the same group MUST use the same size tier. Text length determines width; it must not
determine height or icon scale. Feature compositions MUST NOT override button height, square size,
font size, or internal padding to create another density. Structural widths, alignment, indentation,
and selection state remain owned by the composition. Content actions may grow with their content;
ordinary actions retain their height when disabled or pending. Spatial constraint glyphs retain
their geometry-driven annotation placement and double-click editing contract. The `sm` and `icon-sm` names are
compatibility aliases for the standard tier, not additional densities.

The model browser uses 24 px group headings with 12 px medium labels, and 32 px object rows with
14 px labels for origin planes, authored datum planes, parts and sketches. Search, group, object, and
visibility icons use the same 16 px box. The owning row paints
selection across labels and trailing controls; child hover fills must not mask that state. Compact chronological History retains its separate density.

### Typography

- Use the bundled system UI stack initially; CAD operation must not depend on network fonts.
- Default editor text is 13 px with a 18 px line height.
- Window and dialog titles use 16 px semibold text with a 24 px line height and no decorative icons. The compact floating workspace windows (model tree, task panel, and AI chat) use 14 px semibold titles with a 20 px line height. Section headings use 12 px medium text. Dialog body text remains 14 px.
- Show the active project name only in the top project navigation; panel headings identify their purpose without repeating that name.
- Application and dialog titles use the same 16 px size; large display headings do not belong in the editor.
- Labels use sentence case. Do not use all caps for navigation or section headings.
- Numeric fields use tabular numerals. Monospace is reserved for expressions, IDs, file diagnostics, and command shortcuts.
- Never communicate hierarchy only through font size; combine weight, spacing, and region structure.
- Text MUST remain usable at 200% browser zoom without clipped labels or unreachable controls.

### Radius, Borders, and Shadows

- Use a 4 px radius for controls and an 8 px radius for panels, toolbars, menus and dialogs. Switches use a round thumb on a pill-shaped track.
- Pills are reserved for compact statuses, filters, or segmented choices; ordinary buttons are not pills.
- One-pixel semantic borders define panel and control boundaries.
- Focus rings are independent of borders and remain visible against adjacent surfaces.
- Working panels, toolbars and their controls have no ambient shadow. Menus, popovers and dialogs share the overlay shadow token.

### Color and Semantic State

Every color is assigned through a semantic token. Foundational UI surfaces MUST NOT use ad hoc palette classes or hex values.

| Meaning | Required redundant cue |
|---|---|
| Selected | Strong outline or fill plus selected semantics |
| Hover preselection | Distinct outline style and cursor change |
| Fully constrained | Lock icon or explicit label plus line style |
| Under-constrained | Degrees-of-freedom label or icon plus line style |
| Conflict/error | Error icon, text, and affected-entity marker |
| Warning | Warning icon and text |
| Suppressed feature | Strikethrough or suppression icon plus reduced emphasis |
| Stale/rebuilding | Spinner or progress state plus text |
| Hidden body | Visibility icon state and tree styling |

Text contrast MUST meet WCAG 2.2 AA: at least 4.5:1 for normal text and 3:1 for large text. Essential non-text controls and state boundaries target at least 3:1 against adjacent colors. Color alone never identifies solver, selection, validity, axis, or diagnostic state.

The X, Y, and Z axes may use conventional red, green, and blue, but every axis MUST also carry its letter and a distinct orientation.

### Icons

- Use a consistent 20 px optical size for operation and action icons, with 16 px icons in the smallest 24 px controls. CAD glyphs use clear solids, profiles, and operation direction cues on the same 24-unit grid.
- An icon represents one concept everywhere; do not reuse it for unrelated commands.
- Icon-only buttons require an accessible name and a tooltip that includes the command name and shortcut.
- Stable high-frequency actions in the application bar and command toolbar use icon-only controls instead of repeating the same label beside the icon. A task-panel command header may use the established compact Cancel and Accept icons when both have localized accessible names and tooltips. Parameter actions, destructive confirmation, menus, and unfamiliar one-off actions retain visible text when the label carries essential meaning.
- Do not put icons on every menu item. Use them when they improve scanning or encode a stable command family.
- Destructive actions do not become safe merely because they use a red icon.
- CAD application and shared-control icons use the [source-owned colored family](icon-design.md), its shared optical sizing and its 256 x 256 master canvas.

## Viewport Design

### Visual Priority

- The viewport background is quiet and uniform. A subtle gradient is permitted only if it improves depth perception and passes selection-contrast tests.
- Geometry shading, edges, selection, preview, and diagnostics have separate render layers and semantic tokens.
- Tool-result previews use opaque shaded faces and depth-tested edges so shape changes stay readable against the grid. Translucency is reserved for explicit change highlights, reference geometry, and source-selection ghosts; preview geometry remains uncommitted.
- Display-level tessellation is never presented as exact geometry in text or export behavior.
- Grid density adapts to zoom and fades between steps; it must not shimmer or dominate faces.
- Origin planes, axes, section planes, and print build volume remain individually togglable.
- The orientation widget has text alternatives and matching commands in the View menu and command palette.

### Selection and Preselection

- Hover provides preselection before click whenever hit testing is available.
- Selection highlights the exact subshape and identifies its type in the status area or selection summary.
- Hovering or keyboard-focusing a visible feature-tree row preselects its related current visible body outputs in the 3D viewport, including subsequent placements. Selecting History rows uses those same current outputs. Activating a row opens edit and highlights the feature's editable result until the task closes.
- Extrude and Revolve source references use compact sketch-icon/name links with a visual connector instead of prose such as “Profile from Sketch 1”. Hover or keyboard focus highlights the exact consumed region and its source History row while idle. Multi-profile inputs expose each region separately. A hidden source sketch is revealed only for the preview and returns to its prior visibility afterward; stale selectors fail closed. Click locates, focuses and opens the source sketch through its ordinary History action, including edit-point rollback and existing draft guards; Finish sketch or Cancel exits that editor. Escape during source preview returns focus to the consuming feature. Full source identity and dependency details remain accessible in tooltips. Active tools retain their own picking authority; source navigation follows the same tool-switch guard as a direct History-row activation.
- Feature-level tree highlighting, command preview, and face selection are separate render layers. Idle History highlighting follows body-consuming operations to visible results instead of reviving historical geometry at an obsolete position. Active editing retains its historical or unsaved candidate geometry; hidden outputs never reappear through highlighting.
- Empty-space click clears selection unless an active command defines a different, visible behavior.
- Additive and range selection conventions are platform-aware and documented in shortcut help.
- The active selection filter is always visible when it restricts results.
- A rejected click explains the required entity type without opening a modal.
- Selection never changes because a rebuild guessed a topological match. Ambiguous references enter repair UX.
- Tiny or occluded entities remain reachable through a bounded candidate list or cycle-selection command.
- A feature task that consumes geometry keeps its current semantic selection visible and replaceable in the viewport. The task panel reports the selection and may activate a selection target, but it MUST NOT become a separate dropdown-only source of spatial intent. Multi-input commands such as Revolve expose one active graphical target at a time, use pressed state plus readable value labels to distinguish Profile from Axis, and return to the next required target after a successful pick.

### Camera and Navigation

History reveals a selected entry once when the explicit selection changes. Manual horizontal scrolling
MUST survive unrelated report, hover, panel and transcript updates. Re-expanding a selected row does
not authorize a new scroll to it.

**Section view** opens its mode, offset, and flip controls from the same viewport
control group beside the standard-view selector. Its button highlights an active section; the panel
closes with Escape and returns focus to its trigger.
Four icon-only radio tiles select Off, XY, XZ, or YZ and support arrow-key selection. Choosing a plane
enables sectioning immediately; Off disables it. Accessible labels and tooltips identify the choices
without captions or an explanatory footer. An icon toggle reverses the retained side. The offset
uses the shared length expression field with inline units and project-unit defaults.
Cut material uses a subtle diagonal grid; holes remain
unfilled. The grid follows the section plane and adapts to zoom without exposing display-triangle edges.

The alpha default is:

| Input | Behavior |
|---|---|
| Primary click | Select or place the active sketch entity |
| Primary drag | Orbit the 3D camera; movement beyond the click threshold never activates selection |
| `Shift` + primary drag | Pan |
| Middle-button drag | Orbit |
| `Shift` + middle-button drag | Pan |
| Wheel or trackpad pinch | Zoom toward the pointer |
| Secondary drag | Pan |
| `F` | Fit selection, or fit all when nothing is selected |

Trackpad gestures MUST have a complete preset and must not depend on browser-reserved gestures. Navigation profiles MAY be added later for familiar CAD conventions. Camera movement never commits document changes and remains available during a geometry rebuild unless the viewport itself is unavailable. Replacing preview or rebuilt meshes MUST preserve the current orbit, pan, and zoom. Automatic fit is limited to initial viewport creation; later fitting requires an explicit user command.

Sketch mode switches to an orthographic view normal to the sketch plane by default. Leaving sketch mode restores the previous model camera unless the user explicitly chooses another view.

### Viewport Overlays

- Dimensions and constraint symbols scale for readability without changing model units.
- Labels avoid overlap where practical; a focused label may temporarily displace lower-priority labels.
- Overlay controls have accessible DOM counterparts or equivalent commands.
- Diagnostic overlays include a legend and can be hidden independently.
- Print overhang, wall, and build-volume overlays identify that they are heuristic analyses, not guarantees.

### Sketch Editor Interaction

The visible **Rotate view** toggle beside the viewport’s standard-view selector suspends pointer editing and lets primary drag rotate the camera
while the current draft stays visible. Its pressed state identifies navigation mode. Toggling it off
or selecting a sketch tool resumes editing without changing geometry or local history.

The sketch editor is a transient command surface over one analytical `SketchRecord`. It MUST keep authored geometry, stable IDs, constraints, dimension expressions, selection, and local history separate from solved display state.

| Interaction | Required behavior |
|---|---|
| Place geometry | Point finishes after one position; Line remains chain-active after a segment; Midpoint Line finishes after midpoint and endpoint; corner Rectangle, center Rectangle, and center-point Circle finish after the required second point; Center-point Ellipse finishes after center, first-axis endpoint, and perpendicular second-axis radius; Elliptical Arc finishes after center, primary-axis endpoint, secondary-radius/start point, and endpoint; three-point Circle finishes after three circumference points; center-point Arc finishes after center, start, and end; three-point Arc finishes after start, end, and point-on-arc; Straight and Centered Slot finish after centerline and width definition; Slot from selected line finishes after one width pick |
| Select | Primary activation replaces selection; the platform additive modifier toggles entities; empty-space activation clears selection |
| Dimension | `D` activates a persistent dimension mode; one click selects a line or round curve, sequential clicks collect two points or two lines without requiring a modifier, pointer movement chooses the annotation kind and placement, and placement opens an anchored variable-aware value editor; points remain selectable but cannot be dragged in this mode |
| Drag point | Keeps the latest pointer position in viewport-local preview state, renders only the affected point and curves over the last valid exact solution on each animation frame, streams exact dependent-geometry feedback only when the sketch complexity budget permits it, retains at most one solve in flight plus the latest pending target, forwards continuation state, publishes one global draft plus one local undo checkpoint only when the gesture ends, and always requests the final exact solve on release |
| Modify geometry | Trim preselects authored curves, accepts a click, or analytically trims each curve crossed by one pointer drag; the complete gesture stays viewport-local until release and creates one undo checkpoint; Split targets one supported curve under the pointer; Extend targets an open line or arc; Mirror reflects preselected geometry after an axis pick or accepts an axis followed by repeated source picks; Transform accepts preselection or post-selection, keeps pointer preview local, exposes a relocatable point-snapping pivot plus exact variable-aware values, and commits once; Linear Pattern repeats the same selection in one or two exact directions; Circular Pattern repeats it around an exact center as a closed circle or open sweep; previews are capped and every successful mode commits one local undo checkpoint |
| Delete / Backspace | Removes selected entities plus invalid dependent geometry and constraints; shared points remain when still referenced |
| Escape | Cancels the in-progress placement before it exits the active sketch command |
| Undo / redo | Operates on the active sketch draft through buttons and `Ctrl/Cmd+Z`; it does not rewrite committed document history |
| Pan / zoom | Middle or secondary drag pans; wheel or trackpad zoom targets the pointer and never changes sketch units |
| Finish sketch | Performs one asynchronous, single-flight semantic add or update; double activation cannot create a second revision |
| Extrude or Revolve from the Sketch toolbar | Selects every closed profile in the active sketch, saves the sketch through the same single-flight revision-checked add or update, and opens the feature only after persistence succeeds; the ordinary feature task then allows individual profiles to be removed or restored, while failure preserves the complete draft and reports the save error |
| Cancel | Discards the complete draft and leaves the committed sketch unchanged |

- Geometry tools MUST call shared pure domain editing operations. React components do not assemble unvalidated entity or constraint records ad hoc.
- Direct modification tools expose only supported curve kinds as pointer targets. Trim uses neighboring bounded analytical intersections around the click. While the primary pointer remains down, the pointer path is intersected analytically with authored line, arc, circle, ellipse, and elliptical-arc geometry; stable entity IDs are processed once in path order, the working result remains transient, release commits once, and `Escape` or pointer cancellation commits nothing. Extend uses the clicked-near open-curve endpoint and nearest reachable bounded line, arc, or circle; and Split projects one point onto a line or arc but requires two distinct projected points for a closed circle. The retained curve keeps its stable identity. Complementary circle arcs keep equal-radius intent without giving SolveSpace duplicate internal equations. Detached endpoint-only constraints are removed, while points and constraints still owned by adjacent geometry remain. Unsupported or degenerate actions leave the draft unchanged.
- Mirror follows the standard two-order CAD workflow. A preselection is reflected as one draft edit after the axis line is picked, then the editor returns to Select. Without a preselection, the first line pick becomes a visibly highlighted axis; each following point or curve pick produces one mirrored draft edit and keeps Mirror active until `Escape`. A localized live status names the required step. Shared endpoints stay shared in the mirrored graph, on-axis points are reused, and explicit Symmetric or equal-radius intent is added only where it does not duplicate exact solver equations.
- Transform keeps free or axis translation, rotation, and positive uniform scale in a selected-geometry SVG overlay until explicit apply. Moving its origin preserves the current affine mapping and snaps to authored points by screen-space tolerance. Exact origin, translation, rotation, and scale fields are state-agnostic expression inputs wrapped by TanStack Form; known dimensions normalize bare numbers to the active project unit and offer committed `#variable` suggestions. Apply creates one local history edit, while Cancel or `Escape` leaves the draft unchanged.
- Linear Pattern keeps one or two direction definitions transient until explicit apply. Counts are integers that include the seed, spacing is positive, the Cartesian product is limited to 100 total instances, and the viewport previews no more than ten total instances. Each occurrence owns new stable entity and constraint identities, preserves shared points inside its seed graph, clones only internal compatible constraints, and never copies crossing or fixed intent. Materialized copies are independent until a versioned associative-pattern model is accepted.
- Circular Pattern uses the same preselection and post-selection grammar. Its visible center marker and exact project-unit-aware center fields define the pivot; count includes the seed and is limited to 100. Closed mode distributes occurrences over exactly 360°, while open mode includes both ends of a nonzero sweep below 360°. The viewport previews no more than ten total instances, Apply creates one local undo checkpoint, and compatible internal constraints rotate with each materialized occurrence. Direct center dragging and associative editing remain explicit follow-up work.
- A completed placement MUST leave a schema-valid draft. Degenerate placement stays transient and does not create hidden entities.
- Rectangle corners share point identities and receive explicit horizontal and vertical constraints; visual alignment is never the only design intent.
- Center Rectangle shows a symmetric preview from the picked center, stores non-profile construction spokes, and uses only the nonredundant equal/parallel diagonal intent required to keep the center stable.
- Centered Aligned Rectangle shows a symmetric construction axis after its second pick, derives a signed perpendicular half-width from the third pick, and persists the center plus both opposite side midpoints instead of relying on initial coordinates.
- Slot variants preview the complete analytical outline before commit. Straight Slot keeps the authored centerline, Centered Slot mirrors that centerline around its first pick, and Slot from selected line is enabled only for exactly one line and converts that line to construction geometry. A completed slot contains two line sides and two semicircular arc end caps; redundant explicit constraints are not added merely to duplicate relationships already implied by shared endpoints and analytical arc equations.
- Midpoint Line shows the complete mirrored segment after its midpoint pick and persists one Midpoint constraint instead of baking symmetry into display coordinates only.
- Three-point Circle previews the exact circumcircle after two circumference picks, reuses inferred point identities, rejects repeated or collinear input, and persists each point-on-curve relation.
- Three-point Arc previews the exact circumcircle after two endpoint picks, reuses inferred endpoint identities, rejects collinear input without hidden geometry, and preserves the sweep passing through the third pick.
- Polygon variants use one remembered split family. Both begin at the center, preview the construction circle and complete outline, accept 3–50 sides, expose the live count beside the radius guide, and commit once only after the radius and side count are valid. Circumscribed Polygon interprets the second pick as a vertex radius; Inscribed Polygon interprets it as the tangent-circle radius. Number keys replace pointer-derived count, `Backspace` edits it, `Enter` commits it, and `Escape` cancels the current placement.
- Point and line placement use deterministic screen-tolerance inference. Existing-point snaps reuse the stable point identity; midpoint, bounded segment-intersection, point-on-line, distant point-to-point horizontal or vertical alignment, exact circle or bounded-arc quadrants, exact full-ellipse axis quadrants, exact generic full-ellipse perimeter, and exact positive-sweep elliptical-arc perimeter snaps persist the corresponding relations; and line direction candidates persist horizontal, vertical, parallel, perpendicular, or endpoint-tangent intent. A round-curve quadrant preserves Point on curve plus horizontal or vertical alignment to the stable center. A full-ellipse Quadrant preserves the chosen primary or secondary axis and positive or negative side through later axis edits, while ellipse perimeter snaps preserve exact full or bounded loci without reducing either curve to a circle or display polyline. Point dragging accepts the same point-relation candidates in its single release commit. Holding `Shift` suppresses inference for precise unconstrained placement.
- Committed external points and analytical curves participate in that same inference language without becoming editable sketch entities. Visible earlier-sketch points, lines, circles, bounded circular arcs, full ellipses, and elliptical arcs plus uniquely resolved coplanar model vertices, linear edges, circles, and bounded circular arcs may wake directly during Point or Line placement. A snap to an external point creates a local point plus explicit Coincident intent; alignment to that point creates a local point plus a non-dimensional horizontal or vertical point-pair constraint; a snap to an external line creates the applicable Midpoint, Point on line, or bounded Intersection relation; a quadrant snap to an external circle or bounded arc creates Point on curve plus center alignment; a full-ellipse snap creates either the dedicated axis-and-side Quadrant constraint or one exact Point on ellipse relation; and an elliptical-arc snap creates one exact positive-sweep bounded relation without materializing the same curve reference twice. A uniquely resolved model circle or circular arc projected analytically as an ellipse or elliptical arc follows the corresponding exact path. Model wake-up persists a stable topology reference rather than display coordinates or renderer identity. Ambiguous topology, non-coplanar curves, and unsupported curved topology fail closed and remain available only through explicit **Use**. The preview glyph and source highlight appear before acceptance, and `Shift` suppresses the proposal for the current pointer sample.
- Center-based sketch tools (including midpoint lines) snap on the first click. Both corners of a two-corner rectangle, Line and Point placement, and point dragging also include the local sketch origin as a snap target within the same screen tolerance. Existing geometry wins equal-distance ties. Accepted origin snaps persist a Fixed constraint; fixed points remain selectable but cannot be dragged until the constraint is removed. Geometric constraint badges sit beside their anchors so they do not cover point hit targets.
- Placement tools accept pointer picks over existing authored curves and route them through the same inference pipeline as empty-canvas picks. Existing geometry must not become a dead input zone in dense sketches.
- Point-drag client-coordinate samples are reduced to the latest sample per animation frame before sketch-coordinate conversion, inference, and viewport-local React publication. The spatial inference index is prepared when exact geometry or the quantized screen-tolerance scale changes and reused across gestures and ordinary pan or zoom frames; drag start only snapshots the viewport rectangle and identifies the affected curves. Each frame queries tolerance-neighbor candidates, excludes the dragged point and its incident lines, and runs the same deterministic inference rules without forcing browser layout or scanning the complete sketch. Stationary geometry retains one indexed, memoized base presentation, while a transient overlay redraws only the dragged point and incident curves. Smaller drafts stream exact constrained feedback at a bounded cadence. Dense drafts debounce exact feedback until the pointer has paused for 120 ms, so continuous motion remains viewport-local. Very dense drafts defer exact solving until release. The scheduler permits one request in flight and retains only the newest pending target, so slower solves drop stale intermediate targets instead of building a queue. Every solve reuses the unchanged schema-valid sketch, and release immediately submits the final target, preserves its overlay until the exact result settles, and records exactly one draft edit. Full-record cloning, schema parsing, full-solution copying, full inference-reference reconstruction, full-reference inference scans, index construction, repeated layout reads, and unbounded solver-result rendering belong outside pointer capture and uninterrupted pointer motion.
- Construction state is explicit per entity. Construction curves participate in solving but never create selectable solid profiles.
- Selected geometry, construction geometry, closed regions, solver conflicts, and under-constrained geometry require distinct non-color cues.
- Constraint actions are enabled from compatible selections only. A point plus a full ellipse exposes the same **Point on curve** action used for round curves, but persists the exact ellipse-locus relation; an elliptical arc does not offer that action until bounded-curve semantics exist. Repeating the same semantic constraint is idempotent.
- A driving dimension uses a state-agnostic field primitive and a separate TanStack Form adapter. Its primary pointer path places a drawing annotation and edits through an anchored canvas field; the task-panel field is the accessible and diagnostic equivalent and does not receive automatic focus from a pointer selection. A selected line exposes its endpoint distance directly. Existing dimensions can be moved and edited without replacing their constraint identity or references. Authored unit or `#variable` expressions remain visible in the constraint list and viewport and survive save, edit, rename refactor, and reload.
- The worker owns live solving. The main thread sends a complete validated transient draft against the exact rebuilt revision and ignores stale responses; preview requests never enter document history.
- Solver status, degrees of freedom, and profile measurements remain visible without covering the geometry being edited. An over-constrained result preserves the draft and names or marks every failed constraint the solver can identify.
- Closed regions render behind entity strokes. Region activation stores a stable boundary-entity selector; transient profile indices are display-only.
- The accessible task panel exposes sketch properties plus the compact Finish and Cancel actions. A dedicated diagnostic action in the contextual Sketch toolbar opens the optional Constraint manager for filtered constraint and dimension inspection; the manager is otherwise absent from the primary panel. Solver conflicts remain visible in the canvas and solve summary before it is opened, while canvas annotations and contextual actions remain primary. Closed profiles are selected and highlighted directly in the canvas instead of being duplicated as numbered form buttons. Geometry tools, local history, diagnostics, and profile features remain keyboard-accessible through the contextual toolbar and command palette. Pointer-free coordinate entry and canvas placement remain documented alpha accessibility limitations.
- The sketch task header keeps one compact, tooltip-labeled Cancel/Finish pair beside the sketch identity. The scrollable property area is separated from the single lifecycle footer. Extrude and Revolve are separate direct icon commands in the Sketch toolbar and remain available through the command palette; they do not hide behind a remembered family menu or appear as duplicate full-width task-panel actions. When closed profiles exist, launching either command from an open sketch captures every active-sketch selector in canonical order, persists the draft first, and opens the ordinary feature task with that complete editable selection. Finishing the sketch first remains an equivalent path.
- Related geometry variants use one split family action. The primary icon invokes the active or last-used variant; the adjacent Radix menu exposes every variant through keyboard navigation and a localized accessible name. Distinct modeling operations such as Extrude and Revolve never share this treatment.
- While a sketch is active, the contextual toolbar omits workspace switches and model-authoring commands that cannot participate in the current sketch. It orders direct feature transitions first, then core selection and reference tools, geometry families, Dimension and Construction, direct modification, view controls, diagnostics, and local history. Dimension and Trim remain visible at compact desktop widths; lower-frequency modifications move into one labeled overflow menu. Family membership, default variants, and the `S` shortcut surface are declared by the shared command descriptors rather than duplicated in shell components.
- The application shell occupies exactly the visible viewport. Model-tree and task-panel overflow scroll inside their own grid areas; adding entities or constraints never changes the sketch canvas height.
- **Use** enables only point and edge reference picking. **Intersection** explicitly enables planar-face hover and one committed face pick, rejects parallel support before mutation, then returns the sketch tool to Select without resetting the orbit camera.
- Entering sketch edit keeps the existing Three.js viewport mounted so ordinary Model/Sketch transitions do not reset its camera or dispose its scene. Normal mode aligns that existing orthographic camera to the exact resolved support frame, keeps model and reference context visible below the transparent analytical sketch surface, and gives pointer ownership to 2D editing. Each eligible earlier sketch has exactly one rendering owner in this mode: the analytical SVG layer draws projected ordinary geometry as fine dashed strokes with the contrast-safe `--sketch-reference-context` token and construction geometry as reduced-emphasis long dashed strokes, while the Three.js layer omits that same saved-sketch display. Active authored geometry remains solid. The solve summary names every visible source sketch and its projected entity count so reference context is discoverable before **Use** is activated. This prevents doubled circles, points, and other curves when the two layers are aligned and prevents valid reference context from being mistaken for duplicate authored geometry. The viewport rolls back at the active History item: it hides the active sketch's committed display and every later sketch or feature, including independent later items, while preserving earlier support and model context. The History marker must describe later items as rolled back and may direct users to **Show final result**; it must not imply that downstream context is already visible. Terminal-body presentation is recomputed after that transient rollback, so the latest upstream body state replaces a hidden consuming feature; an ordinary user Hide action never reveals historical geometry. **Show final result** may reveal the downstream result as explicitly labeled, display-only context without making any rolled-back item selectable, inferable, or eligible for **Use**. Turning it off restores rollback presentation immediately. **Orbit 3D view** keeps ordinary sketch editing active at the chosen camera angle. The viewer publishes an orthographic projection of the resolved support plane; the analytical editor uses that same transform for rendering, pointer placement, dragging, and annotation anchors. Primary input edits the sketch, middle drag orbits, secondary drag pans, and wheel zooms toward the pointer. Earlier sketches retain their world-space Three.js context while the active sketch has exactly one analytical rendering owner. Near-edge-on planes reject placement with visible guidance to rotate or choose Normal to sketch. Ordinary model picking remains suppressed. Use, Pierce, and Intersection explicitly transfer pointer ownership to the 3D selection broker and keep the analytical editor inert only while those selection tools are active. **Normal to sketch** MUST restore analytical ownership and support alignment without changing the authored draft, selected entities, selected profile, local undo/redo, final-context preference, or document state. These view commands use distinct icon-only actions with localized tooltips and active state; three identical visibility icons are not an acceptable substitute. Graphical external-reference picking remains a separate selection-broker capability and MUST NOT be inferred from camera motion. During **Use**, hovering overlapping orbit geometry MUST expose a bounded closest-first Select Other stack instead of silently committing the first ray hit. The compact overlay previews each candidate in the scene and supports grave accent, Shift+grave accent, Enter, Escape, pointer hover, and pointer activation without persisting renderer-local candidate IDs.
- Accepting an external model reference MUST keep the same localized feature-and-subshape label in hover, Select Other, the reference list, and a reopened sketch. Presentation ordinals use canonical topology identity ordering rather than evaluation-local worker traversal, so an unchanged semantic subshape keeps its label when candidate arrays are reordered. The list resolves stable topology intent against the current rebuild, reports missing or ambiguous geometry explicitly, and never exposes a semantic role, lineage token, transient candidate ID, or raw feature UUID as product copy.
- Replacing a model-backed external reference is an explicit graphical repair workflow, not a form select. Its icon-only row action enters a pressed Replace state with a localized tooltip and accessible action name. A live reference offers only compatible topology from the same producing feature; a reference intentionally orphaned by source-feature deletion offers compatible topology from visible replacement features and becomes live only after an explicit pick. One pick replaces only the stable topology target, preserves the external-reference ID, projected entity IDs, metadata, and dependent constraints, and exits to Select. Cancel leaves the previous target intact. Automatic or ambiguous rebinding is prohibited.
- XY, XZ, and YZ are persistent translucent origin datums in the model viewport. Each visibility control uses a distinct, always-visible XY, XZ, or YZ plane symbol plus tooltip and accessible action name; three visually identical eye icons are not acceptable. The symbol is crossed out when hidden, so state does not depend on color. Origin datums become pickable only during sketch-support selection, so visible references never steal solid-selection clicks. Sketch editing retains the same independent visibility state as non-interactive active-plane and perpendicular-reference overlays; 2D sketch tools do not activate until support is accepted. A synchronized labeled native select and explicit `Start sketch` action remain the keyboard-accessible equivalent.
- A uniquely resolved oriented planar whole-result face may replace the origin plane as sketch support, including faces of Boolean, Fillet, Chamfer, and Placement results without semantic roles. Curved, ambiguous, missing, and constituent-body references remain unavailable. If the face is already selected, `Create sketch` enters editing immediately; during support selection the 3D viewport accepts either a visible origin plane or an eligible face. A model face under the pointer takes precedence over an overlapping origin datum, so origin-plane helpers never block sketching from an extrusion cap or other eligible face. Hover identifies the exact target as `Feature · Face N`. When two or more eligible model faces overlap at the pointer, primary click opens a bounded, non-modal Select Other list instead of silently accepting the first ray hit. Pointer hover previews one exact face; grave accent and Shift+grave accent cycle; Enter accepts; Escape dismisses and returns focus to the viewport. The chosen label remains identical in the support control after Finish and reopen, while stable topology intent—not the presentation ordinal or renderer face ID—remains the persisted identity. The task panel does not expose a misleading editable origin-plane choice. Unsupported faces preserve selection and require a different support rather than silently falling back.
- An open sketch exposes an icon-only, tooltip-labeled Replace Support action beside its current support. It opens the same graphical 3D picker used at creation, shows replacement-specific guidance, and offers origin-plane buttons only as the keyboard equivalent. Cancel does not mutate the draft. Accepting an earlier origin plane, datum plane, or supported planar face preserves all authored identities, creates one local undo checkpoint, and returns directly to sketch editing. The picker hides the active sketch and every later History item; forward or cyclic support is never selectable or silently accepted.
- Activating Intersect planar face from the normal sketch view transitions directly to the orbitable 3D face picker with explicit target guidance. The command disables final-result context while selecting, so the existing History rollback remains authoritative and only compatible earlier planar faces may commit an associative intersection. Returning to Normal to sketch disarms Intersection back to Select; never leave a pressed Intersection command over a normal analytical canvas that cannot select faces.
- Earlier rollback-compatible sketch geometry and projected model topology remain graphically available in the normal sketch view. In Select, hover and keyboard focus pair the amber geometry preview with an immediate visible source label, and primary activation creates the same stable read-only reference as Use external geometry. A selected local point may consume a compatible external point in the same activation. Use remains the explicit persistent projection mode and the entry point for repair. Leaving a target clears the label without changing the draft. Overlapping targets open the bounded labeled chooser; grave accent and Shift+grave accent cycle its active candidate forward and backward, update the analytical preselection, and Enter accepts the highlighted source. Presentation labels and renderer-local candidate IDs never become reference identity.
- Every committed feature row exposes one icon-only, tooltip-labeled visibility toggle. Visibility is presentation state, does not suppress or rebuild the feature, clears selection when the hidden feature owns it, and does not affect project thumbnails or export. Independent bodies keep stable display colors derived from feature identity; operation previews retain a separate non-selectable appearance.
- History rows are reordered through pointer dragging only. Arrow keys navigate the tree and Enter opens an item. They do not expose a second position-picker button. Each feature row has one `…` menu for Rename, Suppress / Unsuppress, and Delete. Delete reuses the feature command and confirmation dialog and is unavailable during active editing, saving, read-only access, or unresolved dependency information. The existing History removal command keeps dependent items and marks disconnected references for repair. Cancelling a menu-opened dialog returns focus to its row's actions trigger.
- Every committed sketch row exposes an icon-only, tooltip-labeled visibility toggle and one `…` actions menu. The menu offers Rename and Delete; F2 remains the direct rename shortcut. Delete opens an explicit confirmation and is unavailable for the currently edited sketch, read-only documents, or unresolved dependency information. Removing a source sketch keeps dependent features and sketches and marks disconnected references for repair. A visible saved sketch renders its solved curves and points in the model viewport on the exact origin, planar-face, extrusion-cap, or Datum Plane support frame. Construction geometry uses a distinct dashed, reduced-emphasis treatment. Closed saved regions use a subtle derived fill; hover names and highlights the exact `Sketch · Profile N`, and primary click selects its canonical boundary selector without entering sketch edit. Hiding the sketch removes both display and hit regions and clears an invalid profile selection. The accessible profile controls remain the keyboard-equivalent surface. Sketch lines, points, profile samples, support-frame copies, and viewer triangles are disposable worker/viewer output, never semantic document content or topology identity. Finishing a sketch returns to the model viewport with that sketch visible and its selected closed profile retained for Extrude; activating the sketch row re-enters editing directly.

- Ordered sketch-reference chains remain canvas-first. A later sketch may select projected point, line, or curve geometry owned by an intermediate sketch. The intermediate sketch remains the direct labeled owner, every persisted reference uses stable projected identities, and a compatible edit to the original source recursively updates downstream projections without replacing those identities.

## Command and Tool Interaction

### Command Lifecycle

Every modeling command follows `Idle -> Preview -> Validating -> Committed` or returns to `Preview` with an actionable error. The canonical state machine is defined in [UX and core flows](ux-flows.md#command-states).

- Starting a command moves focus to its first incomplete requirement or parameter.
- The task panel names the command in a stable header, describes the next required selection, and shows 32 px text-labelled lifecycle actions in a separate non-scrolling footer: Cancel or Close on the left, Save, Apply, or Finish on the right. The shared header and lifecycle controls cover modeling, sketch setup/editing, assembly tasks, lightweighting, textures, inspection, prerequisite/repair states, and manual automation reviews. A Close-only task has one action; no fake Save action is added. Only the parameter body scrolls; lifecycle actions appear once in the footer. The exception is a [short task window](#short-task-windows), where the footer follows the fields in one scrolling region. Computational Generate/Cancel Analysis actions and contextual item removal remain with their owning workflow.
- Lifecycle controls retain their translated accessible names. Apply buttons show only **Apply**. The accessible name retains the operation or result. Independent icon-only controls retain tooltips. A pending save locks both lifecycle actions; fulfillment and rejection release the lock. Native form submission, exact-preview readiness, manual approval, and destructive confirmation stay with their existing owners. Cancel is distinct from deleting an authored feature.
- A supported feature parameter that has a clear spatial meaning SHOULD expose direct viewport manipulation synchronized with its exact task-panel field. Extrude depth uses one support-normal handle; symmetric depth displays half the authored total on each side. Revolve angle uses a curved arrow with visible start and end radial lines around the selected analytical axis. The manipulator is disposable preview state, preserves the camera during preview rebuilds, replaces a changed expression with a literal in the active project unit, and never commits a revision until Apply.
- A spatial manipulator retains its last valid candidate within the active command while parameter preview is invalidated or debounced. That candidate is interaction state, never an acknowledgement that geometry is current; ending or switching the command removes it. A manipulator gesture must not start camera navigation; releasing or cancelling it does not transfer that pointer gesture to the camera. A completed drag consumes the release coordinates and synchronously publishes its final value before ending the gesture. If capture is lost after the primary button is released, retain the last drag value; capture loss while the button remains held cancels the gesture.
- Previewed feature forms MUST invalidate the previous exact-preview acknowledgement as soon as any draft value changes. Create, Apply, and Update remain disabled while the latest candidate is idle, loading, invalid, or failed and become available only after the isolated document-worker preview reports ready. A failed preview preserves both the authored form buffer and last committed viewport geometry.
- Preview geometry is visually distinct from committed geometry. Scale, Placement, and axis-aligned Mirror can show a temporary transformed mesh while waiting for the exact result. The temporary mesh cannot authorize submission.
- Keep validation errors near their fields. Link disabled preview actions to a persistent accessible description and reveal the reason on hover or keyboard focus.
- Apply creates exactly one domain command and one undo entry.
- Cancel restores the pre-command UI selection when it still exists and does not change the document.
- Repeated commands require an explicit repeat or keep-active preference; they are not silently sticky.

### Drag-and-drop policy

- Prefer direct dragging where an object has a meaningful movable position: History order, local
  file import, sketch handles, and feature manipulators. Do not invent an editable order for derived
  bodies or a new persistence model merely to make every list draggable.
- Collection reorder uses a visible grip, a destination preview, cancellation, and an explanation
  for forbidden positions. Ordinary row selection and editing must not start a drag.
- Provide both keyboard operation and a click/tap alternative without dragging. Pointer thresholds
  and touch activation must preserve scrolling. Announce pickup, position, rejection, and completion.
- Drop invokes one existing application command with stable IDs and its captured revision. Hover,
  movement, invalid destinations, cancellation, and stale context never persist changes. Prevent
  duplicate commits while a move is pending; preserve dependency constraints and read-only locks.
- Geometry dragging remains with the sketch solver or feature preview owner, not a sortable-list
  library. File dragging enters the same size-bounded validation path as the file picker.
- Keep shortcut labels, discoverable help, and toolbar/palette bindings derived from the command
  registry. Guard text input, composition, repeated events, and active modal interaction. Multiple
  eligible commands with one binding fail closed rather than silently choosing the first.

### Escape Hierarchy

`Escape` performs one visible level of cancellation at a time:

1. Close the transient tooltip, menu, or popover that currently owns interaction.
2. Stop drawing the in-progress sketch segment or manipulator drag.
3. Cancel the active command preview.
4. Clear selection.

`Escape` MUST NOT navigate away, close the project, or discard committed work. Modal dialogs follow their primitive's accessibility behavior; a destructive action never occurs on `Escape`.

### Undo, Redo, and Confirmation

- Undo and redo operate at user-command granularity.
- Do not show confirmation for frequent, immediately undoable edits.
- Use `AlertDialog` for destructive or difficult-to-recover actions such as deleting a project, discarding recovery data, or replacing an external source.
- The dialog title names the consequence, its body names the affected object, and the destructive action uses a specific verb such as `Delete project`.
- Saved-sketch deletion in History is available through the row's action menu and then an `AlertDialog`, with focus restored to the menu trigger on cancellation. The History removal command keeps dependent features and sketches, disconnects affected references, and marks those items for repair; deleting a sketch never cascades to its features.
- Feature deletion through History removes exactly one item and retains dependent recipes for repair. The task panel also retains the separate model-reference intent action when applicable. Never expose semantic roles or topology IDs in confirmations.
- Default focus goes to the safest reasonable action.
- A confirmation cannot substitute for an unavailable backup or undo strategy.

## Forms, Parameters, and Units

Fillet/Chamfer and idle Edges prepare exact topology catalogues without eagerly resolving every
candidate. Resolve and cache ambiguity only for a picked/selected candidate or the open keyboard
page of at most 32 entries. Idle Edges requests no face catalogue. Graphical activation still rejects
ambiguous references visibly; deferring work must never turn uncertain intent into an accepted pick.

### Field Structure

Every editable field has:

- a persistent visible label;
- a unit or expected format when applicable;
- current value and optional expression source;
- validation text connected programmatically to the input;
- `aria-invalid` when invalid;
- an adjacent error row that appears only when validation has a message.

Placeholder text is an example, never the only label or required instruction.

Optional field explanations use an information icon beside the persistent label. In modeling
panels with a fine pointer the icon appears on row hover or focus without moving the controls.
Touch users always see it. Related explanations can share the panel header, as in Quick
lightweighting. Activate the icon by click, tap, Enter, or Space to open a non-modal popover.
Escape closes it and restores focus to the icon. Keep the explanation
programmatically connected to the input even while the popover is closed. Help buttons are
separate from labels so opening help never toggles a checkbox or submits a form. Validation,
required selection instructions, warnings, and permission consequences remain visible.

Parameter forms use compact horizontal rows: labels occupy two fifths of the available row and
controls three fifths, with an 8 px column gap. Task fields use 28 px controls and 8 px row gaps.
Footer actions are 32 px high. A slider and its left-aligned numeric input share a row, with a
separate slot for units. Long labels wrap and input values retain their available width. Empty error
rows reserve no space. Repeated selection lists, tables, textareas, and compound editors may use
the full row. Avoid redundant visible section titles when the form heading and field labels already
provide the context; retain accessible group names. Apply the same layout to settings and dialogs.

### Numeric Behavior

- The document's internal length unit is millimeters, but fields display the chosen document or field unit.
- The application bar exposes one project Units dialog for `um`, `mm`, `cm`, `m`, `in`, or `ft` length display and `deg` or `rad` angle display; the status bar and modeling view keep the active choice visible.
- Preserve the user's raw text while editing. Parse and normalize on committed change, not on every keystroke.
- Entering a numeric expression field by pointer or Tab selects the signed numeric literal,
  excluding its unit suffix. The first click preserves that selection; subsequent clicks allow
  ordinary caret placement. Formulas, variable references, and read-only values retain native selection.
- When the collapsed caret follows `#` in an expression field, open a bounded autocomplete list filtered by the variable-name fragment at that caret. Arrow keys move the active option, `Enter` or `Tab` inserts the exact `#name` token, pointer selection preserves input focus, and `Escape` closes only the list. Inserting a suggestion replaces only the active token and never replaces authored text with its resolved value.
- Accept signed decimals and explicit units in P0; expressions follow the P1 expression grammar. In a dimensionally known field, commit a bare finite numeric literal with the current project unit made explicit so a later preference change cannot alter the model.
- A preference change converts displayed canonical results and defaults for new fields. It never rewrites an existing authored expression or changes physical geometry.
- Show the normalized value after successful commit when it differs from the entered representation.
- Empty, incomplete, non-finite, dimensionally invalid, and out-of-range values receive different messages.
- In an editable expression field containing a finite numeric literal, unmodified `ArrowUp` and
  `ArrowDown` add or subtract one in the authored unit (or one for a bare scalar). Preserve the unit
  suffix and select the updated number. Formulas and variable references are never rewritten;
  an open autocomplete list keeps arrow-key navigation. Modified arrows retain native behavior;
  no modifier scale is applied. Each step uses the ordinary input-change and draft-validation path.
- Do not change a focused numeric value on wheel scroll.
- Constraints and feature parameters MUST state whether zero and negative values are meaningful.
- Validation must not destroy a previously valid committed value.

### Variables Table

Document variables use a dedicated panel reachable from the model tree and command palette. The initial composition is a semantic table, not an ARIA grid: each editable cell contains an ordinary labeled form control, each row has an accessible name, and native `Tab` order remains predictable until spreadsheet-style keyboard behavior is implemented completely.

The table has these columns:

| Column | Contract |
|---|---|
| Name | Shows the authored ASCII name with a persistent visual `#` prefix. A committed name is read-only until the user starts the explicit atomic Rename action. |
| Expression | Preserves raw text while editing and commits only after table-level syntax, reference, cycle, dimensional, and range validation. |
| Result | Read-only resolved value in the current display unit, with the canonical dimension available to assistive technology. |
| Status | Uses text and iconography for valid, invalid, missing-reference, cycle, or affected-feature state; color is supplementary. |
| Actions | Contains specifically labeled row actions such as `Remove variable`; busy and double-activation behavior follows the shared Button contract. |

- `Add variable` creates an uncontrolled editing row and focuses its name field; it does not change the committed document until Apply succeeds.
- The uncontrolled table component owns raw incomplete input. Its TanStack Form integration supplies validation, dirty state, submission, and command construction without replacing the primitive's DOM contract.
- A committed expression may reference any row with `#name`; row order is presentation only and never changes evaluation semantics.
- Expression autocomplete uses the same current table draft so newly authored names are available immediately, but excludes the owning row by stable variable ID to prevent suggesting a direct self-reference.
- Errors stay adjacent to the owning row and the panel exposes an error summary that moves focus to the first invalid control.
- Apply validates the exact visible table and emits one ordinary `org.vibeshape.variable.replace-table` command inside a persisted draft against the displayed base revision. Stale revisions preserve the editing buffer and offer rebase or discard rather than silently overwriting newer work.
- Removing a referenced variable is unavailable and names the dependent variable, feature parameter, or sketch dimension. The application never converts a broken reference into a numeric fallback.
- A formatting-only edit may advance the document revision while reusing geometry when the resolved value is unchanged; the UI reports a successful semantic save without implying that geometry rebuilt.
- Result cells use tabular numerals; authored expressions use the expression typography token. Long expressions truncate visually only when the complete source remains available on focus and to assistive technology.
- Table virtualization is deferred. If later required, it must retain form state, focus, row error ownership, and accessible row/column position.

### Parameter Panel

- Required parameters appear first in modeling order.
- Optional and advanced parameters use a labeled collapsible section.
- Interdependent values show their relationship near the controls.
- A selection field shows entity type, user-facing name, source feature, and missing or ambiguous state.
- A graphical multi-selection field lists each selected entity exactly once. When viewport picking must be
  reactivated, its compact header owns that action, while each row owns removal; a separate clear-all action
  appears only when more than one value is selected, so a single selection never receives two equivalent
  delete controls.
- Ordered Boolean inputs are labeled by role rather than position alone: the target remains and the tool is removed. The same feature, the edited feature itself, suppressed features, and transitive dependents that would create a cycle are unavailable as input choices.
- A finite list of local feature inputs uses the native select contract for keyboard navigation and typeahead. A searchable combobox is introduced only when measured list size or disambiguation needs justify it.
- Create and edit reuse the same non-modal task-panel composition. Edit restores the authored source string, preserves stable feature identity and untouched record fields, and commits only through the ordinary update command.
- A direct solid primitive never relies on an unexplained hidden location. Its form exposes an explicit placement origin in the current project unit, supports the same signed unit and `#variable` expressions as other length fields, explains how centering changes the Z extent, and restores those authored values during edit.
- Validation or persistence failure keeps the visible editing buffer and adjacent diagnostics. A successful save closes the task only after semantic persistence; geometry rebuild does not bypass that ordering.
- Reset restores the command's initial value, not a hidden global default.
- Parameter changes use a short debounce for preview but Apply always validates the exact visible values.
- A parameter that accepts variables preserves the authored expression in the field; a resolved value may be shown alongside it but never silently replaces `#name` source text.
- Variable autocomplete behavior is identical in feature parameters, sketch dimensions, and variable formulas; forms integrate the same state-agnostic expression input through their TanStack Form value callback.

## Model Tree

The left model tree is a dedicated accessible object browser. Parts, terminal bodies, and sketches remain separate from the horizontal feature history below the workspace. Object folders and History collapse independently. The browser starts directly with its controls, without a redundant heading. Object icons share a 16 px size; section icons/counts and a contextual empty-sketch action support discovery. Planes expands to real origin-plane selection, authored datum planes, and visibility controls. A body click selects the object when the selection callback is available; feature-history activation opens the existing editor.

History uses compact, named feature icons by default, with equal 4 px padding above and below the operation row and no visible scrollbar. A fade at either edge indicates more content in that direction. A vertical mouse wheel scrolls the timeline horizontally over its operations and header when available. Native horizontal gestures and zoom shortcuts remain available. Hover uses a background fill without an outline; keyboard focus retains its visible indicator. **Details** reveals labels, visibility, source links, and dependency summaries. Left/Right navigate chronological items; Up/Down navigate disclosure hierarchy. Home/End, Enter, F2, context menus, and dependency-validated dragging retain their existing commands. Repair badges and the edit-point marker remain visible in compact mode. **Find in browser** is offered only for an available terminal result and reveals its part/body without editing it. Hover and selected geometry are reflected in the owning timeline feature.

- `Up` and `Down` move through visible nodes; `Left` collapses or moves to the parent; `Right` expands or moves to the first child.
- `Enter` activates the primary edit action; `Space` toggles selection when supported; `F2` renames.
- Multi-selection follows platform conventions and never changes feature order.
- Visibility, suppression, active, warning, error, and stale states have independent controls or indicators.
- Pointer hover and keyboard focus use the same feature preselection contract; active edit uses persistent selection semantics rather than relying on row color alone.
- History pointer previews require a 200 ms dwell on the same row or source profile. Wheel and scroll events clear active previews and cancel pending work. After 150 ms without scrolling, a new pointer movement can start another dwell; keyboard focus previews remain immediate. History selection and preselection backgrounds use rounded corners.
- An error badge identifies the owning feature and opens its diagnostic; it is not only a count on an ancestor.
- Reordering is unavailable until DAG validation can explain whether a move is legal.
- Context-menu actions are duplicated in the command palette or an accessible action menu.
- Virtualization MUST preserve focus, selection, accessible position, and programmatic names.

## Menus, Toolbars, and Command Palette

### Toolbars

- Use the ARIA toolbar pattern with one tab stop per toolbar and arrow-key movement among controls.
- Group commands by creation, modification, view, and analysis; separate groups visually and semantically.
- The active toggle or tool has `aria-pressed` or equivalent state and a non-color visual cue.
- Overflow preserves command labels, shortcuts, enabled state, and grouping. Selected-part tools use the trailing space before Undo and Redo. Selecting or clearing a Part keeps the position and visibility of all regular tools unchanged.
- A disabled command exposes a nearby reason when the user is likely to need it.

### Menus

- Menus use platform-consistent arrow, Home, End, Enter, Space, and Escape behavior from the underlying primitive.
- A menu label that opens another dialog ends with an ellipsis, for example `Export…`.
- Check and radio menu items express persistent choices; ordinary actions do not imitate selection.
- Menus close after invoking an action unless the action is explicitly a toggle designed for repeated use.

### Command Palette

- `Ctrl/Cmd+K` opens a searchable list of registered application commands. Outside sketch editing, `S` opens the same list when no text field, IME, modal or typeahead control owns the key.
- Results show command name, group, shortcut, and current enabled state.
- Search matches localized names and synonyms. A full command name takes priority over aliases. An exact alias narrows results to every command sharing it, including disabled commands. Hyphens and whitespace are interchangeable in exact searches. For example, `rectangular pattern` finds both Pattern and Linear pattern. F1 also searches command keywords for registered shortcuts. If all exact matches are disabled, Enter leaves the palette open with their prerequisites visible. Editing the query restores broader matches.
- Disabled results explain their missing precondition and do not disappear merely because context changed.
- Recent commands MAY improve ranking locally; no usage data leaves the device.
- The palette does not become a second implementation of command behavior.

### Sketch Shortcut Toolbar

- `S` opens a compact, non-modal icon toolbar beside the latest pointer position in the active sketch viewport. If the pointer is unavailable, it opens at the viewport center.
- The shortcut toolbar is a curated view of the same registered commands used by the main toolbar, command palette, menus, and shortcuts. It does not own command eligibility or execution.
- Collision-aware placement keeps the complete toolbar inside the visible browser area, including at 200% zoom.
- Construction in the shortcut toolbar toggles construction geometry while the current drawing tool stays active.
- Every icon has a distinct command meaning, localized accessible name, pressed or disabled state, and tooltip with the shortcut or unmet precondition.
- `Escape`, a second `S`, or outside interaction closes this toolbar before the sketch command cancellation hierarchy continues. It never includes a second Finish or Cancel action.
- Closing the toolbar restores focus to the invoking control unless another control has already received focus.

## Dialogs, Popovers, Tooltips, and Sheets

- Every `Dialog`, `Sheet`, and future `Drawer` includes a programmatic title; visually hidden titles are allowed only when another visible heading is unambiguous.
- Dialogs include a concise description when the consequence or required input is not obvious.
- Focus moves into the layer, remains trapped only while modal, and returns to the invoking control on close when that control still exists.
- Use a non-modal task panel for normal modeling parameters. Modal dialogs are reserved for project-level boundaries, blocking choices, imports, exports, and confirmations.
- Use `AlertDialog` for destructive confirmation, never an ordinary `Dialog` styled red.
- Popovers contain short contextual controls. Long forms and multi-step tasks do not belong in popovers.
- Tooltips appear only on icon-only controls without a direct visible label. Text-labelled controls and project tabs have no tooltip or native `title`. Tooltips supplement accessible names; they never contain required instructions, errors, or interactive content, and their transient layers never intercept pointer input intended for the viewport or adjacent commands.
- A hover-opened surface remains dismissible and does not cover the control or model entity the user must inspect.
- The application-level `Export…` dialog names each format by purpose, blocks format actions until a valid rebuilt solid exists, and keeps pending, success, or failure status discoverable in the application bar after the modal closes.
- The preferred slicer is a device/browser preference, not document content. Save a valid selection immediately and reuse it across projects.
- “Open in slicer,” “sent to slicer,” “downloaded,” “sliced,” and “printed” are different states. If local handoff fails, download the 3MF and say so; never claim that a slicer opened.

## Feedback, Progress, and Diagnostics

### Feedback Hierarchy

| Feedback | Surface | Lifetime |
|---|---|---|
| Field error | Shared `FieldError` beside its field, associated through `aria-describedby` | Until corrected or canceled |
| Command precondition or form error | Shared `Alert` near the blocked action | While blocked |
| Rebuild/solver status | Status bar and affected tree nodes | While active or stale |
| Recoverable warning | Persistent diagnostic panel or report | Until resolved or acknowledged |
| Brief success | Status message or optional toast | Short and non-blocking |
| Data-loss/security decision | Modal dialog or recovery screen | Until explicit decision |

Contextual operation and whole-form errors use the shared icon-and-border `Alert`. Operational notifications use the shared dismissible toast. Field validation remains beside its owning field and does not create an operation Alert or toast; a compact error-icon alternative must reveal its message on keyboard focus as well as hover.

Toasts MUST NOT be the only record of an error, topology ambiguity, save failure, or export result. Important results remain discoverable in the task panel, tree, project state, or report.

Status changes that do not move focus use the appropriate live-region semantics. Routine progress is polite; immediate failures that require attention may be assertive. Repeated preview updates MUST be coalesced to avoid overwhelming assistive technology.

### Long-Running Operations

- An action that starts asynchronous work becomes single-flight until that attempt settles. Its control exposes a named loading state, blocks accidental double activation, preserves its accessible name, and does not hide rejection behind an indefinitely spinning indicator.
- Disabling the initiating control does not disable unrelated navigation or inspection. Conflicting actions use the same operation state instead of implementing independent timers.
- Show named stages such as `Reading STEP`, `Healing geometry`, `Rebuilding features`, and `Tessellating`.
- Show a percentage only when the underlying operation reports meaningful progress.
- Opening or switching projects, including initial URL opens and reloads, selects the destination shell immediately. A named indeterminate progress bar covers only the viewport while storage and history load, then while the initial coarse mesh is refined to the product mesh policy. The model tree and history appear with the coarse model; mutation remains unavailable until startup settles. Retained projects reuse their existing geometry. A failed open returns to the source project with a navigation diagnostic.
- Show the real command toolbar immediately when opening a project, using the shared command descriptors, icons, labels, menus, and responsive layout. Document commands remain unavailable until the document is ready; menus can expose their disabled commands and prerequisites. Keep known model-tree and History headings visible. Show the loading stage once in the viewport. Hide Ready during loading, saving and background work. Reserve layout-matched skeletons for pending project tabs, model-tree content, history items, and library cards whose data is unavailable. The viewport keeps its own skeleton until renderer initialization settles, then reveals the available model while detail refinement continues. Skeletons are decorative, cannot receive focus, respect reduced motion, and yield to actionable errors when loading fails.
- Other blocking work dims the application and presents one centered `BlockingLoader` with a visible loader and named stage. Library mutations other than project selection use this surface. It traps focus, blocks background input, and cannot be dismissed independently of the operation. Overlapping owners keep it visible until every blocking operation settles; completion or failure restores focus where the initiating control still exists.
- Non-blocking work highlights the VibeShape wordmark and spins the activity icon in its reserved slot. The initial HTML, project loading, preview and backup share an indeterminate track that stays static with reduced motion. A reserved-width status in the chat header identifies when the active project's AI is working; it uses the project's authoritative busy state and a static icon with reduced motion. Other buttons, tabs, panels, and dialogs do not add animated loaders. Exact CAD previews and native `.vshape` export additionally display indeterminate task progress as described in [UX flows](ux-flows.md#shared-interaction-feedback). Pending controls retain disabled and accessible busy states; the upper application bar does not fade. Reduced motion keeps a static highlighted wordmark and activity icon.
- Keep camera navigation and unaffected document inspection responsive.
- Distinguish `Cancel requested` from `Canceled`; logical cancellation may wait for the active kernel call to return.
- Discard stale worker generations and state this in diagnostics only when relevant.
- After a worker crash, preserve the last committed snapshot and offer restart and recovery export.

### Error Message Formula

A useful error contains:

1. **What failed:** `Fillet could not be created.`
2. **Where:** `Feature Fillet 3, edge from Pocket 1.`
3. **Why, when known:** `The radius is larger than the adjacent face.`
4. **What to try:** `Use a radius below 2.4 mm or choose fewer edges.`
5. **Details:** a copyable diagnostic code and optional local technical detail.

Never replace this structure with a raw exception, a generic `Something went wrong`, or a fabricated explanation. If the kernel does not provide a cause, say that the exact cause is unknown and offer evidence-based next actions.

## Project Library, Empty States, and Onboarding

- The project library prioritizes `New project`, `Open .vshape`, recent local projects, and recovery state.
- Search filters local projects by a case-insensitive substring of the name and preserves their order. Clearing the field restores the full list.
- Each project card opens directly and shows its name, exact-revision 3D preview when available, modification time, and separate accessible secondary actions. Preview generation is derived and non-authoritative: a failed write must not be marked complete and receives one bounded retry. A missing preview uses a quiet origin-grid illustration without an error caption.
- Deletion uses a specific confirmation and does not imply that exported copies are deleted.
- The first-run screen offers the versioned bracket example and a short `Create sketch -> Extrude -> Print check` path.
- Do not force a multi-step product tour. Use dismissible contextual tips attached to stable UI regions.
- Empty states explain what the region will contain and provide one relevant action; they do not use promotional illustration as the primary content.
- Sample projects and fixtures clearly identify that edits create a local copy.

## Local-First and Save Language

Use these states consistently:

| State | Presentation |
|---|---|
| Transaction committed to local storage | Accessible `Saved` status |
| Write pending | Global wordmark progress and accessible `Saving` status |
| Local write failed | Fixed application error center with applicable recovery |
| Native file written or downloaded | `Project file exported` |
| Persistent storage granted | `Browser storage protected from automatic cleanup where supported` |
| Offline application ready | `Available offline` |

Do not use `Synced`, `Backed up`, or cloud icons unless an actual opt-in sync or backup exists. The wordmark owns global activity feedback; native `.vshape` export also has task-specific progress. Keep save state available to assistive technology and explain storage scope in Projects and Help. File export remains an explicit action; the editor header does not show a permanent storage or autosave badge.

## Accessibility Contract

### Baseline

- Target WCAG 2.2 AA for application chrome and HTML-based workflows.
- Use semantic HTML and tested Radix/shadcn primitives before custom ARIA.
- Every core command has a keyboard path that does not require a context menu.
- Focus is always visible with an indicator equivalent to at least a 2 CSS px perimeter and sufficient contrast.
- No keyboard trap exists outside a correctly implemented modal layer.
- Status, validation, and progress changes are programmatically announced without unnecessary focus movement.
- Motion respects `prefers-reduced-motion`; essential state changes remain understandable without animation.
- At 200% zoom, controls reflow or panels scroll without losing commands or form labels.
- UI meaning never depends only on color, hover, spatial position, or a pointer gesture.

### Canvas and 3D Content

The WebGL canvas cannot be the only representation of document structure or state.

- Bodies, features, sketches, selections, measurements, and diagnostics have accessible HTML representations.
- The active viewport selection is exposed in a labeled selection summary.
- Standard views, fit, display modes, section controls, and selection filters are available outside the canvas.
- Free-form spatial sketching is an acknowledged accessibility limitation for alpha; numeric editing and existing-entity operations remain keyboard reachable.
- A release notes known limitations instead of claiming complete canvas accessibility.

### Shortcut Safety

- Do not trigger single-letter shortcuts while focus is in an input, textarea, content-editable element, or active text composition.
- The sketch `S` shortcut toolbar follows the same exclusion and ignores repeat events. It is available only while a sketch is actively being created or edited.
- Platform browser and assistive-technology shortcuts take precedence.
- Shortcut help is searchable and shows macOS versus Windows/Linux notation.
- Shortcut remapping is P1 and detects conflicts before saving.
- Holding a key does not create repeated irreversible commands.

## Responsive and Input Strategy

| Environment | Support level |
|---|---|
| Desktop mouse and keyboard | Primary alpha authoring target |
| Desktop trackpad and keyboard | Primary alpha authoring target |
| Tablet with keyboard and pointer | P1 evaluation target |
| Touch-only tablet | Later dedicated interaction design |
| Phone | View, inspect, download, and export only where practical |

Responsive behavior prioritizes model visibility:

1. Collapse the task panel into a labeled sheet.
2. Collapse the model tree into a labeled sheet.
3. Move low-frequency toolbar actions into grouped overflow.
4. Preserve project state, selection summary, active command, and Cancel.

Do not hide Apply, Cancel, errors, save state, or the active selection filter solely to fit a narrow viewport. A short task window may move Apply and Cancel below the fields only as described in [short task windows](#short-task-windows); they stay reachable by scrolling and a visible cue marks them.

The compact task-panel sheet opens automatically for a parameter-driven feature command and may be collapsed with a tooltip-labeled icon. Sketch support selection and active sketch editing start collapsed because their primary interaction belongs to the 3D or analytical canvas; the same icon opens the mounted accessible fallback without losing draft state. Collapsing changes presentation only: the mounted command form, buffered values, validation, preview state, and lifecycle actions are preserved.

The compact sheet floats above the canvas and grows with its content up to half the workspace height, with a 192 px minimum ceiling bounded by the available workspace and a 512 px maximum. With the default shell chrome, that ceiling is 345 px in a 960 × 900 or 800 × 900 CSS px window (690 px available) and 275 px in a 960 × 760 CSS px window (550 px available); the layout tests pin these reference values. The model tree remains beside it. The canvas continues beneath the sheet, while measured safe insets keep viewport controls and orientation axes in the unobscured area. Feature headers and action footers remain visible during parameter scrolling so Apply and Cancel stay reachable, except in short task windows.

### Short task windows

A task window pins its lifecycle footer whenever the header, the minimum scrollport (64 px for editable fields or 32 px for read-only automation reviews), and the footer fit its height. The window measures this before paint, from its own height and the header and footer heights only, so the first render is deterministic and does not depend on the form content.

When they do not fit, as in the compact sheet at 512 × 384 or 512 × 360 CSS px (a 1024 × 768 or 1024 × 720 window at 200% zoom), the whole task window becomes one scrolling region:

- The fields take their natural height, and the footer follows them instead of covering them or squeezing the body to zero height.
- The window starts at its top. A bottom fade in the panel color, with an accent rule, marks content below the visible area; it is decorative, does not animate, ignores pointer input, and disappears once the window is scrolled to its end.
- Apply and Cancel keep their size and labels and become fully visible at the end of the scroll range. A fresh task resets the window to its top.

Sketch, feature, repair, and review task windows share this rule. Feature edits show **Update** and keep the operation in the accessible name. Preview progress runs along the bottom edge of the header without moving the title or fields.

At the 1024 px authoring minimum, direct sketch creation, profile features, view controls, and history remain visible. Sketch modification commands collapse into one tooltip-labeled overflow menu and return to direct icon actions when the desktop width permits.

## Automation and MCP Experience

AI automation is an inspectable participant in the existing command workflow, not an invisible cursor. Pairing and document sharing are separate explicit user actions. The bottom status bar owns local/remote pairing, connected state, and the neutral Stop AI action. Clicking the connected status opens the manual/automatic approval menu. Automatic application retains explicit project/session consent; switching an idle session back to manual review keeps pairing active. Mode changes cannot alter a commit already in progress.

The automation surface shows:

- the connected client name, session state, shared document scope, and a persistent Disconnect action;
- currently running tool, owning first-party module or extension, real progress stage, cancellation, and elapsed time;
- an automation draft separate from committed history, with affected features, diagnostics, geometry-invariant summary, and viewport preview;
- the base document revision and a clear conflict state when the document changed during the proposal;
- the exact commands proposed for commit, grouped as one undoable transaction when valid;
- MCP actor and client provenance in history without storing private model prompts by default.

Mutating proposals use host-owned **Review changes**, **Apply**, and **Discard** controls. The review fills its task-panel height, keeps decision controls visible outside the scrollable proposal details, and supports keyboard scrolling in short or narrow windows. Destructive effects require an explicit confirmation that names the affected features or data. A client-provided description or MCP tool annotation cannot replace host copy or suppress confirmation.

Disconnect, cancellation, timeout, browser close, worker restart, extension revocation, or validation failure discards or preserves the draft for explicit review according to recovery policy; none silently commits. The user can continue manual modeling while a draft exists, but a changed base revision forces the automation proposal into a visible conflict state rather than automatic rebasing.

The interface never presents model output as validated geometry merely because a tool call succeeded. Preview, committed, stale, blocked, invalid, and unverified-analysis states remain visually and programmatically distinct.

The technical boundary is defined in [Automation and MCP architecture](../architecture/automation-and-mcp.md).

## Extension Experience

Third-party extensions follow the same interaction grammar as built-in functionality, while their trust and ownership remain explicit.

### Extension manager

The extension manager distinguishes **Installed**, **Enabled**, and **Granted** states and shows:

- package name, stable ID, exact version, source, integrity, publisher identity, and license;
- declared contribution points and activation conditions;
- capabilities grouped by document data, mutation, files, clipboard, and network;
- every allowed network origin with the extension author's reason;
- documents that still require an installed version;
- compatibility, quarantine, update, runtime, and resource-limit diagnostics;
- direct Disable, Review permissions, Inspect details, Roll back, and Uninstall actions when eligible.

Installation, enablement, permission approval, update, and uninstall are separate decisions. A permission dialog names the requested capability and concrete effect; it does not use a single broad "Trust this extension" checkbox. The safe default is to keep new authority denied.

Updating an extension shows added or removed permissions, version/API changes, affected documents, and disposable rebuild results before commit. Declining an update keeps the exact installed version available. Uninstall warns when local documents still reference the artifact and must not make those documents unrecoverable without explicit confirmation.

### Project open and failure

Opening a project never installs or executes an unavailable extension. Missing, disabled, incompatible, timed-out, or failed extensions are shown on the owning feature-tree rows and in a persistent document-level summary.

The primary recovery actions are:

- locate or install the exact required package;
- enable it or review denied permissions;
- keep the project in restricted mode;
- replace the version through an explicit migration preview;
- remove the owning feature through an ordinary document command;
- export the untouched original archive.

Last valid geometry may remain visible only with a persistent **Stale preview** label and styling. It is not selectable as validated geometry for downstream authoring or silently exported.

### Contributions

- Extension commands use the shared command registry, palette, eligibility, preview, Apply/Cancel, async busy, double-activation, cancellation, and undo contracts.
- The UI identifies the owning extension in command details and diagnostics without adding noisy badges to every normal toolbar action.
- Extension panels occupy declared host slots and cannot cover the application bar, save state, permission UI, or critical diagnostics.
- Sandboxed panels inherit semantic theme values but remain responsible for keyboard access, focus, 200% zoom, localization, and non-color cues.
- Extension UI cannot imitate host permission, file picker, save, destructive confirmation, or recovery surfaces.
- Host-owned security and permission copy always uses VibeShape catalogs; extension copy cannot redefine the meaning of a capability.

The technical trust and lifecycle contract is defined in [Extension architecture](../architecture/extensions.md).

## Content and Terminology

- Canonical product copy is English and uses sentence case.
- All user-facing labels, accessible names, descriptions, validation, status, recovery, and error copy originates in typed ICU message catalogs, even before another locale ships.
- Do not concatenate translated fragments or use translated copy as a command, domain, persistence, analytics, or diagnostic identifier.
- Locale is a local UI preference. Changing it updates the document language but never creates an undo entry, rebuilds geometry, changes project data, or requires network access.
- Buttons use specific verbs: `Create sketch`, `Apply fillet`, `Export 3MF`.
- Use established CAD terms when they improve precision, with short contextual help for new users.
- Use `body`, `solid`, `face`, `edge`, `vertex`, `sketch`, `feature`, and `constraint` consistently with the domain model.
- Do not use `part`, `object`, and `model` interchangeably when the distinction matters.
- State the unit next to dimensions and in exported reports.
- Use positive instructions for recovery. Prefer `Reduce the radius` over `Invalid input`.
- An ellipsis indicates that a command opens a dialog or requires more input; it does not decorate labels.
- Avoid blame, jokes in errors, fake urgency, and anthropomorphic kernel messages.

## Motion

- Default transitions last 100–160 ms for hover, selection, disclosure, and layer entry.
- No editor transition should exceed 200 ms unless it represents real asynchronous progress.
- Geometry previews update as data arrives; they do not tween between topologically unrelated shapes.
- Camera animation is optional, interruptible, and disabled or reduced under `prefers-reduced-motion`.
- Do not animate diagnostic color continuously. Use static emphasis and a progress indicator when work is active.
- Skeletons are for initial structural loading, not for known long-running kernel work with meaningful status.

## shadcn/Radix Component Mapping

| Product need | Base primitive | VibeShape rule |
|---|---|---|
| Command palette | `Command` + `Dialog` | Registered application commands only; show shortcut and disabled reason |
| Cursor-near sketch shortcuts | `Popover` + `Toolbar` | Non-modal collision-aware anchor; registered icon commands only; restore focus on close |
| Global and row actions | `DropdownMenu` | Keep grouping and keyboard behavior; context menu is not the sole entry point |
| Viewport context action | `ContextMenu` | Operates on explicit hit target or current selection; never silently changes selection and acts in one step |
| Feature parameters | `Field`, `Input`, `Select`, `Checkbox` | Persistent labels, units, inline validation, stable layout |
| Destructive confirmation | `AlertDialog` | Specific consequence and action verb; safe default focus |
| Import/export boundary | `Dialog` | Title and description required; show file, units, scope, and result |
| Narrow-screen panel | `Sheet` | Restore focus and preserve active command state |
| Short hint | `Tooltip` | Name and shortcut only; no required instructions |
| Status | `Badge`, `Progress`, `Alert` | Always pair color with text/icon; persistent when action is required |
| Panel resizing | `Resizable` | Enforce minimums, keyboard path, and default reset |

Generated shadcn source is reviewed as project code. Component variants express semantic intent such as `toolbar`, `quiet`, `selected`, and `destructive`; product features do not accumulate repeated arbitrary utility strings.

## Prohibited Patterns

- Hidden modes with no visible workspace or active-tool indicator
- Silent autosave language that implies an external backup
- Committing geometry on every preview change
- Disabling Apply without explaining the unmet requirement
- Destructive actions in an ordinary dialog or toast
- Required information available only in a tooltip or on hover
- Context-menu-only commands
- Modal parameter editing for every feature
- Nested cards as the primary editor layout
- Color-only solver, selection, axis, or error state
- Browser `alert`, `confirm`, or `prompt`
- Fake percentages for kernel operations
- Raw stack traces as the primary user message
- Auto-dismissed export, save, topology, or data-loss failures
- Tiny unlabeled icon buttons packed without target spacing
- Capturing shortcuts while the user is typing
- Rebuilding the model because the user only changed theme, panels, or camera
- Sending analytics or crash data without a separate explicit opt-in decision
- Installing, enabling, granting, updating, or downloading an extension merely because a project was opened
- One-click blanket trust that hides individual extension capabilities or network origins
- Extension panels that imitate VibeShape permission, save, file, or destructive-confirmation UI

## Definition of Done for UI Work

A UI or UX change is complete only when:

- it invokes a registered application command or a clearly UI-local preference;
- loading, empty, disabled, error, success, and cancellation states are designed;
- keyboard operation and visible focus are verified;
- accessible names, roles, descriptions, validation, and status announcements are verified;
- dark and light themes pass contrast and screenshot review;
- 200% zoom and the 1024 px authoring width are checked;
- long text and future localization do not clip critical actions;
- pointer targets and spacing meet the accessibility baseline;
- the command remains available without a context menu;
- undo, recovery, and data-persistence effects are explicit;
- worker delay, stale results, and worker failure are covered where applicable;
- component, integration, or E2E tests cover the highest-risk behavior;
- design tokens and shared component variants are used instead of one-off styling.

## UX Review and Validation

### Required Design Review Artifacts

- state inventory covering idle, hover, focus, selected, disabled, loading, warning, error, and empty;
- keyboard map and focus order for composite widgets;
- dark and light screenshots at 1440 px and 1024 px widths;
- copy for validation, failure, cancellation, and recovery;
- command and undo boundary;
- accessibility notes for any custom canvas or tree interaction.

### Alpha Usability Tasks

Test with representative makers and 3D-print users:

1. Start from an empty project and create the reference bracket.
2. Find and edit an early dimension.
3. Diagnose an over-constrained sketch.
4. Repair an ambiguous downstream reference.
5. Discover why a fillet failed and recover without losing inputs.
6. Run Print Check and distinguish warnings from blocking export errors.
7. Export a `.vshape` backup and a 3MF print file.
8. Reopen offline and recover after a simulated worker or tab crash.

Record completion, critical errors, wrong turns, time on task, assistance, and qualitative confidence. Do not optimize only for completion time: silent misunderstanding of save state or geometry correctness is a critical failure even when the task is fast.

## Standards Basis

The implementation basis is recorded in [Research and Primary Sources](../research-sources.md#ux-accessibility-and-component-behavior). When this document conflicts with an accepted architecture decision, the ADR controls architecture and this guideline must be updated. When a prototype reveals an interaction failure, update this specification together with the test or research evidence.

The Planes group provides one visibility eye for the origin planes even while collapsed. Any visible origin plane makes this action hide all origin planes; when every origin plane is hidden, it shows all three. Authored datum planes retain their independent feature visibility controls and participate in the browser's Shift range, Ctrl/Cmd toggle, cross-highlighting, and atomic Delete/Backspace selection workflow. The mixed state is exposed accessibly. Per-plane controls retain independent editing, and visibility remains transient presentation state. The redundant viewport `XYZ · unit` badge is omitted because axes and units already have dedicated displays.

The ordinary XY ground grid covers the viewport through an analytic background shader rather than
a fixed-size scene object. Neutral major lines and subtler subdivisions adapt to zoom, retain world
alignment during panning, and fade near the horizon. Orthographic zoom-out and depth-only camera
retreat never cut the background at the camera eye plane. The print-bed grid remains limited to the
configured physical envelope. Grid decoration does not participate in selection or Fit bounds.
