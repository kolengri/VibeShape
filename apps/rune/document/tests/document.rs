use std::fs;

use tempfile::tempdir;
use vibeshape_document::{
    Dimensions, Document, DocumentError, FILE_EXTENSION, MAX_FILE_BYTES, MAX_HISTORY_CHECKPOINTS,
};

const DEFAULT: Dimensions = Dimensions {
    width: 60.0,
    depth: 40.0,
    height: 20.0,
};
const WIDE: Dimensions = Dimensions {
    width: 80.0,
    ..DEFAULT
};
const TALL: Dimensions = Dimensions {
    height: 30.0,
    ..DEFAULT
};

const NATIVE_V1: &str = r#"{
  "format": "vibeshape-rune",
  "version": 1,
  "units": "mm",
  "model": {
    "kind": "rectangle-extrusion",
    "plane": "xy"
  },
  "history": {
    "cursor": 0,
    "checkpoints": [{"width": 60.0, "depth": 40.0, "height": 20.0}]
  }
}
"#;

#[test]
fn edits_undo_redo_and_branch_from_the_current_dimensions() {
    let mut document = Document::default();
    assert_eq!(document.dimensions(), DEFAULT);
    assert!(!document.can_undo());
    assert!(!document.can_redo());
    assert!(!document.undo());
    assert!(!document.redo());

    document.set_dimensions(WIDE).unwrap();
    document.set_dimensions(TALL).unwrap();
    assert!(document.can_undo());
    assert!(document.undo());
    assert_eq!(document.dimensions(), WIDE);
    assert!(document.undo());
    assert_eq!(document.dimensions(), DEFAULT);
    assert!(!document.undo());
    assert!(document.can_redo());
    assert!(document.redo());
    assert_eq!(document.dimensions(), WIDE);

    let mut cloned = document.clone();
    assert!(cloned.redo());
    assert_eq!(cloned.dimensions(), TALL);
    assert_eq!(document.dimensions(), WIDE);
    assert!(document.can_redo());
    let branch = Dimensions {
        depth: 90.0,
        ..WIDE
    };
    document.set_dimensions(branch).unwrap();
    assert_eq!(document.dimensions(), branch);
    assert!(!document.can_redo());
    assert!(!document.redo());
    assert!(document.undo());
    assert_eq!(document.dimensions(), WIDE);
}

#[test]
fn no_op_and_invalid_edits_preserve_redo() {
    let mut document = Document::new(DEFAULT).unwrap();
    document.set_dimensions(WIDE).unwrap();
    assert!(document.undo());
    document.set_dimensions(DEFAULT).unwrap();
    let invalid = Dimensions {
        width: f64::NAN,
        ..DEFAULT
    };
    assert!(matches!(
        document.set_dimensions(invalid),
        Err(DocumentError::InvalidDimension { name: "width", .. })
    ));
    assert_eq!(document.dimensions(), DEFAULT);
    assert!(!document.can_undo());
    assert!(document.redo());
    assert_eq!(document.dimensions(), WIDE);
    assert!(!document.can_redo());
}

#[test]
fn all_axes_require_finite_positive_bounded_values() {
    for value in [
        f64::NAN,
        f64::NEG_INFINITY,
        f64::INFINITY,
        -1.0,
        -0.0,
        0.0,
        100_000.01,
    ] {
        for (name, dimensions) in [
            (
                "width",
                Dimensions {
                    width: value,
                    ..DEFAULT
                },
            ),
            (
                "depth",
                Dimensions {
                    depth: value,
                    ..DEFAULT
                },
            ),
            (
                "height",
                Dimensions {
                    height: value,
                    ..DEFAULT
                },
            ),
        ] {
            assert!(
                matches!(Document::new(dimensions), Err(DocumentError::InvalidDimension { name: axis, .. }) if axis == name)
            );
        }
    }
    assert!(
        Document::new(Dimensions {
            width: 100_000.0,
            depth: 100_000.0,
            height: 100_000.0
        })
        .is_ok()
    );
}

#[test]
fn native_paths_and_bytes_round_trip_both_undo_and_redo() {
    let directory = tempdir().unwrap();
    let path = directory
        .path()
        .join("project")
        .with_extension(FILE_EXTENSION);
    fs::write(&path, NATIVE_V1).unwrap();
    let mut document = Document::open(&path).unwrap();
    assert_eq!(document.dimensions(), DEFAULT);
    let selected = Dimensions {
        width: 1.000_000_000_000_000_2,
        depth: f64::from_bits(1),
        height: 47.6,
    };
    document.set_dimensions(selected).unwrap();
    document.set_dimensions(TALL).unwrap();
    assert!(document.undo());
    document.save(&path).unwrap();

    let bytes = fs::read(&path).unwrap();
    assert_eq!(bytes, document.to_bytes().unwrap());
    assert_eq!(Document::from_bytes(&bytes).unwrap(), document);
    let output = std::str::from_utf8(&bytes).unwrap();
    assert!(output.starts_with("{\n  \"format\": \"vibeshape-rune\",\n  \"version\": 2,"));
    assert!(output.contains("\"kind\": \"rectangle-extrusion\""));
    assert!(output.contains("\"plane\": \"xy\""));
    assert!(output.ends_with("}\n"));
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    let mut reloaded = Document::open(&path).unwrap();
    assert_eq!(reloaded, document);
    assert_eq!(reloaded.dimensions(), selected);
    assert!(reloaded.undo());
    assert_eq!(reloaded.dimensions(), DEFAULT);
    assert!(reloaded.redo());
    assert_eq!(reloaded.dimensions(), selected);
    assert!(reloaded.redo());
    assert_eq!(reloaded.dimensions(), TALL);
    assert!(document.can_redo());
}

