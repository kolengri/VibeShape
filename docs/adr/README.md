# Architecture Decision Records

| ADR | Status | Decision |
|---|---|---|
| [0001](0001-occt-brep-kernel.md) | Accepted for spike | OCCT WASM as the B-Rep kernel |
| [0002](0002-geometry-worker-boundary.md) | Accepted | CAD and WASM run only in a worker behind a protocol boundary |
| [0003](0003-parametric-dag-and-toporef.md) | Accepted | Feature DAG and stable `TopoRef` |
| [0004](0004-local-first-storage.md) | Accepted | IndexedDB, OPFS, and portable `.vshape` files |
| [0005](0005-threejs-webgl2-viewport.md) | Accepted | Raw Three.js with a WebGL2 baseline |
| [0006](0006-3mf-primary-print-export.md) | Accepted | 3MF as the primary print export; slicer deferred |
| [0007](0007-gpl-project-license.md) | Accepted | GPL-3.0-or-later |
| [0008](0008-bun-workspaces.md) | Accepted | Bun workspaces, `bun.lock`, and `bun ci` |
| [0009](0009-tailwind-shadcn-ui.md) | Accepted | Tailwind CSS v4 with shadcn/ui and Radix |
| [0010](0010-uncontrolled-form-primitives-and-tanstack-form.md) | Accepted | Uncontrolled-first form primitives with TanStack Form adapters |
| [0011](0011-use-intl-localization-layer.md) | Accepted | `use-intl` localization for the static React application |
| [0012](0012-capability-based-extension-platform.md) | Accepted with reduced scope | Capability-based, version-pinned extension profiles; no arbitrary workspace JavaScript |
| [0013](0013-microkernel-modules-and-mcp-automation.md) | Proposed | Microkernel feature modules and MCP over the ordinary command path |
| [0014](0014-solvespace-flat-wasm-solver.md) | Accepted | SolveSpace v3.2 subset behind a flat worker-owned WASM ABI |
| [0015](0015-document-variables-and-dimensional-expressions.md) | Accepted | Document variables, dimensional expression schema v0, and resolved feature identity |
| [0016](0016-persisted-document-session-and-rebuild-sequencing.md) | Accepted | Persisted document sessions save semantic revisions before rebuilding derived geometry |
| [0017](0017-atomic-variable-rename-and-reference-refactor.md) | Accepted | Stable-ID variable rename with atomic exact-reference refactoring |
| [0018](0018-deterministic-sketch-profile-extraction.md) | Accepted | Deterministic bounded sketch profiles with fail-closed ambiguity handling |
| [0019](0019-selector-backed-new-body-extrusion.md) | Accepted | Stable sketch-profile selectors and transient analytical content for exact new-body extrusion |
| [0020](0020-local-slicer-handoff-bridge.md) | Accepted | Authenticated loopback bridge with remembered slicer choice and download fallback |
| [0021](0021-transient-sketch-draft-solving.md) | Accepted | Exact-revision worker solving for complete, non-persisted sketch drafts |
| [0022](0022-project-display-unit-preferences.md) | Accepted | Revisioned project display units with canonical millimeter/radian geometry |
| [0023](0023-explicit-target-extrusion-operations.md) | Accepted | New/add/remove/intersect extrusion with an explicit terminal-feature target dependency |
| [0024](0024-stable-planar-face-sketch-support.md) | Accepted | Stable planar-face sketch support with separate evaluation and body dependencies |
| [0025](0025-first-class-offset-datum-planes.md) | Accepted; parameter/frame contract superseded by 0114 | First-class signed offset datum planes that remain outside body ownership and export |
| [0026](0026-document-dependency-graph-and-interleaved-history.md) | Accepted | A document-wide sketch/feature dependency graph with replay-safe interleaved History |
| [0027](0027-typed-orphan-model-reference-intent.md) | Accepted | Typed orphan intent for model-backed sketch references after feature deletion |
| [0028](0028-selector-backed-origin-axis-revolve.md) | Accepted | Selector-backed new-body Revolve around a sketch-local origin axis |
| [0029](0029-exact-bounded-elliptical-arc-locus.md) | Accepted | Exact positive-sweep Point on elliptical arc intent behind the reviewed solver ABI |
| [0030](0030-explicit-target-revolve-operations.md) | Accepted | New/add/remove/intersect Revolve with an explicit terminal-feature target dependency |
| [0031](0031-stable-sketch-line-revolve-axis.md) | Accepted | Stable graphical same-sketch line axes for exact Revolve replay |
| [0032](0032-stable-linear-model-edge-revolve-axis.md) | Accepted | Stable straight model-edge axes for exact Revolve replay |
| [0033](0033-selector-backed-saved-profile-picking.md) | Accepted | Stable saved-sketch profile picking through disposable 3D render regions |
| [0034](0034-versioned-multi-profile-feature-input.md) | Accepted | Canonical multi-profile New intent with a bounded multi-solid result |
| [0035](0035-versioned-portable-history.md) | Accepted | Replay-proven complete and explicitly evidenced checkpoint history in `.vshape` v2 |
| [0036](0036-multi-profile-modifying-extrusion.md) | Accepted | Target-first Add, Remove, and Intersect with a canonical multi-profile Extrude tool |
| [0037](0037-multi-profile-modifying-revolve.md) | Accepted | Target-first Add, Remove, and Intersect with one canonical multi-profile Revolve tool and axis |
| [0038](0038-all-edge-fillet-and-chamfer.md) | Accepted | All-edge Fillet and Chamfer over one explicit solid target |
| [0039](0039-committed-document-undo.md) | Accepted | Revisioned committed Undo/Redo with verified historical targets and session-scoped navigation |
| [0040](0040-selected-edge-treatments.md) | Accepted | Selected-edge Fillet and Chamfer with durable references and explicit repair |
| [0041](0041-revision-bound-model-measurements.md) | Accepted | Revision-bound model measurements shared by editor and automation queries |
| [0042](0042-exact-automation-draft-application-path.md) | Accepted | Exact disposable automation preview and ordinary document commit integration |
| [0043](0043-local-stdio-mcp-browser-session.md) | Accepted with reduced scope | Local stdio MCP with explicit browser-owned document pairing |
| [0044](0044-local-mcp-cad-authoring-and-inspection.md) | Accepted | Named sketch/Extrude/Revolve MCP authoring and bounded semantic CAD inspection |
| [0045](0045-local-mcp-variables-and-chamfer.md) | Accepted | Named variable and all-edge Chamfer MCP tools with bounded variable inspection |
| [0046](0046-local-mcp-selected-edge-inspection.md) | Accepted | Exact rebuild-bound edge inspection and selected-edge MCP authoring/repair |
| [0047](0047-local-mcp-draft-inspection.md) | Accepted | Owned draft inspection with bounded exact edge paging before one commit approval |
| [0048](0048-sketch-point-holes.md) | Accepted; first delivery gates passed | Sketch-point Hole authoring, solved-center preparation, directional cuts, and shared UI/MCP delivery evidence |
| [0049](0049-constituent-body-identity-and-solid-patterns.md) | Accepted architecture; staged implementation | Exact constituent body ownership, role-sensitive input identity, and independently selectable solid patterns |
| [0050](0050-constituent-body-measurements.md) | Accepted | Revision-bound constituent body measurements shared by the editor and local MCP |
| [0051](0051-body-bound-topology-inspection.md) | Accepted staged contract | Exact body-scoped edge and face inspection with isolated reference resolution |
| [0058](0058-remote-mcp-paired-browser-transport.md) | Accepted with reduced scope; deployment gates open | OAuth-protected HTTPS MCP routed to one explicitly paired browser tab |
| [0059](0059-editable-surface-texture-layers.md) | Accepted | Editable V3 texture layers with derived relief meshes and replay-proven native format 4 |

