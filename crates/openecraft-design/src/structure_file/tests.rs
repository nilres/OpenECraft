use super::*;
use crate::geom::p;
use crate::model::structure::SubpageStyle;
use crate::model::{Page, PageKind, SymbolInst};
use crate::structure::schemes::{DeviceKind, DeviceScheme};
use crate::structure::Aspect;

/// Pages 1 and 1.1 at `=A1+CAB1` and page 2 at `=A1+CAB2`, a terminal on the first and the last.
fn project() -> Project {
    let mut prj = Project::default();
    prj.pages.clear();
    for (i, (name, location)) in [("1", "CAB1"), ("1.1", "CAB1"), ("2", "CAB2")].into_iter().enumerate() {
        let mut page = Page::new(i as u64 + 1, name, "", PageKind::Schematic);
        (page.function, page.location) = ("A1".into(), location.into());
        prj.pages.push(page);
    }
    prj.next_id = 100;
    for (page, tag) in [(0, "=A1+CAB1-X1"), (2, "=A1+CAB2-X2")] {
        let id = prj.new_id();
        prj.pages[page].symbols.push(SymbolInst { id, sym: "term".into(), tag: tag.into(), pos: p(40.0, 40.0), ..Default::default() });
    }
    prj.sync_device_ids();
    prj
}

fn strips_without_location() -> Structures {
    let mut s = Structures::default();
    s.device_schemes.insert(DeviceKind::TerminalStrip, DeviceScheme { describing: vec![Aspect::Location], ..Default::default() });
    s
}

#[test]
fn a_file_gives_another_project_the_same_schemes_separators_and_identifiers() {
    let mut source = strips_without_location();
    source.aspects = vec![Aspect::Function, Aspect::Location, Aspect::Product];
    source.describing = vec!["product".into()];
    source.page_separator = Some("-".into());
    source.subpages = Some(SubpageStyle::LowerCase);
    source.define(Aspect::Function, "A9", "Conveyor");
    let file = Structures::from_json(&source.to_json()).unwrap();

    let mut prj = project();
    let done = merge(&mut prj, &file).unwrap();
    let s = &prj.structures;
    assert_eq!((&s.aspects, &s.describing, &s.device_schemes), (&source.aspects, &source.describing, &source.device_schemes));
    assert_eq!((&s.page_separator, s.subpages), (&source.page_separator, source.subpages));
    assert_eq!(s.entry(Aspect::Function, "A9").unwrap().description, "Conveyor");
    // What follows from them is renamed.
    assert_eq!(prj.pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["1", "1.a", "2"]);
    assert_eq!((prj.pages[0].symbols[0].tag.as_str(), prj.pages[2].symbols[0].tag.as_str()), ("=A1-X1", "=A1-X2"));
    assert_eq!((done.added, done.pages, done.devices.len(), done.lost.len()), (1, 1, 2, 0));
}

#[test]
fn what_a_file_does_not_set_stays() {
    let mut prj = project();
    merge(&mut prj, &strips_without_location()).unwrap();
    let before = prj.structures.clone();
    let done = merge(&mut prj, &Structures::from_json(&Structures::default().to_json()).unwrap()).unwrap();
    assert_eq!((done, prj.structures), (Merged::default(), before));
}

#[test]
fn names_that_would_meet_refuse_the_file() {
    let mut prj = project();
    prj.pages[2].symbols[0].tag = "=A1+CAB2-X1".into();
    let e = merge(&mut prj, &strips_without_location()).unwrap_err();
    assert!(e.contains("=A1-X1"), "{e}");

    let mut prj = project();
    prj.pages[2].name = "1".into();
    let file = Structures { aspects: vec![Aspect::Function, Aspect::Location], describing: vec!["location".into()], ..Default::default() };
    let e = merge(&mut prj, &file).unwrap_err();
    assert!(e.contains("=A1+CAB1/1") && e.contains("=A1+CAB2/1"), "{e}");
}
