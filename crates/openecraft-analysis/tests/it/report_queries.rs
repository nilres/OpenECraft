use openecraft_analysis::reports::builtin;
use openecraft_core::ext::Report;
use openecraft_core::model::Project;
use std::sync::Arc;
use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::model::{ReportId, ReportKind};
use openecraft_i18n::{with_lang, Lang};

fn analysis(prj: &Project, cache: &mut QueryDb, reports: &[Report]) -> Analysis {
    let mut an = cache.analyse(prj);
    an.set_reports(reports.iter().cloned());
    an
}

fn example(key: &str) -> Project {
    (openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == key).unwrap().build)()
}

const MIGRATED: [ReportKind; 2] = [ReportKind::RackElevation, ReportKind::PvStrings];

#[test]
fn a_report_that_declares_its_reads_is_kept_by_an_unrelated_edit_and_computed_again_by_its_own() {
    let reports = builtin();
    let mut prj = example("conveyor");
    let mut cache = QueryDb::default();
    let first = analysis(&prj, &mut cache, &reports);
    let before: Vec<_> = MIGRATED.iter().map(|k| first.report(&prj, *k).unwrap()).collect();
    assert_eq!(first.reports_computed(), 2);

    // A page and the project info are not read: same tables, nothing computed.
    prj.info.name.push('x');
    prj.pages[0].description.push('x');
    let second = analysis(&prj, &mut cache, &reports);
    for (k, old) in MIGRATED.iter().zip(&before) {
        assert!(Arc::ptr_eq(old, &second.report(&prj, *k).unwrap()), "{k:?}");
    }
    assert_eq!(second.reports_computed(), 2);

    // The layout is read: computed again; tables that come out equal stay the same.
    prj.layout.wire_reserve += 1.0;
    let third = analysis(&prj, &mut cache, &reports);
    for (k, old) in MIGRATED.iter().zip(&before) {
        assert!(Arc::ptr_eq(old, &third.report(&prj, *k).unwrap()), "{k:?}");
    }
    assert_eq!(third.reports_computed(), 4);

    // The parts are read too.
    prj.parts.push(Default::default());
    let fourth = analysis(&prj, &mut cache, &reports);
    fourth.report(&prj, ReportKind::PvStrings).unwrap();
    assert_eq!(fourth.reports_computed(), 5);
}

#[test]
fn a_change_of_the_layout_changes_the_table() {
    let reports = builtin();
    let mut prj = example("conveyor");
    let mut cache = QueryDb::default();
    let before = analysis(&prj, &mut cache, &reports).report(&prj, ReportKind::RackElevation).unwrap();
    assert!(before.rows.is_empty(), "the example has no rack");
    prj.layout.enclosures.clear();
    prj.layout.enclosures.push(Default::default());
    prj.layout.enclosures[0].build.system = openecraft_core::panel::rack::RACK_SYSTEM.into();
    let after = analysis(&prj, &mut cache, &reports).report(&prj, ReportKind::RackElevation).unwrap();
    assert!(!after.rows.is_empty());
}

#[test]
fn wrapped_reports_equal_the_direct_run_on_the_examples() {
    let reports = builtin();
    for e in openecraft_core::sample::EXAMPLES {
        let prj = (e.build)();
        let an = analysis(&prj, &mut QueryDb::default(), &reports);
        for r in &reports {
            let direct = (r.run)(&prj, &an).unwrap_or_default();
            assert_eq!(*an.report(&prj, ReportId::new(&r.name)).unwrap(), direct, "{} in {}", r.name, e.key);
        }
    }
}

#[test]
fn a_wrapped_report_is_computed_again_with_every_analysis() {
    let reports = builtin();
    let prj = example("conveyor");
    let mut cache = QueryDb::default();
    let (first, second) = (analysis(&prj, &mut cache, &reports), analysis(&prj, &mut cache, &reports));
    let toc = ReportId::new(ReportKind::TableOfContents.name());
    let a = first.report(&prj, toc).unwrap();
    let b = second.report(&prj, toc).unwrap();
    assert_eq!(a, b);
    // Computed again, but an equal table stays the same one (early cut-off).
    assert!(Arc::ptr_eq(&a, &b));
    assert_eq!(second.reports_computed(), 2);
}

