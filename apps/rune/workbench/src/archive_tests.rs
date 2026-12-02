use serde_json::json;

use super::*;

fn box_params(length: u32) -> Value {
    json!({"corner":[30,0,0],"length":length,"width":5,"height":2,"operation":"new"})
}

fn volume(session: &NativeSession) -> f64 {
    session.measurements().unwrap()["total"]["volume_mm3"]
        .as_f64()
        .unwrap_or(0.0)
}

#[test]
fn archive_restores_batch_undo_and_individual_redo() {
    let mut session = NativeSession::new();
    session
        .apply_batch(&[
            ("sketch.create", json!({"plane":"XY","name":"Outline"})),
            (
                "sketch.rectangle.two_point",
                json!({"p0":[0,0],"p1":[20,15]}),
            ),
            ("sketch.finish", json!({})),
            ("solid.extrude", json!({"distance":4,"body_name":"Plate"})),
        ])
        .unwrap();
    session.apply("solid.box", &box_params(4)).unwrap();
    session.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(volume(&session), 1_200.0);

    let bytes = session.save_archive_bytes().unwrap();
    assert!(bytes.starts_with(&ARCHIVE_MAGIC));
    let (mut reopened, history) = NativeSession::from_archive_bytes(&bytes).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    assert_eq!(
        reopened.save_bytes().unwrap(),
        session.save_bytes().unwrap()
    );

    reopened.apply("edit.undo", &json!({})).unwrap();
    assert!(reopened.visible_meshes().unwrap().is_empty());
    reopened.apply("edit.redo", &json!({})).unwrap();
    assert_eq!(volume(&reopened), 1_200.0);
    reopened.apply("edit.redo", &json!({})).unwrap();
    assert_eq!(volume(&reopened), 1_240.0);

    let (mut reopened, history) =
        NativeSession::from_archive_bytes(&reopened.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    reopened.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(volume(&reopened), 1_200.0);
}

#[test]
fn replay_from_native_base_recreates_drawing_ids() {
    let mut then = NativeSession::new();
    then.apply("solid.box", &box_params(3)).unwrap();
    let mut author = NativeSession::from_bytes(&then.save_bytes().unwrap()).unwrap();
    author
        .apply(
            "drawing.create",
            &json!({"name":"Inspection","standard_views":true}),
        )
        .unwrap();

    let (mut reopened, history) =
        NativeSession::from_archive_bytes(&author.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    assert_eq!(reopened.save_bytes().unwrap(), author.save_bytes().unwrap());
    assert_eq!(
        reopened.apply("drawing.list", &json!({})).unwrap()["drawings"][0]["open"],
        true
    );

    reopened.apply("drawing.close", &json!({})).unwrap();
    reopened.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(
        reopened.apply("drawing.list", &json!({})).unwrap()["drawings"],
        json!([])
    );
    assert_eq!(reopened.save_bytes().unwrap(), then.save_bytes().unwrap());
}

#[test]
fn bad_journal_recovers_head_but_bad_head_leaves_live_session_untouched() {
    let mut author = NativeSession::new();
    author.apply("solid.box", &box_params(4)).unwrap();
    let mut journal_broken = author.save_archive_bytes().unwrap();
    let mut head_broken = journal_broken.clone();
    *journal_broken.last_mut().unwrap() ^= 1;
    head_broken[HEAD_HEADER] ^= 1;

    let mut live = NativeSession::new();
    live.apply("solid.box", &box_params(3)).unwrap();
    assert!(live.load_archive_bytes(&head_broken).is_err());
    assert!((volume(&live) - 30.0).abs() < 1e-8);
    live.apply("edit.undo", &json!({})).unwrap();
    assert!(live.visible_meshes().unwrap().is_empty());

    assert!(matches!(
        live.load_archive_bytes(&journal_broken).unwrap(),
        ArchiveHistory::HeadOnly { .. }
    ));
    assert_eq!(live.save_bytes().unwrap(), author.save_bytes().unwrap());
    assert!(live.apply("edit.undo", &json!({})).is_err());

    live.apply(
        "solid.sphere",
        &json!({"center":[0,0,0],"radius":1,"operation":"new"}),
    )
    .unwrap();
    let (mut reopened, history) =
        NativeSession::from_archive_bytes(&live.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    reopened.apply("edit.undo", &json!({})).unwrap();
    assert!((volume(&reopened) - 40.0).abs() < 1e-8);
}

#[test]
fn valid_journal_checksum_does_not_override_an_unchanged_head() {
    let mut session = NativeSession::new();
    session.apply("solid.box", &box_params(3)).unwrap();
    let mut bytes = session.save_archive_bytes().unwrap();
    let head_len = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let journal_at = HEAD_HEADER + head_len;
    let payload_at = journal_at + SHA_BYTES;
    let payload = &mut bytes[payload_at..];
    let needle = br#""length":3"#;
    let edit_at = payload
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap();
    payload[edit_at + needle.len() - 1] = b'4';
    let digest = hash(payload);
    bytes[journal_at..payload_at].copy_from_slice(&digest);

    let (reopened, history) = NativeSession::from_archive_bytes(&bytes).unwrap();
    assert!(matches!(history, ArchiveHistory::HeadOnly { .. }));
    assert_eq!(
        reopened.save_bytes().unwrap(),
        session.save_bytes().unwrap()
    );
}

#[test]
fn assistant_checkpoint_is_one_edit_with_durable_redo_and_rejects_damaged_input() {
    let mut model = NativeSession::new();
    model
        .apply(
            "solid.box",
            &json!({"length":10,"width":12,"height":10,"body_name":"Body"}),
        )
        .unwrap();
    let baseline = model.save_archive_bytes().unwrap();
    let before = model.save_bytes().unwrap();
    model
        .apply("body.rename", &json!({"body":"Body","name":"Edited"}))
        .unwrap();
    let edited = model.save_bytes().unwrap();
    let mut corrupt = baseline.clone();
    corrupt[12] ^= 1;
    assert!(model.restore_assistant_checkpoint(&corrupt).is_err());
    assert_eq!(model.save_bytes().unwrap(), edited);
    model.restore_assistant_checkpoint(&baseline).unwrap();
    assert_eq!(model.save_bytes().unwrap(), before);
    let restored = model.save_archive_bytes().unwrap();
    let (mut reopened, history) = NativeSession::from_archive_bytes(&restored).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    reopened.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(reopened.save_bytes().unwrap(), edited);
    reopened.apply("edit.redo", &json!({})).unwrap();
    assert_eq!(reopened.save_bytes().unwrap(), before);
}

#[test]
fn timeline_folders_restore_names_membership_and_exact_shapes() {
    let mut s = NativeSession::new();
    s.apply("solid.box", &box_params(12)).unwrap();
    let feature = s.history().features[0].id;
    let group = s
        .apply(
            "timeline.group",
            &json!({"features":[feature],"name":"Stock"}),
        )
        .unwrap()["group"]
        .as_u64()
        .unwrap();
    s.apply(
        "timeline.rename_group",
        &json!({"group":group,"name":"Structure"}),
    )
    .unwrap();
    s.apply("timeline.ungroup", &json!({"group":group}))
        .unwrap();
    assert!(s.history().folders.is_empty());
    let (mut s, history) =
        NativeSession::from_archive_bytes(&s.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    s.apply("edit.undo", &json!({})).unwrap();
    let saved = &s.history().folders[0];
    assert_eq!(
        (&*saved.name, &saved.features[..]),
        ("Structure", &[feature][..])
    );
    assert_eq!(volume(&s).round(), 120.0);
}

#[test]
fn large_admitted_stl_retains_undo_before_and_after_reopen() {
    let mut model = NativeSession::new();
    model.apply("solid.box", &box_params(7)).unwrap();
    let before = model.save_bytes().unwrap();
    let world = model.engine.world_state().unwrap();
    let mesh = solidcraft_engine::io::export_mesh(&world.bodies[0].body).unwrap();
    let mut bytes = solidcraft_engine::io::stl_ascii(&[mesh], "Stock").into_bytes();
    bytes.resize(13 * 1024 * 1024, b' ');
    let source = ImportRequest::new(ImportFormat::Stl, "Large.stl".into(), bytes).unwrap();
    assert_eq!(model.import_with_capture(&source).unwrap().meshes.len(), 2);
    let imported = model.save_bytes().unwrap();
    let archive = model.save_archive_bytes().unwrap();
    let (mut restored, history) = NativeSession::from_archive_bytes(&archive).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    restored.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(restored.save_bytes().unwrap(), before);
    restored.apply("edit.redo", &json!({})).unwrap();
    assert_eq!(restored.save_bytes().unwrap(), imported);
}

fn check_navigation_and_continue(model: &mut NativeSession, previous: &[u8], current: &[u8]) {
    let (mut model, restored) =
        NativeSession::from_archive_bytes(&model.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(restored, ArchiveHistory::Restored);
    assert_eq!(model.save_bytes().unwrap(), current);
    model.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(model.save_bytes().unwrap(), previous);
    model.apply("edit.redo", &json!({})).unwrap();
    assert_eq!(model.save_bytes().unwrap(), current);
    model.apply("solid.box", &box_params(9)).unwrap();
    let added = model.save_bytes().unwrap();
    let (mut reopened, history) =
        NativeSession::from_archive_bytes(&model.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    reopened.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(reopened.save_bytes().unwrap(), current);
    reopened.apply("edit.redo", &json!({})).unwrap();
    assert_eq!(reopened.save_bytes().unwrap(), added);
}

#[test]
fn repeated_real_undo_and_redo_cross_a_full_command_page_and_remain_editable() {
    let mut model = NativeSession::new();
    let empty = model.save_bytes().unwrap();
    model.apply("solid.box", &box_params(5)).unwrap();
    let box_head = model.save_bytes().unwrap();
    for _ in 0..PAGE_COMMANDS / 2 {
        model.apply("edit.undo", &json!({})).unwrap();
        model.apply("edit.redo", &json!({})).unwrap();
    }
    assert!(!model.journal.pages.is_empty());
    let calls = std::cell::Cell::new(0);
    let result = NativeSession::from_reviewed_archive(&model.save_archive_bytes().unwrap(), || {
        calls.set(calls.get() + 1);
        calls.get() == 32
    });
    assert!(matches!(result, Err(Error::Design(message)) if message.contains("cancelled")));
    assert_eq!(calls.get(), 32);
    check_navigation_and_continue(&mut model, &empty, &box_head);
}

#[test]
fn substantial_source_files_cross_a_byte_page_and_retain_navigation() {
    let mut model = NativeSession::new();
    model.apply("solid.box", &box_params(4)).unwrap();
    let world = model.engine.world_state().unwrap();
    let mesh = solidcraft_engine::io::export_mesh(&world.bodies[0].body).unwrap();
    let mut obj = solidcraft_engine::io::obj(&[("Stock".to_owned(), mesh)]).into_bytes();
    // Valid OBJ comments preserve source bytes without increasing CAD tessellation work.
    let mut state = 0x791d_28f3_u32;
    let mut comment = [0; 3072];
    for _ in 0..2800 {
        for word in comment.chunks_exact_mut(4) {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            word.copy_from_slice(&state.to_le_bytes());
        }
        obj.extend_from_slice(b"\n# ");
        obj.extend_from_slice(STANDARD.encode(comment).as_bytes());
    }
    obj.push(b'\n');
    let mut input = ImportRequest::new(ImportFormat::Obj, "First.obj".into(), obj).unwrap();
    model.import_with_capture(&input).unwrap();
    let previous = model.save_bytes().unwrap();
    input.name = "Second.obj".into();
    model.import_with_capture(&input).unwrap();
    let current = model.save_bytes().unwrap();
    assert!(!model.journal.pages.is_empty());
    assert!(model.journal.pages.len() + model.journal.edits.len() > PAGE_BYTES);
    check_navigation_and_continue(&mut model, &previous, &current);
}

#[test]
fn encoded_and_decoded_records_enforce_their_byte_budgets() {
    let payload = vec![b'x'; 10000];
    let packed = compress(500, payload.len(), |w| w.write_all(&payload)).unwrap();
    assert_eq!(decompress(&packed, payload.len()).unwrap(), payload);
    assert!(decompress(&packed, payload.len() - 1).is_err());
    assert!(compress(500, payload.len() - 1, |w| w.write_all(&payload)).is_err());
}

#[test]
fn different_authored_geometry_never_inherits_a_valid_journal_from_another_head() {
    let mut left = NativeSession::new();
    left.apply("solid.box", &box_params(5)).unwrap();
    let mut right = NativeSession::new();
    right.apply("solid.box", &box_params(6)).unwrap();
    let left_archive = left.save_archive_bytes().unwrap();
    let (_, journal) = verified_head(&left_archive).unwrap();
    let mut mixed = right.save_archive_bytes().unwrap();
    let (head, _) = verified_head(&mixed).unwrap();
    mixed.truncate(HEAD_HEADER + head.len());
    mixed.extend_from_slice(journal);
    let (mut restored, history) = NativeSession::from_archive_bytes(&mixed).unwrap();
    assert!(matches!(history, ArchiveHistory::HeadOnly { .. }));
    assert_eq!(restored.save_bytes().unwrap(), right.save_bytes().unwrap());
    assert!(restored.apply("edit.undo", &json!({})).is_err());
}