#[test]
fn upgrades_v1_numeric_checkpoints_without_losing_the_cursor() {
    let mut file: serde_json::Value = serde_json::from_str(NATIVE_V1).unwrap();
    file["history"] = serde_json::json!({
        "cursor": 1,
        "checkpoints": [DEFAULT, WIDE, TALL]
    });
    let bytes = serde_json::to_vec_pretty(&file).unwrap();
    let mut document = Document::from_bytes(&bytes).unwrap();
    assert_eq!(document.dimensions(), WIDE);
    assert_eq!(
        document.dimension_expressions(),
        ["80 mm", "40 mm", "20 mm"]
    );
    assert!(document.variables().is_empty());
    assert!(document.can_undo());
    assert!(document.can_redo());
    assert_eq!(
        Document::from_bytes(&document.to_bytes().unwrap()).unwrap(),
        document
    );
    assert!(document.undo());
    assert_eq!(document.dimensions(), DEFAULT);
    assert!(document.redo());
    assert!(document.redo());
    assert_eq!(document.dimensions(), TALL);
}

#[test]
fn saved_state_equality_includes_history_and_cursor() {
    let baseline = Document::default();
    let mut document = baseline.clone();
    document.set_dimensions(WIDE).unwrap();
    document.set_dimensions(DEFAULT).unwrap();
    let at_end = document.clone();
    assert_eq!(document.dimensions(), baseline.dimensions());
    assert_ne!(document, baseline);
    assert!(document.undo());
    assert!(document.undo());
    assert_eq!(document.dimensions(), at_end.dimensions());
    assert_ne!(document, at_end);
}

#[test]
fn rejects_unsupported_versions_before_interpreting_their_models() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("project.vshape-rune");
    for version in [0, 3, 1000] {
        fs::write(
            &path,
            format!(r#"{{"format":"vibeshape-rune","version":{version},"futureModel":null}}"#),
        )
        .unwrap();
        assert!(
            matches!(Document::open(&path), Err(DocumentError::UnsupportedVersion(actual)) if actual == version)
        );
    }
}

