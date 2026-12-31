use super::*;
use crate::model::{Page, PageKind};

/// Pages with the function aspects `ids`, all with the page name `1`.
fn project(ids: &[&str]) -> Project {
    let mut prj = Project::default();
    prj.pages.clear();
    for (i, id) in ids.iter().enumerate() {
        let mut page = Page::new(i as u64 + 1, "1", "", PageKind::Schematic);
        page.function = id.to_string();
        prj.pages.push(page);
    }
    prj.sync_structure_ids();
    prj
}

fn functions(prj: &Project) -> Vec<&str> {
    prj.pages.iter().map(|p| p.function.as_str()).collect()
}

fn text(find: &str, with: &str) -> Edit {
    Edit::Replace { find: find.into(), with: with.into(), match_case: false, designations: true, descriptions: true }
}

#[test]
fn renaming_a_level_takes_the_levels_below_or_leaves_them() {
    let mut prj = project(&["A1", "A1.1", "A1.2"]);
    prj.structures.define(Aspect::Function, "A1", "Pump");
    let mut with = prj.clone();
    rename_level(&mut with, Aspect::Function, "A1", "A3").unwrap();
    assert_eq!(functions(&with), ["A3", "A3.1", "A3.2"]);
    assert_eq!(rename_alone(&mut prj, Aspect::Function, "A1", "A3"), Ok(1));
    assert_eq!(functions(&prj), ["A3", "A1.1", "A1.2"]);
    assert_eq!(prj.structures.entry(Aspect::Function, "A3").unwrap().description, "Pump");
    assert!(prj.structures.entry(Aspect::Function, "A1").is_none() && prj.structures.segment(Aspect::Function, "A1").is_some());
    assert!(prj.structure_ids_current());
}

#[test]
fn a_rename_alone_keeps_the_place_of_the_identifier() {
    let mut prj = project(&["A1", "A1.1", "B1", "C1"]);
    prj.structures.move_segment(Aspect::Function, "A1", None).unwrap();
    rename_alone(&mut prj, Aspect::Function, "A1", "A3").unwrap();
    let top: Vec<&str> = prj.structures.segments.iter().filter(|s| s.aspect == Aspect::Function && !s.identifier.contains('.')).map(|s| s.identifier.as_str()).collect();
    assert_eq!(top, ["B1", "C1", "A3", "A1"]);
}

#[test]
fn a_rename_that_gives_two_pages_one_name_is_refused() {
    let mut prj = project(&["A1", "A2"]);
    let e = rename_level(&mut prj, Aspect::Function, "A1", "A2").unwrap_err();
    assert!(e.contains("=A2/1 (=A1/1, =A2/1)"), "{e}");
    assert_eq!(functions(&prj), ["A1", "A2"]);
    prj.pages[1].name = "2".into();
    assert_eq!(rename_level(&mut prj, Aspect::Function, "A1", "A2"), Ok(1));
    // Pages that had one name before do not keep a rename from being made.
    let mut alike = project(&["A1", "A1"]);
    assert_eq!(rename_level(&mut alike, Aspect::Function, "A1", "A2"), Ok(2));
}

#[test]
fn replacing_changes_designations_and_descriptions_of_each_level() {
    let mut prj = project(&["pump1", "pump1.pumpX", "FAN"]);
    prj.structures.define(Aspect::Function, "FAN", "Fan of the pump");
    let changes = plan(&prj, None, &text("PUMP", "P"));
    let rows: Vec<(&str, &str, &str)> = changes.iter().map(|c| (c.from.as_str(), c.to.as_str(), c.new_description.as_str())).collect();
    assert_eq!(rows, [("FAN", "FAN", "Fan of the P"), ("pump1", "P1", ""), ("pump1.pumpX", "pump1.PX", "")]);
    apply(&mut prj, &changes, false).unwrap();
    assert_eq!(functions(&prj), ["P1", "P1.PX", "FAN"]);
    assert_eq!(prj.structures.entry(Aspect::Function, "FAN").unwrap().description, "Fan of the P");
    // The other aspects stay, and so does another case when it matters.
    assert!(plan(&prj, Some(Aspect::Location), &text("P", "Q")).is_empty());
    let exact = Edit::Replace { find: "p".into(), with: "Q".into(), match_case: true, designations: true, descriptions: false };
    assert!(plan(&prj, None, &exact).is_empty());
}

#[test]
fn a_replacement_waits_until_its_text_is_free() {
    let mut prj = project(&["A1", "A11"]);
    let changes = plan(&prj, None, &Edit::Replace { find: "A".into(), with: "A1".into(), match_case: true, designations: true, descriptions: false });
    assert!(changes.iter().all(|c| !c.joins));
    apply(&mut prj, &changes, false).unwrap();
    assert_eq!(functions(&prj), ["A11", "A111"]);
}

#[test]
fn a_replacement_that_joins_needs_leave_and_a_character_not_allowed_is_refused() {
    let mut prj = project(&["A1", "B1"]);
    prj.pages[1].name = "2".into();
    let changes = plan(&prj, None, &text("B", "A"));
    assert!(changes[0].joins);
    assert!(apply(&mut prj.clone(), &changes, false).unwrap_err().contains("=A1"));
    apply(&mut prj, &changes, true).unwrap();
    assert_eq!(functions(&prj), ["A1", "A1"]);
    for bad in ["A?", "A 1", "+", ""] {
        let changes = plan(&prj, None, &text("A1", bad));
        assert!(changes[0].error.is_some(), "{bad}");
        assert!(apply(&mut prj.clone(), &changes, true).is_err(), "{bad}");
    }
}

#[test]
fn upper_case_reaches_every_level() {
    let mut prj = project(&["ab", "ab.cd"]);
    let changes = plan(&prj, None, &Edit::UpperCase);
    apply(&mut prj, &changes, false).unwrap();
    assert_eq!(functions(&prj), ["AB", "AB.CD"]);
}

#[test]
fn rows_of_a_spreadsheet_define_identifiers() {
    let mut prj = project(&[]);
    prj.structures.define(Aspect::Function, "A1", "Old");
    prj.structures.define(Aspect::Function, "A2", "Kept");
    let pasted = rows(&prj, Aspect::Function, "=A1\t\"New \"\"pump\"\"\nhall\"\r\nA2\r\n\t\nA3\tFan\tmore\r\n").unwrap();
    assert_eq!(define_rows(&mut prj, Aspect::Function, &pasted), 1);
    let description = |id: &str| prj.structures.entry(Aspect::Function, id).unwrap().description.clone();
    assert_eq!((description("A1"), description("A2"), description("A3")), ("New \"pump\"\nhall".into(), "Kept".into(), "Fan".into()));
    assert!(rows(&prj, Aspect::Function, "A1\nB?").unwrap_err().contains('2'));
    assert!(rows(&prj, Aspect::Function, "A1\nB1\nA1").is_err());
}
