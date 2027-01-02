use super::*;
use crate::model::{Page, PageKind, SymbolInst};

const F: Aspect = Aspect::Function;

/// Pages with the functions `ids`, numbered from 1.
fn project(ids: &[&str]) -> Project {
    let mut prj = Project::default();
    prj.pages.clear();
    for (i, id) in ids.iter().enumerate() {
        let mut page = Page::new(i as u64 + 1, &(i + 1).to_string(), "", PageKind::Schematic);
        page.function = id.to_string();
        prj.pages.push(page);
    }
    prj.sync_structure_ids();
    prj
}

fn device(prj: &mut Project, page: usize, tag: &str) {
    let id = prj.new_id();
    prj.pages[page].symbols.push(SymbolInst { id, sym: "coil".into(), tag: tag.into(), ..Default::default() });
}

fn functions(prj: &Project) -> Vec<&str> {
    prj.pages.iter().map(|p| p.function.as_str()).collect()
}

fn text(find: &str, with: &str) -> Edit {
    Edit::Replace { aspect: None, find: find.into(), with: with.into(), match_case: false, identifiers: true, descriptions: true }
}

fn rows(changes: &[Change]) -> Vec<(&str, &str, &str)> {
    changes.iter().map(|c| (c.from.as_str(), c.to.as_str(), c.new_description.as_str())).collect()
}

#[test]
fn renaming_a_level_takes_the_levels_below_or_leaves_them() {
    let mut prj = project(&["A1", "A1.1", "A1.2"]);
    prj.structures.define(F, "A1", "Pump");
    let row = prj.structures.segment(F, "A1").unwrap().id;
    let mut with = prj.clone();
    rename_level(&mut with, F, "A1", "A3").unwrap();
    assert_eq!(functions(&with), ["A3", "A3.1", "A3.2"]);
    assert_eq!(rename_alone(&mut prj, F, "A1", "A3"), Ok(1));
    assert_eq!(functions(&prj), ["A3", "A1.1", "A1.2"]);
    // The row goes along with its id and its description; the levels that stayed get a new one above them.
    let renamed = prj.structures.entry(F, "A3").unwrap();
    assert_eq!((renamed.id, renamed.description.as_str()), (row, "Pump"));
    assert!(prj.structures.entry(F, "A1").is_none() && prj.structures.segment(F, "A1").is_some());
    assert!(prj.structure_ids_current());
    assert!(rename_alone(&mut prj, F, "A1", "").is_err() && rename_alone(&mut prj, F, "", "B").is_err());
}

#[test]
fn a_rename_alone_keeps_the_place_of_the_identifier() {
    let mut prj = project(&["A1", "A1.1", "B1", "C1"]);
    prj.structures.move_segment(F, "A1", None).unwrap();
    rename_alone(&mut prj, F, "A1", "A3").unwrap();
    let top: Vec<&str> = prj.structures.segments.iter().filter(|s| s.aspect == F && !s.identifier.contains('.')).map(|s| s.identifier.as_str()).collect();
    assert_eq!(top, ["B1", "C1", "A3", "A1"]);
}

#[test]
fn a_rename_that_gives_pages_one_full_name_is_refused_and_names_them() {
    let mut prj = project(&["A1", "A2"]);
    prj.pages[1].name = "1".into();
    let e = rename_level(&mut prj, F, "A1", "A2").unwrap_err();
    assert!(e.contains("=A2/1 (=A1/1, =A2/1)"), "{e}");
    assert_eq!(functions(&prj), ["A1", "A2"]);
    prj.pages[1].name = "2".into();
    assert_eq!(rename_level(&mut prj, F, "A1", "A2"), Ok(1));
    // Pages that had one name before do not keep a rename from being made.
    let mut alike = project(&["A1", "A1"]);
    alike.pages[1].name = "1".into();
    assert_eq!(rename_level(&mut alike, F, "A1", "A2"), Ok(2));
}

#[test]
fn replacing_changes_the_text_of_each_level_and_the_descriptions() {
    let mut prj = project(&["pump1", "pump1.pumpX", "FAN"]);
    prj.structures.define(F, "FAN", "Fan of the pump");
    let changes = plan(&prj, &text("PUMP", "P")).unwrap();
    assert_eq!(rows(&changes), [("FAN", "FAN", "Fan of the P"), ("pump1", "P1", ""), ("pump1.pumpX", "P1.PX", "")]);
    assert_eq!(apply(&mut prj, &changes, false), Ok(2));
    assert_eq!(functions(&prj), ["P1", "P1.PX", "FAN"]);
    assert_eq!(prj.structures.entry(F, "FAN").unwrap().description, "Fan of the P");
    // The other aspects stay, and so does another case when it matters.
    let edit = |aspect, find: &str| Edit::Replace { aspect, find: find.into(), with: "Q".into(), match_case: true, identifiers: true, descriptions: false };
    assert!(plan(&prj, &edit(Some(Aspect::Location), "P")).unwrap().is_empty());
    assert!(plan(&prj, &edit(None, "p")).unwrap().is_empty());
    assert!(plan(&prj, &text("", "Q")).is_err());
}