| [0060](0060-persisted-body-bound-shell-openings.md) | Accepted | Persisted exact-body Shell opening references with explicit repair and owned native offset geometry |

| [0052](0052-session-cad-auto-apply.md) | Accepted, eligibility superseded by 0099 | Browser-owned session CAD auto-apply |
| [0053](0053-independent-extrusion-depths.md) | Accepted | Independent extrusion depths |
| [0054](0054-authored-parts-and-organizational-history-folders.md) | Accepted | Authored parts and organizational History folders |
| [0055](0055-trusted-exact-body-placement.md) | Accepted | Trusted exact-body Placement |
| [0056](0056-bounded-authored-metadata-automation.md) | Accepted | Bounded authored metadata automation |
| [0057](0057-trusted-body-compound-and-union.md) | Proposed | Trusted body Compound and Union |
| [0061](0061-exact-plane-split-and-part-fan-out.md) | Accepted | Exact plane Split and Part fan-out |
| [0062](0062-durable-source-assets-and-portable-closure.md) | Accepted | Durable source assets and portable closure |
| [0063](0063-pattern-fan-out-and-captured-count-growth.md) | Accepted | Pattern fan-out and captured count growth |
| [0064](0064-modeled-custom-threads.md) | Accepted | Modeled custom threads |
| [0065](0065-bounded-exchange-geometry-import.md) | Accepted | Bounded exchange geometry import |
| [0066](0066-grounded-assembly-definitions-and-kinematics.md) | Accepted | Grounded assembly definitions and kinematics |
| [0067](0067-captured-exact-source-imports.md) | Accepted | Captured exact source imports |
| [0068](0068-exact-cubic-bezier-sketch-curves.md) | Accepted | Exact cubic Bezier sketch curves |
| [0069](0069-frozen-assembly-source-authority.md) | Accepted | Frozen assembly source authority |
| [0070](0070-immutable-font-sketch-text-outlines.md) | Accepted | Immutable font intent and exact sketch text outlines |
| [0071](0071-explicit-triangle-mesh-source-features.md) | Accepted | Explicit triangle-mesh source features |
| [0072](0072-derived-assembly-geometry-and-exact-interference.md) | Accepted | Derived assembly geometry and exact interference |
| [0073](0073-immutable-local-assembly-library.md) | Accepted | Immutable local assembly library revisions |
| [0074](0074-ordered-body-slots-in-compound-and-union.md) | Accepted | Ordered exact body slots in Compound and Union |
| [0076](0076-closed-shells-and-durable-opening-identity.md) | Accepted | Closed Shells and durable opening identity |
| [0077](0077-mirror-copies-and-draft-shell-selection.md) | Accepted | Mirror copies and draft Shell selection |
| [0078](0078-extrusion-end-conditions-and-fastener-recesses.md) | Accepted | Exact extrusion endpoints and body scope, fastener recesses, and bounded reference-axis threads |
| [0080](0080-general-assembly-mates-and-topology-bound-frames.md) | Accepted | General assembly mates and topology-bound frames |

