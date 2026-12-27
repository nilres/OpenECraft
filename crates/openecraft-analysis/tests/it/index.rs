use openecraft_core::index::*;

use openecraft_core::model::{InterruptionMode, Project};
use crate::design_crate::index::project;

fn targets(prj: &Project, idx: &Index, page: usize, n: usize) -> Vec<String> {
    let me = prj.pages[page].symbols[n].id;
    idx.interruption_targets(prj, "A", me).iter().map(|l| l.reference(prj)).collect()
}

#[test]
fn interruption_points_all_star_and_pairs() {
    let mut prj = project();
    let idx = Index::build(&prj);
    // In schematic order: page 1 x=60, page 1 x=300, page 2 x=60, page 2 x=200.
    assert_eq!(targets(&prj, &idx, 0, 1).len(), 3, "all others");

    prj.xref.interruptions = InterruptionMode::Star;
    let source = targets(&prj, &idx, 0, 1);
    assert_eq!(source.len(), 3, "the first point is the source");
    let leaf = targets(&prj, &idx, 1, 1);
    assert_eq!(leaf.len(), 1);
    assert!(leaf[0].starts_with("/1."), "{leaf:?}");

    prj.xref.interruptions = InterruptionMode::Pairs;
    let first = targets(&prj, &idx, 0, 1);
    let second = targets(&prj, &idx, 0, 0);
    assert_eq!((first.len(), second.len()), (1, 1));
    assert_eq!(first[0], idx.interruptions["A"].iter().find(|l| l.sym_id == prj.pages[0].symbols[0].id).unwrap().reference(&prj));
    let third = targets(&prj, &idx, 1, 0);
    assert!(third[0].starts_with("=A2/2."), "{third:?}");
    assert!(idx.interruption_targets(&prj, "nope", 1).is_empty());

    // An odd number of points: the last has no partner, the check says so.
    prj.pages[1].symbols.pop();
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(an.issues.iter().any(|i| i.message() == "Interruption point 'A' has no counterpart"));
}

#[test]
fn interruption_references_and_checks_respect_the_connection_scope() {
    let mut prj = project();
    for page in &mut prj.pages {
        for s in &mut page.symbols {
            s.values.insert("function.connection_scope".into(), if s.id % 2 == 0 { "CC1" } else { "CC2" }.into());
        }
    }
    let idx = Index::build(&prj);
    for page in &prj.pages {
        for s in &page.symbols {
            let targets = idx.interruption_targets(&prj, &s.interruption_key(), s.id);
            assert_eq!(targets.len(), 1);
            let other = prj.pages[targets[0].page].symbols.iter().find(|other| other.id == targets[0].sym_id).unwrap();
            assert_eq!(s.interruption_key(), other.interruption_key());
        }
    }
    prj.pages[1].symbols.pop();
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(an.issues.iter().any(|i| i.message() == "Interruption point 'A' has no counterpart"));
}

#[test]
fn the_pages_of_a_device_follow_the_project_while_the_index_stays() {
    let mut prj = openecraft_core::sample::demo_project();
    let idx = Index::build(&prj);
    let check = |prj: &Project, what: &str| {
        for tag in prj.devices.keys() {
            let on: Vec<usize> = (0..prj.pages.len()).filter(|i| prj.pages[*i].symbols.iter().any(|s| s.tag == *tag)).collect();
            assert_eq!(idx.pages_of(prj, tag), on, "{what}: {tag}");
            let reserve = openecraft_core::parts::reserve_functions(prj, None, tag);
            assert_eq!(openecraft_core::parts::reserve_functions_on(prj, None, tag, &on), reserve, "{what}: {tag}");
        }
    };
    check(&prj, "as built");
    let from = prj.pages.iter().position(|pg| pg.symbols.iter().any(|s| prj.devices.contains_key(&s.tag))).unwrap();
    let at = prj.pages[from].symbols.iter().position(|s| prj.devices.contains_key(&s.tag)).unwrap();
    let moved = prj.pages[from].symbols.remove(at);
    check(&prj, "a symbol deleted");
    let to = (from + 1) % prj.pages.len();
    prj.pages[to].symbols.push(moved);
    check(&prj, "put on another page");
    prj.pages.remove(from);
    check(&prj, "a page deleted");
    prj.pages.reverse();
    check(&prj, "the pages in another order");
    let last = prj.pages.iter().rposition(|pg| pg.symbols.iter().any(|s| prj.devices.contains_key(&s.tag))).unwrap();
    prj.pages.truncate(last);
    check(&prj, "the last pages deleted");
}
