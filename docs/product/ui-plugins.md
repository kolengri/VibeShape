# Local plugins

Open **VibeShape → Plugins…** to install a local `.vsui.json` package. **Download example plugin**
provides a print-fit calculator. Choose that downloaded file, review its identity and capabilities,
then choose **Install and enable**. Its command opens an isolated panel inside the manager. Enter
values and choose **Calculate**; the example computes bore diameter from part diameter and twice
the radial clearance.

Installed packages and enabled permissions persist only in the current browser profile. Mutations use
native Web Locks to serialize installation, revocation and reset across tabs; browsers without this
capability can read the list but cannot change installations or permissions. Reload opens
no panels. **Disable** revokes use, **Remove** deletes that package, and closing the manager disposes
the active panel. Store corruption or unavailable storage produces an explicit error; **Clear installed
plugins** recovers only plugin data. Project documents are unaffected.

## Create and install a modeling command

1. Open **VibeShape → Scripts and macros…** in an editable design. Use **Load loop example**,
   write a script, stop a macro recording, or export a supported design as a script.
2. Run and preview the script to check it. Expand **Package as plugin** below the editor.
   Enter a name, a unique lowercase reverse-domain ID such as `org.example.spheres`, a
   three-part version and a license. **Download plugin** saves the complete source as
   `.vsui.json`. Check for private design data before sharing it.
3. In **Plugins…**, choose **Install plugin…** and select that file. Review its identity,
   license, capabilities and command source. The hash identifies the exact file bytes.
   Publisher identity is unverified. Choose **Install and enable**.
4. Select the command in **Plugins…** to see its read-only source. **Run and preview**
   validates the proposed geometry in an editable project. Inspect the item counts and any
   variable renames. **Apply recipe** appends the result in one undoable step. Closing
   without applying leaves the project unchanged. Removing the plugin preserves applied items.

Installation, browser reload and opening a project never run a script. Only the local browser
manager can install these packages. There is no MCP install or invocation command.

### File format for authors

The editor emits one command. To group up to four commands, edit the downloaded JSON and
add entries to `commands`. Each has a unique `id` (a lowercase letter followed by up to 47
lowercase letters, digits or hyphens), a `label` and a `source` string containing the entire
[TypeScript recipe](scripts-and-macros.md). The following JavaScript builds a file from
a string called `source` containing a working recipe.

```js
const file = JSON.stringify({
  schemaVersion: 1,
  profile: "design-recipe",
  id: "org.example.spheres",
  name: "Three spheres",
  version: "1.0.0",
  description: "Create three separate spheres.",
  license: "All rights reserved",
  capabilities: ["ui.command", "recipe.preview"],
  commands: [{ id: "create", label: "Three spheres", source }],
})
```

Save the string as UTF-8 JSON. The script runs inside the existing isolated interpreter
without access to the project, browser, network, files or imported dependencies. It can only
return a recipe for host validation. A new version requires a fresh installation and review.

## Calculator packages

The calculator profile supports commands opening interactive numeric calculator panels. A package is
UTF-8 JSON with experimental `schemaVersion: 1` and `profile: "declarative-ui"`, a reverse-domain ID,
semantic version, name, description, license, and exactly `ui.command` and `ui.panel` capabilities.
Use the downloaded example as a complete authoring template; its `commands` refer to declared panel
IDs. Each output is its `constant` plus the sum of `coefficient × input` terms. No expression strings
are evaluated.

## Shared limits and isolation

Both profiles allow 64 KiB per file including JSON framing, up to 16 installed packages and
one to four commands per package. Calculators support up to four panels per package,
eight numeric inputs and outputs per panel, and eight terms per output. Inputs have finite ordered
bounds, a valid default and positive step. Duplicate identifiers, unknown keys/capabilities and missing
references are rejected. The original file bytes determine its SHA-256 integrity. A different file
cannot silently replace an installed ID/version; change its version or remove the existing package.

Calculator plugins receive no document, geometry, network, storage, clipboard, filesystem or MCP access.
Package data contains no HTML, JavaScript, WebAssembly or remote resources. The host's reviewed panel
renderer executes in an opaque sandbox through a bounded MessagePort protocol. Package-provided units
and calculator advice are independent of project display-unit settings and do not certify a physical
fit.

Arbitrary executable plugins, custom parametric CAD features, codecs, catalogs and a stable public SDK
remain future work. Neither profile publishes the private extension-spike API. See
[ADR-0109](../adr/0109-local-declarative-ui-plugins.md),
[ADR-0163](../adr/0163-local-design-recipe-plugins.md) and
[Extension architecture](../architecture/extensions.md).
