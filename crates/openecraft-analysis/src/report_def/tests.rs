use super::*;
use crate::reports::table;
use openecraft_core::analysis::Analysis;
use openecraft_core::forms::{ReportColumn, ReportSort};
use openecraft_core::model::{Page, PageKind, ReportKind};
use openecraft_core::sample::{demo_project, EXAMPLES};

fn col(header: &str, format: &str, width: f32) -> ReportColumn {
    ReportColumn { header: header.into(), format: format.into(), width, optional: false }
}

/// The table of contents as a definition.
fn table_of_contents() -> ReportDef {
    ReportDef {
        name: "table_of_contents".into(),
        root: ReportRoot::Page,
        columns: vec![
            col("Page", "page.name", 1.0),
            ReportColumn { optional: true, ..col("Document kind", "page.document", 1.0) },
            col("Description", "page.description", 4.0),
            col("Type", "page.type", 2.0),
            col("Devices", "page.symbols", 1.0),
        ],
        ..ReportDef::default()
    }
}

/// The equality harness of the plan (decision 5): a definition gives the table of the
/// report function, cell by cell, on the demo and on every example project.
fn assert_same(def: &ReportDef, kind: ReportKind) {
    let projects = std::iter::once(("demo", demo_project())).chain(EXAMPLES.iter().map(|e| (e.key, (e.build)())));
    for (name, prj) in projects {
        let old = table(&prj, &Analysis::build(&prj), kind);
        let new = run(&prj, def).unwrap();
        assert_eq!(new.headers, old.headers, "{name}: headers");
        assert_eq!(new.widths, old.widths, "{name}: widths");
        for (i, (a, b)) in new.rows.iter().zip(&old.rows).enumerate() {
            assert_eq!(a, b, "{name}: row {i}");
        }
        assert_eq!(new.rows.len(), old.rows.len(), "{name}: rows");
        assert_eq!(new.targets, old.targets, "{name}: targets");
    }
}

#[test]
fn the_table_of_contents_runs_from_a_definition_equal_to_its_function() {
    assert_same(&table_of_contents(), ReportKind::TableOfContents);
}

#[test]
fn a_filter_and_sorts_choose_and_order_the_rows() {
    let prj = demo_project();
    let def = ReportDef {
        filter: "page.symbols > 0".into(),
        sorts: vec![ReportSort { format: "page.symbols".into(), descending: true }],
        columns: vec![col("Page", "page.name", 1.0), col("Devices", "page.symbols", 1.0)],
        ..ReportDef::default()
    };
    let t = run(&prj, &def).unwrap();
    let counts: Vec<usize> = t.rows.iter().map(|r| r[1].parse().unwrap()).collect();
    assert!(!counts.is_empty() && counts.iter().all(|&n| n > 0));
    assert!(counts.windows(2).all(|w| w[0] >= w[1]), "{counts:?}");
    assert_eq!(counts.len(), prj.pages.iter().filter(|p| !p.symbols.is_empty()).count());
}

#[test]
fn a_format_that_does_not_parse_is_refused_and_an_empty_optional_column_left_out() {
    let prj = demo_project();
    let bad = ReportDef { columns: vec![col("Page", "page.name &", 1.0)], ..ReportDef::default() };
    assert!(run(&prj, &bad).is_err());
    let def = ReportDef { columns: vec![col("Page", "page.name", 0.0), ReportColumn { optional: true, ..col("Nothing", "\"\"", 1.0) }], ..ReportDef::default() };
    let t = run(&prj, &def).unwrap();
    assert_eq!(t.headers.len(), 1);
    assert_eq!(t.widths, vec![1.0]);
}

#[test]
fn a_name_the_objects_of_the_root_do_not_have_is_refused_wherever_it_stands() {
    let prj = demo_project();
    let name = || vec![col("Page", "page.name", 1.0)];
    let sort = vec![ReportSort { format: "page.symbolz".into(), descending: false }];
    let wrong = [
        ReportDef { filter: "page.symbolz > 0".into(), columns: name(), ..ReportDef::default() },
        ReportDef { sorts: sort, columns: name(), ..ReportDef::default() },
        ReportDef { columns: vec![col("Devices", "page.symbolz", 1.0)], ..ReportDef::default() },
        ReportDef { root: ReportRoot::Cable, columns: vec![col("Devices", "page.symbolz", 1.0)], ..ReportDef::default() },
    ];
    for def in wrong {
        let error = run(&prj, &def).unwrap_err();
        assert!(error.contains("page.symbolz"), "{error}");
    }
    // Only some functions are terminals: their properties are no mistake in a filter of functions.
    let terminals = ReportDef { root: ReportRoot::Function, filter: "terminal.strip <> \"\"".into(), columns: vec![col("Strip", "terminal.strip", 1.0)], ..ReportDef::default() };
    let t = run(&prj, &terminals).unwrap();
    assert!(!t.rows.is_empty() && t.rows.iter().all(|r| r[0].starts_with(['-', '=', '+'])), "{:?}", t.rows);
}

#[test]
fn a_sort_compares_all_rows_the_same_way() {
    let mut prj = Project::default();
    prj.pages = ["10", "2a", "1.10", "9", "1.9", "-5", "-4x", "-3"].iter().zip(1..).map(|(n, id)| Page::new(id, n, "", PageKind::Schematic)).collect();
    let def = ReportDef { sorts: vec![ReportSort { format: "page.name".into(), descending: false }], columns: vec![col("Page", "page.name", 1.0)], ..ReportDef::default() };
    let names: Vec<String> = run(&prj, &def).unwrap().rows.into_iter().map(|mut r| r.remove(0)).collect();
    assert_eq!(names, ["-3", "-4x", "-5", "1.9", "1.10", "2a", "9", "10"]);

    let power = |x: f64, unit: &str| Value::quantity(x, UnitGroup::Power.unit(unit).unwrap());
    let (small, large) = (power(900.0, "W"), power(1.5, "kW"));
    assert!(all_amounts([&large, &Value::Empty, &small].into_iter()));
    assert_eq!(compare(&small, &large, true), Ordering::Less);
    assert_eq!(compare(&Value::Empty, &small, true), Ordering::Less);
    assert!(!all_amounts([&small, &Value::Num(1.0)].into_iter()), "a quantity and a number have no common value");
    assert!(!all_amounts([&Value::Num(1.0), &Value::Text("2".into())].into_iter()));
    assert!(!all_amounts([&Value::Empty].into_iter()));
}
