use vibeshape_document::{Dimensions, Document, DocumentError, MAX_FILE_BYTES, Variable};

fn expressions(sources: [&str; 3]) -> [String; 3] {
    sources.map(str::to_owned)
}

fn variable(name: &str, expression: &str) -> Variable {
    Variable {
        name: name.into(),
        expression: expression.into(),
    }
}

#[test]
fn evaluates_forward_references_and_dimensional_arithmetic_in_canonical_units() {
    let mut document = Document::default();
    let sources = expressions([
        " #width  ",
        "#depth",
        "#ratio * 1 in + (#angle / 90 deg) * 1 ft + .25e1 cm + 125 um + .001 m + 2. * 1 mm",
    ]);
    let table = vec![
        variable("depth", "#width / 2 + 0.5 cm"),
        variable("width", "2 * (10 mm + 1 cm)"),
        variable("ratio", "#depth / #width"),
        variable("angle", "180 deg / 2"),
        variable("Radians", "#angle / 1 rad"),
    ];
    document.set_parameters(sources, table.clone()).unwrap();
    let result = document.dimensions();
    assert_eq!((result.width, result.depth), (40.0, 25.0));
    assert!((result.height - 348.8).abs() < 1e-12);
    assert_eq!(document.dimension_expressions()[0], "#width");
    assert_eq!(document.variables(), table);

    let mut reversed = table;
    reversed.reverse();
    document
        .set_parameters(document.dimension_expressions(), reversed.clone())
        .unwrap();
    assert_eq!(document.dimensions(), result);
    assert_eq!(document.variables(), reversed);
}

#[test]
fn stores_sources_in_history_and_round_trips_atomic_table_edits() {
    let mut document = Document::default();
    let before = document.clone();
    let original = expressions(["#width", "#width_extra", "20"]);
    let original_table = vec![
        variable("width_extra", "#width+ #Width"),
        variable("width", "3 cm"),
        variable("Width", "5 mm"),
    ];
    document
        .set_parameters(original.clone(), original_table.clone())
        .unwrap();
    let after_original = document.clone();
    let renamed = expressions(["#span", "#width_extra", "20"]);
    let renamed_table = vec![
        variable("width_extra", "#span+ #Width"),
        variable("span", "3 cm"),
        variable("Width", "5 mm"),
    ];
    document
        .set_parameters(renamed.clone(), renamed_table.clone())
        .unwrap();
    let after_rename = document.clone();
    assert_eq!(after_rename.dimensions(), after_original.dimensions());
    assert_ne!(after_rename, after_original);
    assert!(document.undo());
    assert_eq!(document.dimension_expressions(), original);
    assert_eq!(document.variables(), original_table);
    let bytes = document.to_bytes().unwrap();
    let mut restored = Document::from_bytes(&bytes).unwrap();
    assert_eq!(restored, document);
    assert!(restored.redo());
    assert_eq!(restored, after_rename);
    assert_eq!(restored.dimension_expressions(), renamed);
    assert_eq!(restored.variables(), renamed_table);
    assert!(restored.undo());
    assert!(restored.undo());
    assert_eq!(restored.dimensions(), before.dimensions());
    assert!(restored.variables().is_empty());
    assert_eq!(
        restored.dimension_expressions(),
        before.dimension_expressions()
    );
}

#[test]
fn numeric_edits_retain_the_table_and_unmoved_expressions() {
    let mut document = Document::default();
    document
        .set_parameters(
            expressions(["#span", "#span / 2", "-(--(-20mm))"]),
            vec![variable("span", " +4 cm ")],
        )
        .unwrap();
    let before = document.clone();
    let dimensions = Dimensions {
        width: 70.0,
        ..document.dimensions()
    };
    document.set_dimensions(dimensions).unwrap();
    assert_eq!(document.dimensions(), dimensions);
    assert_eq!(
        document.dimension_expressions(),
        expressions(["70 mm", "#span / 2", "-(--(-20mm))"])
    );
    assert_eq!(document.variables(), &[variable("span", "+4 cm")]);
    assert!(document.undo());
    assert_eq!(
        document.dimension_expressions(),
        before.dimension_expressions()
    );
    assert!(document.can_redo());
    document.set_dimensions(document.dimensions()).unwrap();
    assert!(document.can_redo());
}