| [0083](0083-exact-body-revolve-and-subtract.md) | Accepted | Exact-body Revolve and Subtract |
| [0084](0084-body-reference-planes-and-axes.md) | Accepted | Body reference planes and axes |
| [0085](0085-disposable-solved-sketch-inspection.md) | Accepted | Disposable native solved sketch inspection and stable profile discovery |
| [0087](0087-paired-binary-export-chunks.md) | Accepted | Paired binary export chunks and editable backups |
| [0089](0089-owned-assembly-and-library-mcp-drafts.md) | Accepted | Owned assembly/library MCP drafts with exact preflight, manual review and atomic authority guards |
| [0090](0090-owned-surface-texture-mcp-proposals.md) | Accepted | Owned SurfaceTexture MCP proposals with lossless packed maps, native relief preflight and manual review |

| [0093](0093-reviewed-mcp-history-navigation.md) | Accepted | Reviewed MCP history navigation |
| [0088](0088-named-primitive-and-lifecycle-mcp-commands.md) | Accepted | Registered primitive and review-bound lifecycle MCP commands |

| [0079](0079-exact-sweep-hollow-loft-and-sketch-corners.md) | Accepted | Exact Sweep curves, hollow Loft, and Sketch corners |
| [0081](0081-constrained-loft-native-patch-networks.md) | Accepted | Constrained Loft native patch networks |
| [0094](0094-finite-curved-face-extrusion.md) | Accepted | Exact finite curved-face extrusion and additive v7 authoring |
| [0086](0086-named-placement-and-editable-sketch-text.md) | Accepted | Named Placement and owned editable sketch text MCP tools |
| [0091](0091-paired-native-source-imports.md) | Accepted | Paired native source uploads, inspection and manual atomic import |
| [0092](0092-paired-planar-source-imports.md) | Accepted | Paired SVG/DXF source uploads, analytical review and editable Sketch publication |

