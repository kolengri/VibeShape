# ADR-0168: Editable templates and imported-body recovery

- Status: Accepted
- Date: 2026-12-16
- Related: [ADR-0163](0163-local-design-recipe-plugins.md)

## Decision

Use the existing design recipe validator, replay transaction and disposable document worker
for editor-generated [Gridfinity templates](../product/gridfinity.md) and
[Fusion reconstructions](../product/fusion-recovery.md). Generate ordinary feature records
locally. Each dialog requires one valid terminal solid, an available preview and an unchanged
document revision at commit. A changed input invalidates the displayed proposal.

Each built-in recipe validates as a self-contained model. Preview the projected features and
sketches identified by the remapped recipe IDs with the project's variable table. Require every
generated operation to succeed. This keeps independent failed or opaque operations outside the
recovery preview. User scripts and installed commands keep whole-model validation.

Preserve relative UUID order when assigning fresh IDs so sorted profile boundaries stay
canonical. Retain Customizer settings in authored variables and project only supported
fields into the rebuild request. Both rules apply to other recipe replay paths.

Bind a Fusion proposal to the captured asset and output role of a visible terminal part.
Compare the candidate solid against the source measurements before enabling application.
The import explorer counts edge uses while the rebuilt body counts distinct edges. Account
for degenerate sphere poles when comparing them. These checks can reject inconsistent
candidates but cannot establish shape equality. Keep the source, hide it in the same transaction
as the new copy, and leave all existing references intact.

## Consequences

The native document needs no generator runtime to reopen or edit these features. A large grid
adds multiple history entries per cell. Limit each axis to four cells. This reuses the established
feature and transaction limits and leaves individual steps accessible. The generators and
recovery dialog are editor workflows and introduce no MCP command or executable plugin permission.
