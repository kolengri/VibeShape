use super::*;

fn apply(
    session: &mut NativeSession,
    command: &str,
    params: Value,
    sheet: Option<&str>,
) -> DrawingSheet {
    session
        .apply_drawing(command, &params, sheet)
        .unwrap_or_else(|error| panic!("{command} {params}: {error}"))
        .active
        .expect("an open drawing sheet")
}

#[test]
fn editable_drawing_projects_dimensions_sections_and_details_to_real_files() {
    let mut session = NativeSession::new();
    assert!(session.drawing_snapshot(None).unwrap().active.is_none());
    session
        .apply(
            "solid.box",
            &json!({"length":40,"width":30,"height":10,"body_name":"Plate"}),
        )
        .unwrap();
    let first = apply(
        &mut session,
        "drawing.create",
        json!({"name":"Plate drawing","template":"iso-a3-part","first_sheet_name":"Overview"}),
        None,
    );
    assert!(first.preview_png.starts_with(b"\x89PNG\r\n\x1a\n"));
    let first_id = first.sheet.id;
    let base = apply(
        &mut session,
        "drawing.view.base",
        json!({"sheet":first_id,"view":"front","scale":"1:1","position_mm":[100,130]}),
        Some(&first_id),
    );
    let parent = &base.views[0];
    let parent_id = parent.item.id.clone();
    let [[x0, y0], [x1, y1]] = parent.model_bounds.unwrap();
    let [[left, bottom], [right, _]] = parent.paper_bounds.unwrap();
    assert_eq!(base.body_names, ["Plate"]);

    let projected = apply(
        &mut session,
        "drawing.view.projected",
        json!({"parent":parent_id,"side":"above","place":{"at":[100,212]}}),
        Some(&first_id),
    );
    assert_eq!(projected.views.len(), 2);

    let dimension = apply(
        &mut session,
        "drawing.dimension.add",
        json!({"view":parent_id,"kind":{"overall":{"body":"Plate","direction":"horizontal"}}}),
        Some(&first_id),
    );
    let dimension_id = dimension.dimensions[0].item.id.clone();
    let edited = apply(
        &mut session,
        "drawing.dimension.edit",
        json!({"dimension":dimension_id,"set":{"offset_mm":12,"decimals":1,"override_text":"{value} REF"}}),
        Some(&first_id),
    );
    assert_eq!(edited.dimensions[0].offset_mm, 12.0);
    assert_eq!(edited.dimensions[0].decimals, 1);

    let cut = apply(
        &mut session,
        "drawing.view.section",
        json!({"parent":parent_id,"line":{"kind":"full","points":[[(x0+x1)/2.0,y0-2.0],[(x0+x1)/2.0,y1+2.0]],"arrows":"left"},"place":{"at":[200,130]}}),
        Some(&first_id),
    );
    assert!(cut.views.iter().any(|view| view.kind == "section"));
    let detail = apply(
        &mut session,
        "drawing.view.detail",
        json!({"parent":parent_id,"boundary_mm":{"circle":{"centre":[(left+right)/2.0,bottom],"radius":4}},"scale":"2:1","place":{"at":[260,180]}}),
        Some(&first_id),
    );
    assert!(detail.views.iter().any(|view| view.kind == "detail"));

    let second = apply(
        &mut session,
        "drawing.sheet.add",
        json!({"name":"Details","size":{"standard":"a4"},"orientation":"portrait"}),
        Some(&first_id),
    );
    assert_eq!(second.sheet.name, "Details");
    assert_eq!(second.size_mm, [210.0, 297.0]);
    assert_eq!(second.standard_paper.as_deref(), Some("a4"));
    assert!(second.portrait);
    assert_eq!(second.sheets.len(), 2);

    let svg = session
        .export_drawing_bytes(DrawingFormat::Svg, Some(&first_id))
        .unwrap();
    let svg = String::from_utf8(svg).unwrap();
    // SolidCraft outlines the dimension's glyphs in SVG.
    assert!(
        svg.contains("<svg") && svg.contains("stroke") && svg.contains("data-kind=\"dimension\"")
    );
    let dxf = session
        .export_drawing_bytes(DrawingFormat::Dxf, Some(&first_id))
        .unwrap();
    let dxf = String::from_utf8(dxf).unwrap();
    assert!(dxf.contains("ENTITIES") && dxf.contains("LINE") && dxf.contains("EOF"));
    let pdf = session
        .export_drawing_bytes(DrawingFormat::Pdf, None)
        .unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.windows(8).any(|window| window == b"/Count 2"));
    assert!(
        session
            .apply("drawing.export", &json!({"path":"unsafe.svg"}))
            .is_err()
    );

    let archive = session.save_archive_bytes().unwrap();
    let (mut restored, history) = NativeSession::from_archive_bytes(&archive).unwrap();
    assert_eq!(history, crate::ArchiveHistory::Restored);
    let undone = apply(
        &mut restored,
        "edit.undo",
        json!({}),
        Some(&second.sheet.id),
    );
    assert_eq!(undone.sheets.len(), 1);
    let redone = apply(&mut restored, "edit.redo", json!({}), Some(&first_id));
    assert_eq!(redone.sheets.len(), 2);

    let saved = session.save_bytes().unwrap();
    let mut reopened = NativeSession::from_bytes(&saved).unwrap();
    let list = reopened.drawing_snapshot(None).unwrap();
    assert_eq!(list.drawings.len(), 1);
    let drawing = &list.drawings[0].id;
    let reopened = apply(
        &mut reopened,
        "drawing.open",
        json!({"drawing":drawing}),
        None,
    );
    assert_eq!(reopened.sheets.len(), 2);
    assert_eq!(
        reopened.dimensions[0].override_text.as_deref(),
        Some("{value} REF")
    );
    assert_eq!(reopened.views.len(), 4);
}