| [0095](0095-local-mcp-continuous-recovery.md) | Accepted | Continuous recovery of approved local MCP sessions |
| [0096](0096-development-http-mcp.md) | Accepted | Development HTTP MCP sharing the Vite editor origin |
| [0097](0097-mcp-project-management.md) | Accepted | Browser-owned MCP project management |
| [0098](0098-cad-review-without-deadline.md) | Accepted | CAD review without a deadline |

| [0099](0099-complete-session-cad-auto-apply.md) | Accepted | Complete session CAD auto-apply and live local commits |
| [0100](0100-remembered-local-mcp-preferences.md) | Accepted | Remembered browser-local MCP access and approval mode |
| [0101](0101-browser-structural-lightweighting.md) | Accepted with reduced scope | Browser structural lightweighting snapshots |
| [0102](0102-lightweighting-task-workflows.md) | Accepted | Canvas lightweighting tasks and selectable lattice cells |
| [0103](0103-retained-history-repair-authority.md) | Accepted | Retained History repair authority and native format 6 |
| [0104](0104-native-bun-tests.md) | Accepted | Native Bun unit tests and workerd integration boundary |
| [0105](0105-native-typescript-cache.md) | Accepted | Native TypeScript and dependency-aware typecheck caching |
| [0106](0106-ci-unit-test-cache-and-preflight.md) | Accepted | Dependency-aware CI unit receipts and early deployment preflight |
| [0107](0107-bounded-generative-design-studies.md) | Accepted with reduced scope | Local multi-candidate structural studies and conservative keep-out regions |
| [0108](0108-generative-design-fdm-constraints.md) | Accepted with reduced scope | Conservative FDM feature-size and support-policy constraints on structural studies |

| [0109](0109-local-declarative-ui-plugins.md) | Accepted with reduced scope | Installable local declarative UI plugins and isolated calculator panels |

| [0110](0110-macos-desktop-host.md) | Accepted; native integration extended by 0111 | macOS desktop packaging and verified GitHub release downloads |
| [0111](0111-native-project-assistant-and-handoffs.md) | Accepted | Native MCP attachment, local ACP project chat, direct API web chat and mesh handoff |
| [0112](0112-multi-sketch-extrude.md) | Accepted | Multi-sketch Extrude with per-profile support frames and shared normal-relative extents |
| [0113](0113-assembly-motion-studies.md) | Accepted | Persisted joint-key studies, exact timeline sampling, bounded cached playback and solved pose/image exports |
| [0114](0114-versioned-angular-datum-planes.md) | Accepted | Strict legacy offset planes and versioned support-local angular datum frames |
| [0115](0115-automatic-native-project-mcp-access.md) | Accepted | Automatic embedded project MCP access with isolated approval preferences and persistent Stop |
| [0116](0116-connected-assistant-model-authority-and-checkpoints.md) | Accepted | Connected built-in chat model authority and internal turn comparison/undo checkpoints |
| [0117](0117-source-owned-colored-ui-icons.md) | Accepted | Source-owned colored SVG icon family, optical sizing, generated React components and contextual command artwork |