#[test]
fn a_switch_of_the_language_computes_the_reports_again() {
    let reports = builtin();
    let prj = example("conveyor");
    let an = with_lang(Lang::En, || analysis(&prj, &mut QueryDb::default(), &reports));
    let ask = |lang| with_lang(lang, || an.report(&prj, ReportKind::PvStrings).unwrap());
    let (en, de) = (ask(Lang::En), ask(Lang::De));
    assert_ne!(en.rows, de.rows);
    assert!(Arc::ptr_eq(&de, &ask(Lang::De)));
    assert_eq!(an.reports_computed(), 2);
}

#[test]
fn a_report_asked_for_by_a_report_does_not_lock_up() {
    let mut reports = builtin();
    let inner = reports[0].name.clone();
    let asked = inner.clone();
    reports.push(Report {
        name: "outer".into(),
        title: openecraft_core::params::Text::Borrowed("Outer"),
        keywords: Vec::new(),
        run: Arc::new(move |prj, an| Ok((*an.report(prj, ReportId::new(&asked)).unwrap()).clone())),
        reads: None,
        areas: Vec::new(),
        stamp: None,
    });
    let prj = example("conveyor");
    let an = analysis(&prj, &mut QueryDb::default(), &reports);
    assert_eq!(*an.report(&prj, ReportId::new("outer")).unwrap(), *an.report(&prj, ReportId::new(&inner)).unwrap());
}

const DIAGRAMS: [ReportKind; 3] = [ReportKind::TerminalDiagram, ReportKind::TerminalStripOverview, ReportKind::DeviceConnections];

/// An example with strips: the terminal diagram has rows.
fn with_strips() -> (&'static str, Project) {
    let e = openecraft_core::sample::EXAMPLES
        .iter()
        .find(|e| {
            let prj = (e.build)();
            let an = analysis(&prj, &mut QueryDb::default(), &builtin());
            !an.report(&prj, ReportKind::TerminalDiagram).unwrap().rows.is_empty() && !an.report(&prj, ReportKind::DeviceConnections).unwrap().rows.is_empty()
        })
        .expect("an example with terminal strips");
    (e.key, (e.build)())
}

#[test]
fn the_diagram_reports_declare_their_reads_and_are_kept_by_what_they_do_not_read() {
    let reports = builtin();
    for k in DIAGRAMS {
        assert!(reports.iter().find(|r| r.name == k.name()).unwrap().reads.is_some(), "{k:?} declares its reads");
    }
    let (_, mut prj) = with_strips();
    let mut cache = QueryDb::default();
    let first = analysis(&prj, &mut cache, &reports);
    let before: Vec<_> = DIAGRAMS.iter().map(|k| first.report(&prj, *k).unwrap()).collect();
    assert_eq!(first.reports_computed(), 3);

    // The info, the forms, the revisions, the report blocks and the counter of ids are not read; neither is
    // another analysis of the same project.
    prj.info.name.push('x');
    prj.revisions.push(Default::default());
    prj.report_blocks.push(Default::default());
    prj.next_id += 10;
    for _ in 0..2 {
        let an = analysis(&prj, &mut cache, &reports);
        for (k, old) in DIAGRAMS.iter().zip(&before) {
            assert!(Arc::ptr_eq(old, &an.report(&prj, *k).unwrap()), "{k:?}");
        }
        assert_eq!(an.reports_computed(), 3);
        assert!(an.reports_undeclared().is_empty());
    }

    // A page is read by all three.
    prj.pages[0].description.push('x');
    let an = analysis(&prj, &mut cache, &reports);
    for k in DIAGRAMS {
        an.report(&prj, k).unwrap();
    }
    assert_eq!(an.reports_computed(), 6);

    // The project outside the pages (the strips with their spares) is read by the diagram and the overview.
    let strip = openecraft_core::strips::strip_tags(&prj).into_iter().next().expect("a strip");
    prj.strips.entry(strip.clone()).or_default().spares += 3;
    let an = analysis(&prj, &mut cache, &reports);
    let overview = an.report(&prj, ReportKind::TerminalStripOverview).unwrap();
    assert!(overview.rows.iter().any(|r| r[0] == strip && r[4] == prj.strips.get(&strip).unwrap().spares.to_string()));
    assert_eq!(an.reports_computed(), 7, "only the report that was asked for ran");
    assert!(an.reports_undeclared().is_empty());
}