#[test]
fn undoing_the_active_added_sheet_returns_the_remaining_sheet() {
    let mut session = NativeSession::new();
    session
        .apply("solid.box", &json!({"length":4,"width":3,"height":2}))
        .unwrap();
    let first = apply(&mut session, "drawing.create", json!({}), None);
    let second = apply(
        &mut session,
        "drawing.sheet.add",
        json!({"name":"Second"}),
        None,
    );
    let undone = apply(&mut session, "edit.undo", json!({}), Some(&second.sheet.id));
    assert_eq!(undone.sheet, first.sheet);
    assert_eq!(undone.sheets.len(), 1);
}

#[test]
fn automatic_dimensions_title_block_and_inches_reopen_on_the_authored_sheet() {
    let mut session = NativeSession::new();
    session
        .apply(
            "solid.box",
            &json!({"length":40,"width":30,"height":10,"body_name":"Plate"}),
        )
        .unwrap();
    let first = apply(
        &mut session,
        "drawing.create",
        json!({"template":"iso-a3-part","units":"mm","name":"Plate drawing"}),
        None,
    );
    let first_id = first.sheet.id;
    apply(
        &mut session,
        "drawing.view.base",
        json!({"sheet":first_id,"view":"top","scale":"1:1","position_mm":[130,150]}),
        Some(&first_id),
    );
    let before = session
        .export_drawing_bytes(DrawingFormat::Svg, Some(&first_id))
        .unwrap();
    let with_dimensions = apply(
        &mut session,
        "drawing.dimension.auto",
        json!({"body":"Plate"}),
        Some(&first_id),
    );
    assert_eq!(
        with_dimensions.dimensions.len(),
        2,
        "{:?}",
        with_dimensions.diagnostics
    );
    let revision = session.source_revision();
    apply(
        &mut session,
        "drawing.dimension.auto",
        json!({"body":"Plate"}),
        Some(&first_id),
    );
    assert_eq!(session.source_revision(), revision);
    let undone = apply(&mut session, "edit.undo", json!({}), Some(&first_id));
    assert!(undone.dimensions.is_empty());
    let redone = apply(&mut session, "edit.redo", json!({}), Some(&first_id));
    assert_eq!(redone.dimensions.len(), 2);
    let metric = session
        .export_drawing_bytes(DrawingFormat::Svg, Some(&first_id))
        .unwrap();
    assert_ne!(before, metric);

    let inches = apply(
        &mut session,
        "drawing.set",
        json!({"units":"in"}),
        Some(&first_id),
    );
    assert_eq!(inches.units, "in");
    let imperial = session
        .export_drawing_bytes(DrawingFormat::Svg, Some(&first_id))
        .unwrap();
    assert_ne!(metric, imperial);
    let block = apply(
        &mut session,
        "drawing.sheet.set",
        json!({
            "sheet":first_id,"title_block_overrides":{
                "title":"Test plate","identification_number":"VP-17","created_by":"J. Doe",
                "date_of_issue":"2026-12-02","material":"Aluminum"
            }
        }),
        Some(&first_id),
    );
    assert_eq!(block.title_block.unwrap()[1].as_deref(), Some("VP-17"));
    assert_ne!(
        imperial,
        session
            .export_drawing_bytes(DrawingFormat::Svg, Some(&first_id))
            .unwrap()
    );
    let second = apply(
        &mut session,
        "drawing.sheet.add",
        json!({"name":"Tabloid", "size":{"standard":"ansi_b"},"orientation":"landscape"}),
        Some(&first_id),
    );
    assert_eq!(second.standard_paper.as_deref(), Some("ansi_b"));
    assert!((second.size_mm[0] - 431.8).abs() < 1e-8);
    assert!((second.size_mm[1] - 279.4).abs() < 1e-8);
    let (reopened, status) =
        NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(status, crate::ArchiveHistory::Restored);
    let restored = reopened
        .drawing_snapshot(Some(&first_id))
        .unwrap()
        .active
        .unwrap();
    assert_eq!(restored.units, "in");
    assert_eq!(restored.dimensions.len(), 2);
    assert_eq!(
        restored.title_block.unwrap()[4].as_deref(),
        Some("Aluminum")
    );
}

