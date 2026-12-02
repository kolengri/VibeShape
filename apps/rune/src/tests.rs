use super::*;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

fn tap(rt: &mut Runtime<Editor>, key: &str) {
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    let (x, y) = rt.find(key).expect(key);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
}

fn enter(rt: &mut Runtime<Editor>, key: &str, value: &str) {
    tap(rt, key);
    rt.key(KeyEvent {
        key: Key::Command('a'),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    });
    rt.paste(value);
    rt.frame(1.0 / 60.0);
}

#[test]
fn edit_rebuild_undo_and_reject_invalid_geometry_through_controls() {
    let mut rt = Runtime::new(
        Editor::default(),
        view,
        (1000.0, 660.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.frame(0.0);
    tap(&mut rt, "edit-model");
    enter(&mut rt, "width", "84");
    tap(&mut rt, "apply");
    assert_eq!(rt.state.document.dimensions().width, 84.0);
    assert!((rt.state.solid.as_ref().unwrap().volume() - 67_200.0).abs() < 1e-5);
    tap(&mut rt, "undo");
    assert_eq!(rt.state.document.dimensions().width, 60.0);
    tap(&mut rt, "redo");
    assert_eq!(rt.state.document.dimensions().width, 84.0);
    let committed = rt.state.document.clone();
    enter(&mut rt, "height", "0");
    tap(&mut rt, "apply");
    assert!(!rt.state.message.is_empty());
    assert_eq!(rt.state.document, committed);
    assert!((rt.state.solid.as_ref().unwrap().volume() - 67_200.0).abs() < 1e-5);
}

#[test]
fn referenced_dimensions_and_variable_edits_commit_together() {
    let mut rt = Runtime::new(
        Editor::default(),
        view,
        (1100.0, 760.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.frame(0.0);
    tap(&mut rt, "variables");
    enter(&mut rt, "variable-table", "wall = 2.5 mm\nspan = 8 * #wall");
    enter(&mut rt, "width", "2 * #span");
    tap(&mut rt, "apply");
    assert_eq!(
        rt.state.document.dimensions().width,
        40.0,
        "error {:?}, fields {:?}, variables {:?}",
        rt.state.message,
        rt.state.fields.each_ref().map(|f| &f.text),
        rt.state.variables.text
    );
    assert_eq!(rt.state.document.dimension_expressions()[0], "2 * #span");
    assert_eq!(rt.state.document.variables().len(), 2);
    tap(&mut rt, "undo");
    assert!(rt.state.document.variables().is_empty());
    assert_eq!(rt.state.document.dimensions().width, 60.0);
}