#[test]
fn rejects_malformed_and_incompatible_v1_data() {
    let substitutions = [
        ("vibeshape-rune", "other-format"),
        (r#""vibeshape-rune""#, r#"{"vibeshape-rune": null}"#),
        ("\"version\": 1", "\"version\": \"1\""),
        ("\"version\": 1", "\"version\": 1, \"version\": 1"),
        ("\"units\": \"mm\"", "\"units\": \"in\""),
        (r#""mm""#, r#"{"mm": null}"#),
        ("\"units\": \"mm\"", "\"units\": \"mm\", \"extra\": 0"),
        ("rectangle-extrusion", "circle-extrusion"),
        ("\"plane\": \"xy\"", "\"plane\": \"xz\""),
        (r#""xy""#, r#"{"xy": null}"#),
        ("\"plane\": \"xy\"", "\"plane\": \"xy\", \"extra\": 0"),
        ("\"cursor\": 0", "\"cursor\": -1"),
        ("\"cursor\": 0", "\"cursor\": 0, \"extra\": 0"),
        ("\"height\": 20.0", "\"height\": null"),
        ("\"height\": 20.0", "\"extra\": 20.0"),
        ("\"height\": 20.0", "\"height\": 20.0, \"extra\": 0"),
        ("\"height\": 20.0", "\"height\": 20.0, \"height\": 21.0"),
        ("\"height\": 20.0", "\"height\": 1e400"),
        (
            r#"{"width": 60.0, "depth": 40.0, "height": 20.0}"#,
            "[60.0, 40.0, 20.0]",
        ),
    ];
    let malformed = [
        NATIVE_V1.trim_end().strip_suffix('}').unwrap(),
        r#"["vibeshape-rune", 1, "mm", {"kind":"rectangle-extrusion","plane":"xy"}, {"cursor":0,"checkpoints":[{"width":60,"depth":40,"height":20}]}]"#,
        r#"{"format":"vibeshape-rune","version":1,"units":"mm","model":["rectangle-extrusion","xy"],"history":{"cursor":0,"checkpoints":[{"width":60,"depth":40,"height":20}]}}"#,
    ];
    let invalid_inputs = substitutions
        .into_iter()
        .map(|(before, after)| NATIVE_V1.replacen(before, after, 1))
        .chain(malformed.into_iter().map(str::to_owned));
    for invalid in invalid_inputs {
        assert!(
            matches!(
                Document::from_bytes(invalid.as_bytes()),
                Err(DocumentError::Json(_))
            ),
            "accepted {invalid}"
        );
    }
    assert!(matches!(
        Document::from_bytes(NATIVE_V1.replace("20.0", "0.0").as_bytes()),
        Err(DocumentError::InvalidDimension { name: "height", .. })
    ));
}

#[test]
fn checks_inactive_checkpoints_and_history_invariants() {
    let mut file: serde_json::Value = serde_json::from_str(NATIVE_V1).unwrap();
    let base = file["history"]["checkpoints"][0].clone();
    for history in [
        serde_json::json!({"cursor": 0, "checkpoints": []}),
        serde_json::json!({"cursor": 1, "checkpoints": [base]}),
        serde_json::json!({"cursor": 0, "checkpoints": [base, base]}),
    ] {
        file["history"] = history;
        let bytes = serde_json::to_vec(&file).unwrap();
        assert!(matches!(
            Document::from_bytes(&bytes),
            Err(DocumentError::InvalidHistory(_))
        ));
    }

    let invalid_redo = Dimensions { width: 0.0, ..WIDE };
    file["history"] = serde_json::json!({"cursor": 0, "checkpoints": [base, invalid_redo]});
    let bytes = serde_json::to_vec(&file).unwrap();
    assert!(matches!(
        Document::from_bytes(&bytes),
        Err(DocumentError::InvalidDimension { name: "width", .. })
    ));
}

#[test]
fn continues_editing_at_the_retention_limit_and_rejects_over_limit_input() {
    let mut document = Document::default();
    let checkpoint = |n: usize| {
        let value = f64::from_bits(f64::MIN_POSITIVE.to_bits() + n as u64);
        Dimensions {
            width: value,
            depth: value,
            height: value,
        }
    };
    for n in 1..=MAX_HISTORY_CHECKPOINTS + 2 {
        document.set_dimensions(checkpoint(n)).unwrap();
    }
    assert_eq!(
        document.dimensions(),
        checkpoint(MAX_HISTORY_CHECKPOINTS + 2)
    );
    let bytes = document.to_bytes().unwrap();
    assert!(bytes.len() <= MAX_FILE_BYTES);
    assert_eq!(Document::from_bytes(&bytes).unwrap(), document);

    let mut file: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let checkpoints = file["history"]["checkpoints"].as_array_mut().unwrap();
    assert_eq!(checkpoints.len(), MAX_HISTORY_CHECKPOINTS);
    checkpoints.push(serde_json::json!({
        "dimensionExpressions": ["80 mm", "40 mm", "20 mm"],
        "variables": []
    }));
    let excess = serde_json::to_vec(&file).unwrap();
    assert!(excess.len() < MAX_FILE_BYTES);
    let error = Document::from_bytes(&excess).unwrap_err();
    assert!(error.to_string().contains("checkpoint limit"));

    for _ in 1..MAX_HISTORY_CHECKPOINTS {
        assert!(document.undo());
    }
    assert_eq!(document.dimensions(), checkpoint(3));
    assert!(!document.undo());
    document.set_dimensions(WIDE).unwrap();
    assert!(!document.redo());
    assert!(document.undo());
    assert_eq!(document.dimensions(), checkpoint(3));
}

#[test]
fn input_has_an_inclusive_file_size_limit() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("project.vshape-rune");
    let mut bytes = NATIVE_V1.as_bytes().to_vec();
    bytes.resize(MAX_FILE_BYTES, b' ');
    fs::write(&path, &bytes).unwrap();
    assert!(Document::open(&path).is_ok());
    assert!(Document::from_bytes(&bytes).is_ok());
    bytes.push(b' ');
    fs::write(&path, &bytes).unwrap();
    assert!(matches!(
        Document::open(&path),
        Err(DocumentError::FileTooLarge)
    ));
    assert!(matches!(
        Document::from_bytes(&bytes),
        Err(DocumentError::FileTooLarge)
    ));
}

#[test]
fn failed_save_preserves_the_destination_and_removes_temporary_files() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("project.vshape-rune");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("existing"), b"important").unwrap();
    assert!(matches!(
        Document::default().save(&path),
        Err(DocumentError::Io(_))
    ));
    assert!(matches!(
        Document::open(&path),
        Err(DocumentError::NotRegularFile)
    ));
    assert_eq!(fs::read(path.join("existing")).unwrap(), b"important");
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);

    let wrong_suffix = directory.path().join("project.json");
    fs::write(&wrong_suffix, b"important").unwrap();
    assert!(matches!(
        Document::default().save(&wrong_suffix),
        Err(DocumentError::InvalidExtension)
    ));
    assert_eq!(fs::read(&wrong_suffix).unwrap(), b"important");
}
