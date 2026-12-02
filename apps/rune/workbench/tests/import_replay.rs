use serde_json::json;
use vibeshape_workbench::{ArchiveHistory, NativeSession};

#[test]
fn imports_recorded_without_options_restore_native_svg_scale_and_xy() {
    let bytes = include_bytes!("fixtures/import-before-options.vshape-rune");
    let (mut session, history) = NativeSession::from_archive_bytes(bytes).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    let sketch = session.history().features[0].id;
    session.apply("edit.undo", &json!({})).unwrap();
    assert!(session.history().features.is_empty());
    session.apply("edit.redo", &json!({})).unwrap();
    session
        .apply("solid.extrude", &json!({"sketch":sketch,"distance":3}))
        .unwrap();
    let meshes = session.visible_meshes().unwrap();
    let extents: [f64; 3] = std::array::from_fn(|axis| {
        let coords = meshes[0].positions.iter().map(|p| p[axis]);
        coords.clone().fold(f64::NEG_INFINITY, f64::max) - coords.fold(f64::INFINITY, f64::min)
    });
    for (got, want) in extents
        .into_iter()
        .zip([2.0 * 25.4 / 96.0, 25.4 / 96.0, 3.0])
    {
        assert!((got - want).abs() < 1e-6);
    }
}
