# Technology stack

## Recommended stack

| Area | Choice | Rationale |
|---|---|---|
| Language | TypeScript 7.0.2 with `strict` | Native Go typechecker and shared typing across domain, UI, protocol, and migrations |
| UI | React 19 | Mature ecosystem for complex desktop-like interfaces |
| Build/dev | Vite 8 | Fast static build, worker/WASM assets, no backend required |
| Package manager/runtime | Bun workspaces | One lockfile, fast installs, `workspace:*`, catalogs, filters, and `bun ci` |
| CAD kernel | OCCT through Replicad/OpenCascade.js | Exact B-Rep, booleans, fillets, and STEP |
| Sketch solver | SolveSpace solver subset compiled to WASM | Mature constraint set and GPL-compatible licensing |
| Structural analysis | Pyodide 314.0.7, scikit-fem 12.0.2, SciPy 1.18.0, NumPy 2.4.6, trimesh 4.12.2 | Disposable separate worker with pinned same-origin assets; see [lightweighting](../product/lightweighting.md) |
| Viewport | Raw Three.js with WebGL2 baseline | Full control of picking, buffers, clipping, and lifecycle |
| Model pictures | Three.js raster plus three-gpu-pathtracer 0.0.24 | Disposable WebGL2 scenes; progressive quality reuses the existing Three.js and BVH dependencies |
| Drawings | OCCT `HLRBRep_Algo` plus first-party SVG, R12 DXF and PDF writers | Exact hidden-line projection in the existing WASM; deterministic vector output without a new dependency |
| UI state | Zustand with Immer middleware | Transient editor-session state with explicit actions, separate from committed domain state |
| Transcript virtualization | `@tanstack/react-virtual` 3.14.23 | Measured variable-height chat groups with stable keys and end anchoring |
| Form state | TanStack Form | Typed field and submission state behind adapters; base controls remain state-agnostic |
| Internationalization | `use-intl` | Typed ICU messages and formatting without a Next.js or backend dependency |
| Runtime schemas | Zod | Worker-message, file, and migration validation |
| Runtime kind guards | `is-what` | Small tree-shakable predicates inside validated boundaries without duplicating schema logic |
| 3MF ZIP writer | Project-owned Core profile with `fflate` | Deterministic browser-compatible archives without a native format runtime |
| Styles | Tailwind CSS v4 through `@tailwindcss/vite` | Zero-runtime utility CSS, tokens, and first-party Vite integration |
| UI primitives | shadcn/ui CLI v4 with Radix base | Accessible source-owned components and monorepo routing |
| Resizable workspace panels | `react-resizable-panels` 4.13.2 | Shared UI wrappers with pointer/keyboard separators; layout preferences remain shell-local and independent of CAD history |
| Icons | Source-owned colored SVG / generated React | Shared palette and optical sizing for tools, trees and actions; see [the icon contract](../product/icon-design.md) |
| Project DB | IndexedDB through Dexie | Transactions and indexes without another heavy WASM runtime |
| Large binary cache | OPFS | Efficient local files accessed from workers |
| Offline | Web App Manifest and service worker | Installable offline static PWA |
| Tests | Bun test, Workers Vitest pool, and Playwright | Isolated native Bun unit/contract tests, real workerd integration, and browser flows |
| Format and lint | Biome | One deterministic formatter, linter, import organizer, and scoped checker for TypeScript, TSX, JSON, CSS, and HTML |
| Code intelligence | Fallow | Changed-code risk, cleanup evidence, duplication, complexity, dependency hygiene, styling drift, and architecture boundaries |
| CI | GitHub Actions | One fast PR job for frozen install, static checks, unit tests, critical audit, and Fallow; production build and browser matrices stay local |

## Reviewed package-version snapshot

