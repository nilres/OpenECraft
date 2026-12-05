use openecraft_core::ext::{Check, CheckQueries, Reads};
use openecraft_core::model::Project;
use openecraft_core::ext::Scope;
use openecraft_core::model::{DeviceData, PartRef};
use openecraft_core::sample::EXAMPLES;

fn declared(name: &str) -> Check {
    openecraft_analysis::checks::builtin().into_iter().find(|c| c.name == name).unwrap()
}

fn stale_mark() -> openecraft_core::model::mounting::MountingMark {
    openecraft_core::model::mounting::MountingMark { item: 999_999, ..Default::default() }
}

#[test]
fn mounting_marks_follow_their_edits_and_ignore_the_rest() {
    let (check, mut q, mut prj) = (declared("mounting_marks"), CheckQueries::default(), Project::default());
    assert!(q.issues(&check, &prj).unwrap().is_empty());
    let first = q.recomputed();
    prj.mounting_marks.push(stale_mark());
    let found = q.issues(&check, &prj).unwrap();
    assert_eq!(found.len(), 1, "a mark of an item that does not exist");
    assert_eq!(q.recomputed(), first + 1);
    assert_eq!(found, (check.run)(&prj, &openecraft_core::analysis::Analysis::default()).unwrap(), "the query gives what the function gives");
    // An edit of something it does not read recomputes nothing.
    prj.info.name = "Other".into();
    prj.pages[0].name = "Renamed".into();
    prj.layout.wire_reserve += 10.0;
    prj.layout.duct_fill_limit += 1.0;
    assert_eq!(q.issues(&check, &prj).unwrap(), found);
    assert_eq!(q.recomputed(), first + 1);
    prj.mounting_marks.clear();
    assert!(q.issues(&check, &prj).unwrap().is_empty());
    assert_eq!(q.recomputed(), first + 2);
}

#[test]
fn integration_reports_a_blocked_part_until_it_is_released() {
    let (check, mut q, mut prj) = (declared("integration"), CheckQueries::default(), Project::default());
    prj.devices.insert("-K1".into(), DeviceData { parts: vec![PartRef { number: "P1".into(), count: 1, total: false }], ..Default::default() });
    assert!(q.issues(&check, &prj).unwrap().is_empty());
    let first = q.recomputed();
    prj.integration.items.entry("P1".into()).or_default().lifecycle = "obsolete".into();
    assert_eq!(q.issues(&check, &prj).unwrap().len(), 1);
    assert_eq!(q.recomputed(), first + 1);
    prj.cables.clear();
    prj.devices.get_mut("-K1").unwrap().parts[0].count = 5;
    prj.mounting_marks.push(stale_mark());
    assert_eq!(q.issues(&check, &prj).unwrap().len(), 1);
    assert_eq!(q.recomputed(), first + 1, "a mounting mark is not read");
    prj.integration.items.get_mut("P1").unwrap().lifecycle = "active".into();
    assert!(q.issues(&check, &prj).unwrap().is_empty());
    assert_eq!(q.recomputed(), first + 2);
}

#[test]
fn a_changed_language_recomputes_the_texts() {
    let (check, mut q, mut prj) = (declared("mounting_marks"), CheckQueries::default(), Project::default());
    prj.mounting_marks.push(stale_mark());
    openecraft_i18n::with_lang(openecraft_i18n::Lang::En, || q.issues(&check, &prj));
    let n = q.recomputed();
    openecraft_i18n::with_lang(openecraft_i18n::Lang::En, || q.issues(&check, &prj));
    assert_eq!(q.recomputed(), n);
    openecraft_i18n::with_lang(openecraft_i18n::Lang::De, || q.issues(&check, &prj));
    assert_eq!(q.recomputed(), n + 1);
}

#[test]
fn a_check_of_a_plain_function_is_not_asked_and_is_global_unless_said() {
    let mut q = CheckQueries::default();
    let all = openecraft_analysis::checks::builtin();
    let wrapped = all.iter().find(|c| c.name == "devices").unwrap();
    assert!(matches!(wrapped.reads, Reads::Everything) && q.issues(wrapped, &Project::default()).is_none());
    assert_eq!(wrapped.scope, Scope::Global);
    assert_eq!(declared("climate").scope, Scope::Local);
}

#[test]
fn declared_checks_give_the_same_issues_as_their_function_on_the_examples() {
    let mut q = CheckQueries::default();
    for e in EXAMPLES {
        let prj = (e.build)();
        for name in ["mounting_marks", "integration", "irregular_tags", "enclosure_models"] {
            let check = declared(name);
            let direct = (check.run)(&prj, &openecraft_core::analysis::Analysis::default()).unwrap();
            assert_eq!(q.issues(&check, &prj).unwrap(), direct, "{} on {}", name, e.key);
        }
    }
}