#[test]
fn cylindrical_view_gets_an_automatic_diameter() {
    let mut session = NativeSession::new();
    session
        .apply(
            "solid.cylinder",
            &json!({"radius":10,"height":20,"body_name":"Pin"}),
        )
        .unwrap();
    session
        .apply(
            "solid.cylinder",
            &json!({"radius":10,"height":20,"base":[50,0,0],"body_name":"Second pin"}),
        )
        .unwrap();
    let first = apply(
        &mut session,
        "drawing.create",
        json!({"template":"iso-a3-part"}),
        None,
    );
    let id = first.sheet.id;
    apply(
        &mut session,
        "drawing.view.base",
        json!({"sheet":id,"view":"top","scale":"1:1","position_mm":[130,150]}),
        Some(&id),
    );
    let sheet = apply(
        &mut session,
        "drawing.dimension.auto",
        json!({"overall":false}),
        Some(&id),
    );
    assert_eq!(sheet.dimensions.len(), 1, "{:?}", sheet.diagnostics);
    assert_eq!(
        sheet.dimensions[0].override_text.as_deref(),
        Some("2× {value}")
    );
    let inspection = session
        .apply(
            "drawing.dimension.inspect",
            &json!({"dimension":sheet.dimensions[0].item.id}),
        )
        .unwrap();
    assert!(inspection.to_string().contains("radial"), "{inspection}");
}

#[test]
fn automatic_dimensions_measure_the_full_span_across_parts() {
    let mut session = NativeSession::new();
    session
        .apply(
            "solid.box",
            &json!({"length":20,"width":20,"height":5,"body_name":"Left"}),
        )
        .unwrap();
    session
        .apply(
            "solid.box",
            &json!({"length":10,"width":20,"height":5,"corner":[50,0,0],"body_name":"Right"}),
        )
        .unwrap();
    let first = apply(
        &mut session,
        "drawing.create",
        json!({"template":"iso-a3-part"}),
        None,
    );
    let id = first.sheet.id;
    apply(
        &mut session,
        "drawing.view.base",
        json!({"sheet":id,"view":"top","scale":"1:1","position_mm":[130,150]}),
        Some(&id),
    );
    let sheet = apply(&mut session, "drawing.dimension.auto", json!({}), Some(&id));
    let sizes: Vec<_> = sheet
        .dimensions
        .iter()
        .map(|dimension| {
            session
                .apply(
                    "drawing.dimension.inspect",
                    &json!({"dimension":dimension.item.id}),
                )
                .unwrap()
        })
        .collect();
    assert_eq!(sizes.len(), 2, "{:?}. {sizes:?}", sheet.diagnostics);
    assert!(
        sizes.iter().any(|size| size.to_string().contains("60.0")),
        "{sizes:?}"
    );
}
