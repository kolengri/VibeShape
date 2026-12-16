# ADR-0163: Locally installed modeling commands

- Status: Accepted
- Date: 2026-12-16
- Related: [ADR-0109](0109-local-declarative-ui-plugins.md), [ADR-0146](0146-isolated-design-recipes-and-macros.md)

## Context

Users can record a macro or write a recipe, but reusing it across projects requires keeping
source files and copying code. The existing calculator renderer has no modeling authority.

## Decision

Add a distinct `design-recipe` profile to the experimental local plugin format. The existing
manager owns manual installation, byte integrity, browser-local storage and revocation. Each
package requests exactly `ui.command` and `recipe.preview`. Check the grants against the
profile on installation and store reload. Calculator manifests keep their original capabilities.

The editor packages one script at a time. Show the source and grants before installation.
Opening a command presents its immutable source. Only an explicit preview runs the script
through the existing disposable QuickJS interpreter and geometry validation path. Recheck
the current installation before running, between asynchronous stages and before applying.
Closing a command releases pending preview work. Apply uses the same revision check and
single transaction as editor replay. Only registered model data enters the document.

## Consequences

The script can propose new geometry without receiving a document reference or a host callback.
The package includes the complete source and may contain private exported model data.
Users can remove the package and continue editing saved geometry. There is no automatic
execution, publisher verification, background controller, custom feature registration, or
MCP installation path. The whole package must fit the existing 64 KiB limit, which excludes
some valid editor scripts. See [local plugins](../product/ui-plugins.md) for the file format.
