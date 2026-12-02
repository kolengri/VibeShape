use serde_json::{Value, json};
use vibeshape_workbench::NativeSession;

#[test]
fn occurrences_mates_drive_and_bom_survive_reopen() {
    let mut engine = NativeSession::new();
    let apply = |s: &mut NativeSession, id: &str, p: Value| {
        s.apply(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
    };
    apply(
        &mut engine,
        "solid.box",
        json!({"length":4,"width":6,"height":3,"body_name":"Base"}),
    );
    apply(
        &mut engine,
        "component.from_bodies",
        json!({"bodies":["Base"]}),
    );
    let scene = engine.assembly_snapshot().unwrap();
    let comp = scene.components.iter().find(|c| c.name == "Base").unwrap();
    let base = comp.occurrences[0].id;
    apply(
        &mut engine,
        "occurrence.ground",
        json!({"occurrence":base,"grounded":true}),
    );
    apply(
        &mut engine,
        "occurrence.copy",
        json!({"occurrence":base,"translate":[12,0,0]}),
    );
    let scene = engine.assembly_snapshot().unwrap();
    let comp = scene.components.iter().find(|c| c.name == "Base").unwrap();
    let other = comp.occurrences.iter().find(|o| o.id != base).unwrap().id;
    apply(
        &mut engine,
        "occurrence.ground",
        json!({"occurrence":other,"grounded":false}),
    );
    apply(
        &mut engine,
        "joint.as_built",
        json!({"type":"slider","a":base,"b":other,"name":"Travel"}),
    );
    let scene = engine.assembly_snapshot().unwrap();
    assert_eq!(scene.rows.iter().map(|r| r.count).sum::<u64>(), 2);
    let joint = scene.joints.iter().find(|j| j.name == "Travel").unwrap().id;
    let result = apply(&mut engine, "joint.drive", json!({"joint":joint,"value":6}));
    assert_eq!(result["moved"], true);
    apply(
        &mut engine,
        "motion.study",
        json!({"name":"Stroke","steps":100,"keys":[{"joint":joint,"points":[[0,0],[100,10]]}]}),
    );
    let saved = engine.save_archive_bytes().unwrap();
    let (opened, _) = NativeSession::from_archive_bytes(&saved).unwrap();
    let assembly = opened.assembly_snapshot().unwrap();
    assert_eq!(assembly.joints.len(), 1);
    assert_eq!(assembly.studies[0].name, "Stroke");
}
