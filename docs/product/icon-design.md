# UI icon family

VibeShape uses original colored SVG icons for commands, menus, object/history presentation, FDM
tools and shared controls. The family combines shaded facets with high-contrast silhouettes and orange operation cues. Brand marks and vendor logos
remain separate assets.

## Source and generation

- `packages/ui/src/icons/svg/` contains editable, self-contained native SVG masters.
- `packages/ui/src/icons/catalog.json` owns stable IDs, English labels and legacy export aliases.
- `scripts/generate-ui-icons.ts` produces `src/generated/colored-icons.tsx` and the public `icons.tsx` barrel.
- `colored-icon.tsx` supplies a decorative SVG wrapper, host sizing and SVG props/ref support.
  Each instance scopes its gradient and mask IDs with React `useId`; references must resolve inside
  that SVG, including repeated icons in toolbars, menus and hidden panels. The immutable artwork is
  memoized per instance so host control updates retain its JSX subtree; dimensions, SVG props, refs,
  children and inherited CSS material tokens continue to update normally.
- `cad-icons.tsx` preserves the original CAD import surface as compatibility re-exports.

Run `bun run icons:generate` after a source/catalog edit. `bun run icons:check` detects stale generated
code and runs through `bun run lint`, including the existing CI lint step. Generated JSX uses shared `--icon-*` tokens with the
approved source colors as fallbacks. It needs no runtime XML parser, external font, raster image,
network asset request or SVG loader plugin. Pure factories allow unused drawings to be tree-shaken.
Native gradients, luminance masks and material opacity remain editable in the SVG masters. Their
JSX attributes and instance-local references are generated rather than patched in components.
Generation omits definitions that are unreachable from the artwork, while preserving their editable
master copies and any dependencies referenced by retained masks or gradients.

Import application icons through `@vibeshape/ui/components/icons`, or `#components/icons` inside
shared UI. Do not introduce direct Lucide imports or another local action-glyph family. The separate
presentation site can retain its marketing icon dependency; shadcn's Lucide configuration describes
upstream scaffolding, not accepted application runtime artwork.

## Visual contract

Masters have a 256 x 256 viewBox and transparent padding. Artwork uses a 64-unit construction grid
inside a scale of four. Optical transforms center each silhouette and balance its weight against
neighbors. Width, height or pixel area alone cannot establish optical equivalence.

| Role | Shared tokens | Approved colors |
| --- | --- | --- |
| Front face and construction | `--icon-geometry-ink` | Light `#2155c1`, dark `#86baff` |
| Top face | `--icon-geometry-fill` | Light `#4c8ee5`, dark `#c0e0ff` |
| Side face and recess | `--icon-geometry-recess` | Light `#14367f`, dark `#548de7` |
| Working face, direction or handle | `--icon-action-fill` | Light `#c95100`, dark `#ffb352` |
| Lit portion of a curved working face | `--icon-action-light` | Light `#f18a25`, dark `#ffdb91` |
| Destructive / error | `--icon-danger-stroke`, `--icon-danger-fill` | `#ba534d`, `#f7e1de` |
| Success / confirmation | `--icon-success-stroke`, `--icon-success-fill` | `#2e8065`, `#deeee6` |

Use the shared light/dark material tokens; do not recolor artwork with enclosing text color. Host
surfaces, focus rings, selected state and disabled opacity retain their existing ownership. Selection
cannot rely on hue alone. Menu indicators use a simple green check; confirmation uses its full icon.
Status surfaces use the shared success, danger, warning and amber gradient tokens. Neutral closing,
dismissing and clearing use `CloseIcon` (also the legacy `X` export); explicit operation cancellation
uses `CancelIcon` and retains red status semantics.

Use flat blue faces to indicate depth. Reserve transparent gaps for edges that need to stay
distinct at toolbar size. Use disjoint paths or even-odd cutouts so selected, hover and menu
surfaces show through. Never paint a gap with an assumed background color.

Modeling and sketch toolbar icons use rounded, solid blue silhouettes with transparent gaps
and orange operation cues. Fillet uses a curved band with round ends. Chamfer uses a straight
diagonal with squared ends. Keep sketch profiles open around their construction points.
The Inspect menu uses a blue magnifier so the ruler identifies Measure alone. Connect Mounts
uses paired mounting holes in both the command and History, distinct from Union.

Retain meaningful dashed sketch planes and show section planes passing through the center of
translucent cubes. Status icons keep their semantic shading.

Compensate functional lines for optical/nested transforms. Simplify narrow facets, tiny badges,
doubled seams and glints that become noise. Folder variants share one silhouette and an interior plus.

Distinct concepts need distinct silhouettes or operation cues. Descriptors retain semantic icon
identities across toolbar, palette and shortcuts. History reads validated FDM parameters and shares
subtool icons with the selector; invalid parameters fall back to generic FDM artwork.

## Accessibility and acceptance

Decorative icons use `aria-hidden` and `focusable=false`, without an image role or repeated title.
The host owns the accessible name. Explicitly named standalone statuses override accessibility
defaults. Keep existing control sizes, shortcuts, keyboard focus, pending and reduced-motion behavior.

Inspect large artwork for joins, holes and painter order. Compare 48 px and actual 20 px in mixed
panels on both themes; also inspect 16/24 px where used. Review new/revised sets in self-contained
labeled HTML under `artifacts/<task>/`. Structural checks do not establish visual quality.

See [VibeShape Icon Design](../../.agents/skills/vibeshape-icon-design/SKILL.md) and
[ADR-0117](../adr/0117-source-owned-colored-ui-icons.md).