#[test]
fn invalid_tables_and_dimension_edits_leave_history_and_redo_intact() {
    let mut document = Document::default();
    document
        .set_parameters(
            expressions(["#span", "40 mm", "20 mm"]),
            vec![variable("span", "60 mm")],
        )
        .unwrap();
    document
        .set_parameters(
            expressions(["#span", "45 mm", "20 mm"]),
            vec![variable("span", "70 mm")],
        )
        .unwrap();
    assert!(document.undo());
    let before = document.clone();
    document
        .set_parameters(
            expressions([" #span ", "40 mm", "20 mm"]),
            vec![variable("span", " 60 mm ")],
        )
        .unwrap();
    assert_eq!(document, before);

    for (table, diagnostic) in [
        (vec![variable("span", "#missing + 1 mm")], "does not exist"),
        (
            vec![variable("span", "#next"), variable("next", "#span")],
            "cyclic",
        ),
        (vec![variable("span", "1 mm + 1")], "matching dimensions"),
        (vec![variable("span", "1 mm / -0")], "division by zero"),
        (vec![variable("span", "1 m / 2 rad")], "cannot combine"),
        (vec![variable("span", "1 mm * 1 mm")], "scalar operand"),
        (vec![variable("span", "1 parsec")], "unsupported unit"),
        (vec![variable("span", "1e308 * 2")], "finite"),
        (vec![variable("span", "1e400")], "finite"),
        (vec![variable("Span", "1 mm")], "does not exist"),
        (vec![variable("2span", "1 mm")], "invalid name"),
        (
            vec![variable("span", "10 mm"), variable("span", "11 mm")],
            "duplicate variable",
        ),
        (
            vec![variable("span", "10 mm"), variable("unused", "cos(0)")],
            "expected a number",
        ),
    ] {
        let error = document
            .set_parameters(document.dimension_expressions(), table)
            .unwrap_err();
        assert!(error.to_string().contains(diagnostic), "{error}");
        assert_eq!(document, before);
    }

    for source in [
        "1 + 1", "#scalar", "90 deg", "0 mm", "-1 mm", "101 m", "2^2 mm", "2,5 mm", "##span",
    ] {
        assert!(
            document
                .set_parameters(
                    expressions([source, "40", "20"]),
                    vec![variable("span", "60 mm"), variable("scalar", "3")],
                )
                .is_err(),
            "accepted {source}"
        );
        assert_eq!(document, before);
    }
    assert!(document.redo());
    assert_eq!(document.dimensions().width, 70.0);
}

#[test]
fn checks_nesting_source_and_dependency_budgets_independently_of_order() {
    let mut document = Document::default();
    let nested = |count: usize| format!("{}1 mm{}", "(".repeat(count), ")".repeat(count));
    let dimensions = |width: String| [width, "40".into(), "20".into()];
    document
        .set_parameters(dimensions(nested(32)), vec![])
        .unwrap();
    assert!(
        document
            .set_parameters(dimensions(nested(33)), vec![])
            .is_err()
    );
    let spaced = |count| format!("1{} mm", "\u{3000}".repeat(count));
    document
        .set_parameters(dimensions(spaced(252)), vec![])
        .unwrap();
    assert!(
        document
            .set_parameters(dimensions(spaced(253)), vec![])
            .is_err()
    );

    let chain = |count| {
        (0..count)
            .map(|index| Variable {
                name: format!("v{index}"),
                expression: if index + 1 == count {
                    "25 mm".to_owned()
                } else {
                    format!("#v{}", index + 1)
                },
            })
            .collect::<Vec<_>>()
    };
    document
        .set_parameters(dimensions("#v0".into()), chain(256))
        .unwrap();
    assert_eq!(document.dimensions().width, 25.0);
    let before = document.clone();
    let mut too_deep = chain(257);
    for _ in 0..2 {
        let error = document
            .set_parameters(dimensions("#v0".into()), too_deep.clone())
            .unwrap_err();
        assert!(error.to_string().contains("dependency depth"));
        assert_eq!(document, before);
        too_deep.reverse();
    }
}

#[test]
fn validates_every_v2_checkpoint_and_rejects_stale_or_extra_authority() {
    let mut document = Document::default();
    document
        .set_parameters(
            expressions(["#span", "20", "30"]),
            vec![variable("span", "3 cm")],
        )
        .unwrap();
    assert!(document.undo());
    let bytes = document.to_bytes().unwrap();
    let original: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    for (path, value) in [
        (
            "/history/checkpoints/1/dimensionExpressions/0",
            serde_json::json!("#missing"),
        ),
        (
            "/history/checkpoints/1/variables/0/expression",
            serde_json::json!(" #missing "),
        ),
        (
            "/history/checkpoints/1/variables/0",
            serde_json::json!(["span", "3 cm"]),
        ),
        (
            "/history/checkpoints/1/variables/0",
            serde_json::json!({"name":"span","expression":"3 cm","id":"unrecognized"}),
        ),
    ] {
        let mut tampered = original.clone();
        *tampered.pointer_mut(path).unwrap() = value;
        assert!(
            Document::from_bytes(&serde_json::to_vec(&tampered).unwrap()).is_err(),
            "accepted {path}"
        );
    }
}

#[test]
fn evicts_large_checkpoints_and_keeps_a_maximum_size_table_editable() {
    let mut document = Document::default();
    // JSON escaping makes each tab-sized vertical whitespace character occupy six bytes.
    let long_source = format!("1{}+1", "\u{000b}".repeat(252));
    let table: Vec<_> = (0..4096)
        .map(|index| variable(&format!("v{index}"), &long_source))
        .collect();
    document
        .set_parameters(expressions(["#v4095 * 30 mm", "40", "20"]), table.clone())
        .unwrap();
    assert!(document.can_undo());
    document
        .set_parameters(expressions(["#v4095 * 35 mm", "40", "20"]), table.clone())
        .unwrap();
    assert_eq!(document.dimensions().width, 70.0);
    assert!(!document.can_undo());
    let bytes = document.to_bytes().unwrap();
    assert!(bytes.len() > MAX_FILE_BYTES / 2 && bytes.len() <= MAX_FILE_BYTES);
    assert_eq!(Document::from_bytes(&bytes).unwrap(), document);

    let mut oversized_table = table;
    oversized_table.push(variable("extra", "1"));
    assert!(matches!(
        document.set_parameters(document.dimension_expressions(), oversized_table),
        Err(DocumentError::VariableLimit)
    ));
    assert_eq!(document.to_bytes().unwrap(), bytes);
}