| [0118](0118-body-bound-directional-chamfer.md) | Accepted with bounded planar measurement support | Exact body/face-side Chamfer modes and native contour semantics |
| [0119](0119-explicit-private-draft-recovery.md) | Accepted | Bounded private CAD intent retention and explicit current-actor restoration |
| [0120](0120-exact-edge-signature-resolution.md) | Accepted | Unique identical edge signatures resolve before approximate ranking |
| [0121](0121-circular-offset-chamfer.md) | Accepted with bounded circular-rim support | Equal-distance Offset on exact closed circular plane/cylinder rims; partially supersedes 0118 |
| [0122](0122-density-topology-and-adaptive-lattices.md) | Accepted with reduced scope | Filtered SIMP and FEM-graded lattice snapshots |
| [0123](0123-parallel-ci-and-reusable-test-inputs.md) | Accepted | Parallel CI and reusable test inputs |
| [0124](0124-bun-project-typechecking.md) | Accepted | Bun project typechecking with cached workspace results |
| [0125](0125-durable-saved-change-navigation.md) | Accepted | Durable saved-change navigation and atomic batch restore |
| [0126](0126-explicit-native-assistant-project-access.md) | Accepted | Explicit native assistant connection establishes project access |
| [0127](0127-exact-planar-press-pull.md) | Accepted | Exact planar-face Press Pull with stable body topology references |
| [0128](0128-saved-authored-part-appearance.md) | Accepted | V6 authored part appearance and portable material/color metadata |
| [0129](0129-revision-scoped-assembly-inspection.md) | Accepted | Reuse verified frozen geometry in a revision-scoped assembly inspection worker |
| [0130](0130-default-desktop-external-mcp-access.md) | Accepted | Default authenticated desktop external project access with manual Apply and persistent Stop |
| [0131](0131-exact-face-signature-resolution.md) | Accepted | Identical face signatures resolve within authoritative scope before approximate ranking |

| [0146](0146-isolated-design-recipes-and-macros.md) | Accepted | Isolated TypeScript recipe execution, identity-based macros, atomic replay and bounded read-only export |

See also [ADR-0132: Current planar face sketch support](0132-current-planar-face-sketch-support.md).
See also [ADR-0133: Tessellation-independent lightweighting inputs](0133-lightweighting-mesh-density.md).
See also [ADR-0135: CAD execution without default deadlines](0135-cad-execution-without-default-deadlines.md).
See also [ADR-0136: Native Codex project tool deadline](0136-native-codex-project-tool-deadline.md).
See also [ADR-0137: Browser-owned numerical jobs](0137-browser-owned-numerical-jobs.md).
See also [ADR-0138: Native numerical completion events](0138-native-numerical-completion-events.md).
See also [ADR-0139: Precise imported mesh coordinates](0139-precise-imported-mesh-coordinates.md).

Statuses:

- `Proposed` — under discussion
- `Accepted for spike` — direction selected, while the concrete implementation depends on a measurable spike
- `Accepted` — binding project decision
- `Accepted with reduced scope` — binding only for the explicitly accepted subset; named gates remain closed
- `Superseded` — replaced by a newer ADR
- `Rejected` — considered and not adopted

When a decision changes, do not rewrite its ADR retroactively. Create a new record and add a `Superseded by` link to the old record.

- [ADR-0082: Paged feature measurements and serialized local acknowledgements](0082-owned-draft-body-inspection-and-diagnostics.md)
| [0140](0140-automatic-print-topology-optimization.md) | Accepted with reduced scope | Automatic print setup, compound traction patterns and per-case retained performance |
| [0141](0141-exact-preserved-print-interfaces.md) | Accepted | Exact preserved print interfaces, active-cache reconstruction and aligned final reanalysis |
| [0142](0142-exact-print-optimization-mcp.md) | Accepted | Exact automatic FDM optimization through paired MCP tools and existing publication authority |


