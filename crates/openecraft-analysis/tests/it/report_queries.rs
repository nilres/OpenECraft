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
    });
    let prj = example("conveyor");
    let an = analysis(&prj, &mut QueryDb::default(), &reports);
    assert_eq!(*an.report(&prj, ReportId::new("outer")).unwrap(), *an.report(&prj, ReportId::new(&inner)).unwrap());
}