#[test]
fn a_change_of_the_connections_recomputes_the_reports_that_read_them() {
    let reports = builtin();
    let (_, mut prj) = with_strips();
    let mut cache = QueryDb::default();
    let first = analysis(&prj, &mut cache, &reports);
    let before = first.report(&prj, ReportKind::DeviceConnections).unwrap();
    // A wire that connects two pins changes the connections and the table of the device connections.
    let page = prj.pages.iter().position(|p| p.wires.len() > 1).expect("a page with wires");
    prj.pages[page].wires.pop();
    let an = analysis(&prj, &mut cache, &reports);
    let after = an.report(&prj, ReportKind::DeviceConnections).unwrap();
    assert_eq!(an.reports_computed(), 2);
    assert_ne!(before.rows, after.rows);
    assert_eq!(*after, (reports.iter().find(|r| r.name == ReportKind::DeviceConnections.name()).unwrap().run)(&prj, &an).unwrap());
}

/// A report that counts the connections, declaring `areas`.
fn counting(name: &str, areas: Vec<openecraft_core::report_queries::Area>) -> Report {
    use openecraft_core::table::Table;
    Report {
        name: name.into(),
        title: openecraft_core::params::Text::Borrowed("Counting"),
        keywords: Vec::new(),
        run: Arc::new(|_, an| Ok(Table { rows: vec![vec![an.connections.len().to_string()]], ..Default::default() })),
        reads: Some(Arc::new(|rd| Ok(Table { rows: vec![vec![rd.connections().len().to_string()]], ..Default::default() }))),
        areas,
        stamp: None,
    }
}

#[test]
fn a_report_that_reads_an_area_it_did_not_declare_is_never_stale_even_when_another_report_synced_it() {
    use openecraft_core::report_queries::Area;
    let mut reports = builtin();
    reports.push(counting("wrong", vec![Area::Layout]));
    let (_, mut prj) = with_strips();
    let mut cache = QueryDb::default();
    let first = analysis(&prj, &mut cache, &reports);
    // Another report syncs the connections first, so the read of "wrong" finds the input.
    first.report(&prj, ReportKind::DeviceConnections).unwrap();
    let before = first.report(&prj, ReportId::new("wrong")).unwrap();
    assert!(first.reports_undeclared().iter().any(|(n, a)| n == "wrong" && *a == Area::Connections));
    let page = prj.pages.iter().position(|p| p.wires.len() > 1).expect("a page with wires");
    prj.pages[page].wires.pop();
    let an = analysis(&prj, &mut cache, &reports);
    // Asked for alone after the edit: the table follows.
    let after = an.report(&prj, ReportId::new("wrong")).unwrap();
    assert_ne!(before.rows, after.rows);
    assert_eq!(*after, (reports.last().unwrap().run)(&prj, &an).unwrap());
    assert!(!an.reports_undeclared().is_empty());
}

#[test]
fn a_report_that_declares_reads_without_areas_is_computed_again_with_every_analysis() {
    let mut reports = builtin();
    reports.push(counting("no_areas", Vec::new()));
    let (_, mut prj) = with_strips();
    let mut cache = QueryDb::default();
    let before = analysis(&prj, &mut cache, &reports).report(&prj, ReportId::new("no_areas")).unwrap();
    let page = prj.pages.iter().position(|p| p.wires.len() > 1).expect("a page with wires");
    prj.pages[page].wires.pop();
    let an = analysis(&prj, &mut cache, &reports);
    let after = an.report(&prj, ReportId::new("no_areas")).unwrap();
    assert_ne!(before.rows, after.rows);
}