| [0143](0143-exact-mount-connection-feature.md) | Accepted | Exact editable mounting-point connections through CAD and MCP |
| [0144](0144-variable-customizer.md) | Accepted | Portable variable customizers and configurations |
| [0145](0145-bounded-f3d-source-import.md) | Accepted with reduced scope | Bounded F3D import with conservative editable mapping and exact fallback review |
| [0146](0146-isolated-design-recipes-and-macros.md) | Accepted | Isolated TypeScript recipes and identity-based macros |
| [0147](0147-derived-model-picture-rendering.md) | Accepted | Disposable model picture rendering and actor-bound PNG artifacts |
| [0148](0148-sampled-motion-clearance.md) | Accepted | Exact clearance evidence at bounded solved motion samples |
| [0149](0149-rounded-opening-edge-treatments.md) | Accepted | Circular corner arcs and default tangent contours for rounded-opening edge treatments |
| [0150](0150-chamfer-authoring-route.md) | Accepted | Single Chamfer schema route, legacy contour path for unmeasurable edges, lossless scope switching |
| [0151](0151-body-bound-variable-radius-fillet.md) | Accepted | Body-bound Fillet V3 with face targets and a durable variable-radius direction rule |
| [0152](0152-draft-and-uniform-scale-features.md) | Accepted | Body-bound face Draft about a neutral plane and uniform Scale about a fixed center |
| [0153](0153-gltf-obj-export-and-assembly-bom.md) | Accepted | Pure TypeScript glTF/OBJ export with display materials and an explicit-density assembly bill of materials |
| [0154](0154-truncated-cones-drill-points-and-datum-points.md) | Accepted | Cone v2 top radius, Hole v4 blind drill points beyond the shoulder depth, and Datum Point v1 |
| [0155](0155-exact-helix-coil-and-helical-sweep.md) | Accepted | Exact helix, Coil feature and helical Sweep v2 path with Frenet pipe-shell construction |
| [0156](0156-path-pattern.md) | Accepted | Pattern v3 along an exact sketch path with arc-length spacing and a planar rotation-minimizing follow frame |
| [0157](0157-revolve-end-conditions-and-per-profile-outputs.md) | Accepted | Revolve v8 symmetric and two-sided angles, up-to-body/up-to-face endpoints and per-profile New outputs |
| [0158](0158-interpolating-splines-and-model-spline-references.md) | Accepted | Interpolating spline chains with solver-enforced G1 joins and fitted Bezier-chain references to planar non-analytical model edges |
| [0159](0159-thicken-and-curved-face-offset.md) | Accepted | Thicken connected faces into a solid and Press Pull v2 curved-face offset with an attachment rule |
| [0160](0160-derived-engineering-drawings.md) | Accepted | Derived 2D drawings from exact HLR projection with SVG, R12 DXF and PDF writers and a per-device preset |
| [0161](0161-rune-rust-edition.md) | Accepted for the Rune edition | Shared Rune UI, Rust CAD and sketch solvers, editable archives, worker previews and isolated TypeScript authoring |
| [0162](0162-generative-design-solid-constraints.md) | Accepted | Generative Design solid selectors, BESO and FEM-verified edge rounding |
| [0163](0163-local-design-recipe-plugins.md) | Accepted | User-packaged modeling commands with isolated preview and explicit application |
| [0164](0164-sketch-point-hole-patterns.md) | Accepted | Editable one- and two-direction Hole patterns from a sketch point |
| [0165](0165-saved-print-plates.md) | Accepted | Native project print layouts and per-plate 3MF placement |
| [0166](0166-local-navigation-and-webhid-input.md) | Accepted | Local navigation preferences, shortcuts and WebHID motion |
| [0167](0167-boolean-fit-clearance.md) | Accepted | Exact tool offset for Subtract with per-side fit clearance |
| [0168](0168-native-template-replay.md) | Accepted | Native recipe replay for Gridfinity and Fusion reconstruction |
| [0169](0169-load-aware-print-orientation.md) | Accepted | Disposable print orientation search, directional FEM evidence and Joint Maker integration |