Vite was rechecked on 2026-12-28 against the [npm registry](https://registry.npmjs.org/vite/8.2.6) for [GHSA-p4f5-76q4-ffq7](https://github.com/advisories/GHSA-p4f5-76q4-ffq7).

Verified against the npm registry on **2026-08-07**, with `is-what` and `fflate` usage reviewed on **2026-08-08** and the editor-state dependencies reviewed on **2026-08-16**. Packages already used by the foundation scaffold are pinned in workspace manifests and `bun.lock`; the remaining snapshot guides Phase 0 selection and is not an installation decision.

| Package | Version | License |
|---|---:|---|
| `react` | 19.2.8 | MIT |
| `react-dom` | 19.2.8 | MIT |
| `vite` | 8.2.6 | MIT |
| `@vitejs/plugin-react` | 6.0.5 | MIT |
| `@tanstack/react-form` | 1.33.3 | MIT |
| `use-intl` | 4.13.5 | MIT |
| `three` | 0.185.1 | MIT |
| `replicad` | 0.23.1 | MIT |
| `replicad-opencascadejs` | 0.23.0 | MIT package wrapper; embedded OCCT obligations remain |
| `opencascade.js` | 1.1.1 | LGPL-2.1-only |
| `zustand` | 5.0.14 | MIT |
| `immer` | 11.1.17 | MIT |
| `dexie` | 4.4.4 | Apache-2.0 |
| `zod` | 4.4.3 | MIT |
| `is-what` | 5.5.0 | MIT |
| `fflate` | 0.8.3 | MIT |
| `tailwindcss` | 4.3.3 | MIT |
| `@tailwindcss/vite` | 4.3.3 | MIT |
| `shadcn` CLI | 4.16.2 | MIT |
| `radix-ui` | 1.6.7 | MIT |
| `react-resizable-panels` | 4.13.2 | MIT |
| `lucide-react` | 1.30.0 | ISC |
| `class-variance-authority` | 0.7.1 | Apache-2.0 |
| `clsx` | 2.1.1 | MIT |
| `tailwind-merge` | 3.6.0 | MIT |
| `typescript` | 7.0.2 | Apache-2.0 |
| `@biomejs/biome` | 2.5.7 | MIT OR Apache-2.0 |
| `vitest` | 4.1.10 | MIT |
| `@playwright/test` | 1.62.1 | Apache-2.0 |
| `@testing-library/dom` | 10.4.1 | MIT |
| `@testing-library/react` | 16.3.2 | MIT |
| `@testing-library/user-event` | 14.6.3 | MIT |
| `jsdom` | 30.0.1 | MIT |
| `fallow` | 3.14.0 | MIT |

The current Bun toolchain and TypeScript definitions are pinned to 1.4.3. The exact runtime version
is recorded in `packageManager`. CI and Cloudflare Pages workflows
read that pin through `oven-sh/setup-bun` with `bun-version-file: package.json`, so runtime setup and
the install-time version check share one source. Bun upgrades include the corresponding `bun.lock`
changes.

Before adding or updating a dependency:

1. Review release notes and peer dependencies.
2. Pin exact versions in the lockfile.
3. Record the OCCT commit/version and custom-build flags.
4. Preserve corresponding LGPL sources and reproducible build instructions.
5. Run compatibility and performance spikes on Chromium, Firefox, and Safari.

## Bun workspaces

Bun is used as:

- package manager and sole owner of `bun.lock`;
- runtime for project scripts and CLIs;
- workspace orchestrator through `--filter` and `--workspaces`;
- shared-version source through default and named catalogs;
- reproducible CI installer through `bun ci`.

Rules:

- the root package is `private: true`;
- workspaces are `apps/*` and `packages/*`;
- internal package dependencies use `workspace:*`;
- React, React DOM, TypeScript, Tailwind, and the test stack use catalogs;
- runtime dependencies are declared in the workspace that uses them; the root contains only repository-wide development and quality CLIs;
- `bun.lock` is mandatory and verified with `bun ci`;
- root scripts invoke package scripts through Bun filters;
- npm, pnpm, and Yarn lockfiles are not committed.

**Bun does not replace Vite** for the browser build. Vite remains responsible for React HMR, the browser bundle, the Tailwind plugin, workers, and WASM assets. Bun's bundler and test runner may be evaluated later, but the project must not maintain competing production builds.

**Turborepo is not part of the foundation.** The official shadcn monorepo scaffold may add it, but one application and the initial library set do not justify another task layer. Add Turbo only after measurements show dependency-aware caching materially reduces CI or local build time.

## Tooling and package patterns

The foundation adopts these proven monorepo patterns:

- one root Biome configuration with Git integration, recommended rules, import organization, and Tailwind v4 directive parsing;
- root scripts for `format`, `format:check`, and `lint`, with path-scoped Biome checks during iteration;
- a private `@vibeshape/typescript-config` workspace with separate `base`, `browser`, `worker`, `bun`, and `react-library` configurations;
- `strict`, `noUncheckedIndexedAccess`, `isolatedModules`, bundler resolution, and forced casing consistency in the base TypeScript contract;
- browser configs that include DOM types without Node or Bun globals;
- worker configs that include Web Worker types without exposing DOM window APIs;
- explicit package subpath exports instead of broad root barrels;
- a single `cn` implementation in `@vibeshape/ui`, built from `clsx` and `tailwind-merge`;
- state-agnostic form primitives with a separate TanStack Form integration export;
- single-flight async action controls that expose disabled, busy, loading, settlement, and duplicate-activation behavior;
- a framework-agnostic `@vibeshape/i18n` workspace for typed ICU catalogs, locale preference, and React context;
- Zod schemas at untrusted and versioned boundaries, with `is-what` declared by each importing workspace and limited to small runtime-kind narrowing after or inside validated boundaries; tag checks such as `isAnyObject` never substitute for shape or special-object validation;
- repository-local skills for UI, testing, scoped verification, dependency audits, Fallow, type guards, and documentation synchronization.

Do not copy patterns that do not fit this product:

- no Turborepo until measured build-graph or cache pressure exists;
- no syncpack while Bun catalogs are the single shared-version mechanism;
- no generic `utils` package as a default destination for unrelated helpers;
- no Node or Bun ambient types in browser-facing packages;
- no Next.js-specific shadcn, Tailwind, or package boundaries;
- no dependency overrides without an advisory, upstream constraint, and removal plan.

The quality gates are complementary:

- **Biome** owns formatting, lint rules, import organization, and supported source/config syntax.
- **TypeScript** owns compile-time type correctness for each explicit browser, worker, or library environment.
- **Fallow** owns changed-code risk, unused/dependency graph evidence, duplication, complexity, design-token drift signals, and configured internal package boundaries.
- **Tests and validators** own runtime behavior, geometry invariants, storage recovery, browser interactions, and file interoperability.

Fallow is installed as an exact root development dependency. Root scripts expose `fallow`, `fallow:audit`, and a score-oriented health command. `.fallowrc.jsonc` is version-pinned, discovers `apps/*` and `packages/*`, gates stale or reasonless suppressions, ignores generated trees, and encodes only durable package rules initially: `domain` and shared `ui` cannot import other internal packages. More boundary rules are added only after package contracts are accepted. The first full-repository run reported no dead code, duplication, architecture violations, or threshold failures after the shell and validator were decomposed.

Pull requests use the pinned CLI `fallow audit` with the new-only gate and full Git history so inherited debt remains visible without blocking unrelated work. CI disables analysis cache for correctness across force-updated PR heads. The audit shares the single fast job instead of installing the repository in a second Fallow App job. Fallow's optional runtime product, telemetry, MCP server, PR comments, and automatic fixes are not foundation requirements; automatic cleanup always begins with a dry run.

The Phase 1 root manifest adds this contract:

```json
{
  "scripts": {
    "fallow": "fallow",
    "fallow:audit": "fallow audit",
    "fallow:health": "fallow health --score"
  },
  "devDependencies": {
    "fallow": "3.14.0"
  }
}
```

The pull-request workflow checks out full history and uses the exact lockfile version:

```yaml
steps:
  - name: Fallow audit
    run: bun run fallow:audit -- --no-cache
```

The workflow needs only `contents: read`. Full production builds, Playwright browser matrices, native source builds, and spike evidence run locally before merge and never upload generated artifacts to Actions.

## Why OCCT instead of mesh CSG

OCCT represents bodies with exact curves, surfaces, and B-Rep topology. It supports modeling algorithms, shape healing, tessellation, and STEP data exchange. That matches parametric mechanical CAD.

A mesh kernel such as Manifold is useful for guaranteed-manifold triangle operations and print analysis, but it does not replace STEP/NURBS/B-Rep. A later `MeshBody` repair adapter may use Manifold behind a separate port.

## Replicad as a facade, not a domain foundation

Replicad reduces direct OCCT code, targets browsers, and recommends Web Workers. The project must not serialize Replicad classes or spread its API through the UI.

Phase 0 compares:

- Replicad with its custom OC build;
- a direct custom OpenCascade.js build exposing only required bindings.

Criteria include STEP round-trip, supported operations, WASM size and startup, memory lifecycle, operation history for `TopoRef`, TypeScript-definition quality, and reproducible builds.

If Replicad does not expose the required history or topology data, the adapter moves to direct OCCT without changing the domain or file format.

SPK-001 proved the Replicad `0.23.1` path across the required modeling and exchange operations in all three automated browser engines. The controlled package is now built from verified OpenCascade.js and OCCT archives with a reviewed destructor correction and 262 configured bindings. VibeShape-owned OCCT adapters make primitive, boolean, fillet, history, tessellation, STEP, and STL temporary lifetimes deterministic. Controlled Chromium evidence records zero retained bytes in every 1,000-operation lifecycle block and 448 bytes of post-warmup drift across four further full batches. On the declared Apple M1 baseline, 20 cold workers reach a 178.5 ms initialization p95 and 278.8 ms complete-fixture p95 with no observed main-thread long tasks; peak WASM capacity is 20,185,088 bytes and peak live native allocation is 921,832 bytes. Boolean and fillet history APIs provide the transient relations needed to start SPK-003, but do not themselves solve stable topology. A verified local corresponding-source bundle closes the candidate's technical release-bundle gate. Headless FreeCAD 1.1.3 imports the exact browser-exported STEP file as one valid solid with matching volume and bounds, closing the independent-application interoperability gate while not claiming kernel diversity. The candidate passes the Phase 0 stop/go gate but is not yet the production binding because the facade comparison and extended corpus remain. The measurements and decision are recorded in [SPK-001 evidence](../spikes/spk-001-occt-worker.md).

## Why raw Three.js instead of React Three Fiber

React owns the interface shell, but the CAD viewport has a long-lived scene graph, frequent large-buffer replacement, sub-shape selection, and strict disposal requirements. Raw Three.js behind a `Viewer` port makes ownership explicit and keeps the render loop independent of React reconciliation.

WebGL2 is the baseline. WebGPU is promising but not an alpha requirement. Official Three.js examples cover WebGPU, GPU picking, clipping, and OffscreenCanvas; each becomes a separate adapter or measured spike.

The implemented `@vibeshape/viewer` adapter pins Three.js `0.185.1`, loads as a separate dynamic chunk only after authoritative geometry exists, then requires a WebGL2 context. It constructs `BufferGeometry` directly from worker-owned typed arrays and renders on OrbitControls changes or explicit data, selection, or size updates rather than running an idle animation loop. Its orthographic camera is Z-up and fits the combined terminal-feature bounds. A CPU `Raycaster` maps an indexed `faceIndex` through the corresponding `triangleFaceIds` entry, then extracts the matching rendered triangles for exact hover and selected-face overlays. Primary click is reserved for selection; middle and secondary drag own orbit and pan. Replacing a model clears ephemeral selection and disposes its surface, edge, and highlight geometries; unmount additionally disposes controls, shared materials, and the renderer. Triangle-to-face IDs never cross into persisted topology or domain-command identity.

## Why Vite instead of Next.js

- The CAD workspace does not need SSR or SEO routes.
- A backend is not part of the core.
- Static hosting and localhost deployment are simpler.
- Worker and WASM assets remain explicit.
- The runtime and deployment surface stay smaller.

A marketing site may live separately and does not define the CAD architecture.

## Why IndexedDB and OPFS instead of SQLite WASM initially

The domain document is an object snapshot and event journal, not an analytical relational database. Dexie provides sufficient transactions and indexes; OPFS stores large B-Rep and mesh caches.

SPK-005 selects Dexie 4.4.4 for the schema-v0 adapter and proves multi-store rollback, checksum recovery, and lease enforcement in Chromium, Firefox, and WebKit. OPFS remains a capability-probed disposable cache: the semantic repository stays operational when an exposed implementation cannot open its root. See [SPK-005 evidence](../spikes/spk-005-local-first.md).

SQLite WASM supports OPFS but introduces another WASM runtime, worker/VFS configuration, and browser-specific trade-offs. Add it only after a measured bottleneck or a genuine SQL/FTS requirement appears.

## Sketch solver

SolveSpace is GPL-3.0-or-later and has a browser build that the project describes as experimental. The full web port cannot be embedded without validation.

The selection gate required the spike to:

- expose a minimal solver ABI;
- build deterministic standalone WASM;
- cover every required P0 constraint;
- test conflict diagnostics, degeneracies, and memory;
- document source changes and the build pipeline.

SPK-002 passed these gates with SolveSpace v3.2 revision `27b6a080c8b669421bd4d444650c3b8eddec5687`, pinned Eigen and mimalloc sources, Emscripten 6.0.6, and the flat typed-array boundary selected in ADR-0014. The successful output is a 14,889-byte ES module plus 251,544-byte WASM. The exact reviewed pair is now a worker-owned production browser asset behind `@vibeshape/sketch-solver`; its complete corresponding-source bundle is versioned under `third_party/solvespace`. `bun run solvespace:verify:runtime` fails if the module, WASM, or source bundle differs from its recorded SHA-256. The production compiler maps strict domain sketch records, evaluated variable dimensions, stable-ID continuation, and drag targets to the private flat ABI. The experimental upstream web UI and stateful Embind API are not product dependencies. Source builds, extended native evidence, and compliance-bundle generation remain local-only.

If the spike fails, alternatives are:

1. Adapt another license-compatible FOSS nonlinear solver.
2. Implement a project-owned solver, the most expensive option.
3. Reduce alpha to a constrained sketch subset without broad solver promises.

## Formats

- STEP is read and written by the geometry worker through OCCT data exchange.
- Binary STL is generated from controlled tessellation; ASCII import is optional.
- The accepted 3MF path is a project-owned Core writer with `fflate` for deterministic browser-compatible ZIP output. SPK-004 verifies the fixture through PrusaSlicer and the Orca/Bambu family; production work must connect print-quality tessellation and export UX without widening the Core profile silently.
- `.vshape` is a project-owned versioned ZIP container.

## UI toolkit

The accepted UI base is **Tailwind CSS v4 + shadcn/ui CLI v4 with Radix base**. shadcn components are copied into `packages/ui` as source, making them a design-system seed rather than an opaque runtime library.

- Tailwind uses the official `@tailwindcss/vite` plugin and `@import "tailwindcss"`.
- `packages/ui/components.json` routes primitives into the shared package.
- `apps/web/components.json` routes the `ui` alias to `@vibeshape/ui/components`.
- The Tailwind v4 config path in `components.json` remains empty.
- Style, base, icon library, and base color remain synchronized across configs.
- The base is Radix; the theme is compact, dark-first `new-york`, neutral/zinc, with one accent.
- Add only used primitives; `add --all` is prohibited.
- CAD-specific widgets compose primitives instead of being generated blindly into the shared package.
- Foundational colors use semantic CSS variables, not ad hoc palette classes.

See [UI system](ui-system.md).

## Automation and MCP

MCP is a transport dependency of the planned local Bun bridge, not a domain dependency. The repository does not pin `@modelcontextprotocol/sdk` until one real command can exercise the complete query, draft, preview, confirmation, commit, undo, and recovery path.

- `packages/domain`, geometry, persistence, feature, UI, and extension packages never import MCP types.
- `packages/automation-api` and `packages/automation-host` use plain serializable TypeScript contracts, Zod boundary validation, and injected ports without importing MCP types.
- The first MCP transport is `stdio`; protocol output is isolated from stderr diagnostics.
- In automation mode the bridge serves the reviewed static build and authenticated browser session from one stable localhost-only origin; connecting an independently hosted PWA is deferred.
- Streamable HTTP, OAuth authorization, remote deployment, and headless document ownership require later gates.
- A future SDK version is pinned exactly through the Bun catalog only when the executable integration begins.

See [Automation and MCP architecture](automation-and-mcp.md).

## Deployment

Supported modes:

- production static build on `localhost` through a small local server;
- self-hosted HTTPS static server;
- installable PWA after the first load.

`file://` is unsupported because module workers, WASM, service workers, and secure-context APIs require HTTP(S). Core functionality cannot depend on a CDN; fonts, WASM, and assets ship with the build.