#[test]
fn identifiers_and_tags_that_follow_each_other_are_renamed_at_once() {
    let mut prj = project(&["A1", "A11", "A11.A1"]);
    device(&mut prj, 0, "=A1-K1");
    device(&mut prj, 1, "=A11-K1");
    let ids: Vec<u64> = ["A1", "A11"].map(|id| prj.structures.segment(F, id).unwrap().id).into();
    let changes = plan(&prj, &text("A", "A1")).unwrap();
    assert!(changes.iter().all(|c| !c.joins), "{changes:?}");
    apply(&mut prj, &changes, false).unwrap();
    assert_eq!(functions(&prj), ["A11", "A111", "A111.A11"]);
    assert_eq!((prj.pages[0].symbols[0].tag.as_str(), prj.pages[1].symbols[0].tag.as_str()), ("=A11-K1", "=A111-K1"));
    assert_eq!(["A11", "A111"].map(|id| prj.structures.segment(F, id).unwrap().id).to_vec(), ids);
}

#[test]
fn joining_needs_leave_and_a_text_that_is_not_valid_is_refused() {
    let mut prj = project(&["A1", "B1"]);
    let changes = plan(&prj, &text("B", "A")).unwrap();
    assert!(changes[0].joins);
    assert!(apply(&mut prj.clone(), &changes, false).unwrap_err().contains("=A1"));
    apply(&mut prj, &changes, true).unwrap();
    assert_eq!(functions(&prj), ["A1", "A1"]);
    for bad in ["A?", "A 1", "+", "", "A."] {
        let changes = plan(&prj, &text("A1", bad)).unwrap();
        assert!(changes[0].error.is_some(), "{bad}");
        assert!(apply(&mut prj.clone(), &changes, true).is_err(), "{bad}");
    }
}

#[test]
fn levels_that_meet_below_joined_levels_are_marked() {
    let prj = project(&["a.x", "A.X"]);
    let changes = plan(&prj, &Edit::UpperCase(None)).unwrap();
    assert_eq!(rows(&changes), [("a", "A", ""), ("a.x", "A.X", "")]);
    assert!(changes.iter().all(|c| c.joins));
}

#[test]
fn upper_case_reaches_every_level_and_all_released_pages_are_named() {
    let mut prj = project(&["ab", "ab.cd", "ef"]);
    let changes = plan(&prj, &Edit::UpperCase(Some(F))).unwrap();
    let mut released = prj.clone();
    (released.pages[0].locked, released.pages[2].locked) = (true, true);
    let e = apply(&mut released, &changes, false).unwrap_err();
    assert_eq!(crate::model::released::take(&e).unwrap().pages, [1, 3]);
    apply(&mut prj, &changes, false).unwrap();
    assert_eq!(functions(&prj), ["AB", "AB.CD", "EF"]);
}

#[test]
fn a_released_page_with_a_structure_box_of_the_identifier_is_named_too() {
    let mut prj = project(&["A1", "B1"]);
    let structure = structure::Dt { function: "A1".into(), ..Default::default() };
    prj.pages[1].structure_boxes.push(structure::StructureBox { structure, ..Default::default() });
    prj.pages[1].locked = true;
    let e = rename_level(&mut prj, F, "A1", "C1").unwrap_err();
    assert_eq!(crate::model::released::take(&e).unwrap().pages, [2]);
}

#[test]
fn rows_of_a_spreadsheet_define_identifiers() {
    let mut prj = project(&["A4"]);
    for (id, description) in [("A1", "Old"), ("A2", "Kept"), ("A5", "Same")] {
        prj.structures.define(F, id, description);
    }
    let paste = |rows: &str| Edit::Paste(F, rows.into());
    let changes = plan(&prj, &paste("=A1\t\"New \"\"pump\"\"\nhall\"\r\nA2\r\n\t\nA3\tFan\tmore\r\nA4\nA5\tSame\n")).unwrap();
    assert_eq!(rows(&changes), [("A1", "A1", "New \"pump\" hall"), ("A3", "A3", "Fan"), ("A4", "A4", "")]);
    assert_eq!(changes.iter().map(|c| c.new).collect::<Vec<_>>(), [false, true, true]);
    assert_eq!(apply(&mut prj, &changes, false), Ok(0));
    let description = |id: &str| prj.structures.entry(F, id).unwrap().description.clone();
    assert_eq!(["A1", "A2", "A3", "A4"].map(description), ["New \"pump\" hall", "Kept", "Fan", ""]);
    assert!(prj.structure_ids_current());
    assert!(plan(&prj, &paste("A1\nB?")).unwrap_err().contains('2'));
    assert!(plan(&prj, &paste("A1\nB1\nA1")).is_err());
}
