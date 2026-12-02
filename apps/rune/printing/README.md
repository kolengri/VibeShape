# Rune print analysis

`vibeshape-printing` accepts named triangle slices in right-handed Z-up millimeters.
It operates on disposable print copies, accepts caller-owned byte writers, and is
independent of the CAD kernel.

```rust
use vibeshape_printing::{
    Mesh, PreparationSettings, PrintExportFormat, PrinterProfile, ReadinessAnalysis,
    ReadinessReport, ReadinessSettings, Triangle, check_print_volume, prepare_print_meshes,
};

fn prepare(
    triangles: &[Triangle],
    profile: &PrinterProfile,
) -> Result<(ReadinessReport, Option<Vec<u8>>), Box<dyn std::error::Error>> {
    let source = [Mesh { name: "Body", triangles }];
    let prepared = prepare_print_meshes(&source, PreparationSettings::default())?;
    let all: Vec<_> = prepared.meshes().collect();
    let volume = check_print_volume(&all, profile)?;
    let design_bodies: Vec<_> = prepared.body_meshes().collect();
    let mut analysis = ReadinessAnalysis::new(&design_bodies, ReadinessSettings::default())?;
    let readiness = loop {
        if let Some(report) = analysis.advance() {
            break report;
        }
        // A GUI can yield here and drop the analysis to cancel.
    };
    if !volume.fit.fits {
        return Ok((readiness, None));
    }
    let mut file = Vec::new();
    prepared.export(PrintExportFormat::ThreeMf, &mut file)?;
    Ok((readiness, Some(file)))
}
```

Rotations apply X, Y, then Z. Preparation centers the shared XY bounds and seats the
shared lowest point at Z = 0. Source triangle order is retained for overlays and
selection. `lay_print_facet_on_bed` takes the selected placed mesh, triangle index,
and current rotation and returns a replacement rotation for the original source.
`tensile_across_layers_fraction` reports the absolute projection of a model-space
unit direction onto print Z.

Readiness samples inward normal rays at triangle centroids. A report contains
sampled thickness, projected bed contact, overhang, and unknown coverage. An
unknown verdict takes precedence over findings. Analysis admits eight design
bodies and 100,000 triangles per body, with coordinates within ±100,000 mm.
An advance builds at most one body tree and samples at most 256 triangles.
A ray that exhausts its 4,096 traversal tests counts as unknown. Fins are
available for one closed convex body, with up to two coplanar fins and 64
contacts per fin. The report retains warnings for unsupported geometry and
partial coverage.

Build-volume checks use the current placement in a centered rectangular bed,
including any fins passed to the check. STL is one binary triangle stream and
rejects float32 conversions that collapse or reverse a triangle. 3MF writes
separate body and fin meshes with one build item. Each named 3MF mesh must have
one positive-volume, edge-closed shell. Shell nesting, intersection detection,
automatic orientation search, toolpaths, and physical print verification are
outside this crate's scope.

See [print readiness](../../../docs/product/print-readiness.md) for the numerical
method and Extrudo source attribution.

## Desktop slicer handoff

On macOS, Windows, and Linux, `slicer::discover()` lists OrcaSlicer, Bambu Studio,
PrusaSlicer, Snapmaker Orca, and UltiMaker Cura when available. It checks the
standard macOS application directories, common Windows installation paths, and
absolute PATH entries. The original `VIBESHAPE_SLICER_*` environment overrides
accept absolute executable paths.

`slicer::handoff(&prepared, None)` opens the placed 3MF with the first installed
target in that order. Pass `Some(SlicerId)` to request a specific installed slicer.
The call writes to a private per-user cache and should run off the UI thread.
Handoff files are retained for 24 hours and cleaned up on a subsequent handoff.
There is a 128 MiB limit per file and a shared limit of 32 files and 512 MiB.
If the operating system rejects the launch, the error carries the saved file
path. On a browser target, use the existing placed 3MF byte export for download.
