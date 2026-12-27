use super::*;
use crate::model::revision::{Revision, Snapshot};

fn block(id: u64, name: &str, kind: ReportKind) -> ReportBlock {
    ReportBlock { id, name: name.into(), kind: kind.into(), ..Default::default() }
}

fn page(id: u64, kind: ReportKind, part: ReportPart) -> Page {
    let mut page = Page::new(id, &id.to_string(), "", PageKind::Report(kind.into()));
    page.report = Some(part);
    page
}

fn named(block: &str) -> ReportPart {
    ReportPart { block: block.into(), ..Default::default() }
}

fn part(prj: &Project, page: usize) -> (u64, &str) {
    let r = prj.pages[page].report.as_ref().unwrap();
    (r.block_id, r.block.as_str())
}

#[test]
fn the_pages_of_an_older_file_find_their_block_by_its_name() {
    let other = PageTable { source: "Other".into(), ..Default::default() };
    let mut prj = Project { report_blocks: vec![block(0, "Strips", ReportKind::TerminalDiagram)], ..Default::default() };
    prj.pages = vec![
        page(1, ReportKind::TerminalDiagram, named("Strips")),
        page(2, ReportKind::TerminalDiagram, ReportPart { frozen: Some(PageTable::default()), ..named("Strips") }),
        page(3, ReportKind::TerminalDiagram, ReportPart { frozen: Some(other), ..named("Strips") }),
        page(4, ReportKind::TerminalDiagram, named("Gone")),
    ]
    .into();
    prj.revisions.push(Revision { name: "A".into(), pages: Snapshot(std::sync::Arc::new(prj.pages.clone())), ..Default::default() });
    let mut read = Project::from_json(&prj.to_json()).unwrap();
    let id = read.report_blocks[0].id;
    assert_ne!(id, 0);
    assert_eq!([0, 1, 2, 3].map(|i| part(&read, i)), [(id, "Strips"), (id, "Strips"), (0, "Strips"), (0, "Gone")], "a page output from another project names a block of that one");
    assert_eq!(*read.revisions[0].pages.0, read.pages, "a revision still equals its pages");
    // Opened on another computer it is the same project, and settled again nothing changes.
    let again = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!((&again.report_blocks, &again.pages), (&read.report_blocks, &read.pages));
    let before = read.clone();
    read.settle_report_blocks();
    assert_eq!(read, before);
    assert_eq!(Project::from_json(&read.to_json()).unwrap().pages, read.pages, "the IDs are saved");
}

#[test]
fn a_name_of_two_blocks_goes_to_the_block_of_the_report_of_the_page() {
    let mut prj = Project { report_blocks: vec![block(0, "B", ReportKind::TerminalDiagram), block(0, "B", ReportKind::CableDiagram), block(0, "B (2)", ReportKind::PlugDiagram)], ..Default::default() };
    prj.pages = vec![page(1, ReportKind::CableDiagram, named("B")), page(2, ReportKind::TerminalDiagram, named("B")), page(3, ReportKind::DeviceList, named("B")), page(4, ReportKind::PlugDiagram, named("B (2)"))].into();
    prj.settle_report_blocks();
    let ids: Vec<u64> = prj.report_blocks.iter().map(|b| b.id).collect();
    assert_eq!(prj.report_blocks.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["B", "B (3)", "B (2)"]);
    assert_eq!([0, 1, 2, 3].map(|i| part(&prj, i)), [(ids[1], "B (3)"), (ids[0], "B"), (ids[0], "B"), (ids[2], "B (2)")]);
}

#[test]
fn a_page_with_an_id_takes_the_name_of_its_block() {
    // As after a merge: the block renamed on one branch, the page made on the other, and a new block of the old name.
    let mut prj = Project { report_blocks: vec![block(5, "New", ReportKind::TerminalDiagram), block(6, "Old", ReportKind::TerminalDiagram)], ..Default::default() };
    prj.pages = vec![page(1, ReportKind::TerminalDiagram, ReportPart { block_id: 5, ..named("Old") }), page(2, ReportKind::TerminalDiagram, ReportPart { block_id: 9, ..named("Old") })].into();
    prj.settle_report_blocks();
    assert_eq!(part(&prj, 0), (5, "New"));
    assert_eq!(part(&prj, 1), (9, "Old"), "the block of a page that is not here (a subproject) stays its block");
}

#[test]
fn a_block_that_lost_its_id_gets_it_back_from_its_pages() {
    let mut prj = Project { report_blocks: vec![block(0, "B", ReportKind::TerminalDiagram), block(6, "C", ReportKind::TerminalDiagram)], ..Default::default() };
    prj.pages = vec![page(1, ReportKind::TerminalDiagram, ReportPart { block_id: 5, ..named("B") }), page(2, ReportKind::TerminalDiagram, ReportPart { block_id: 6, ..named("C") })].into();
    prj.settle_report_blocks();
    assert_eq!(prj.report_blocks.iter().map(|b| b.id).collect::<Vec<_>>(), [5, 6]);
    assert_eq!([part(&prj, 0), part(&prj, 1)], [(5, "B"), (6, "C")]);
}

#[test]
fn the_ids_of_blocks_are_not_given_again() {
    let mut prj = Project { report_blocks: vec![block(40, "B", ReportKind::TerminalDiagram)], ..Default::default() };
    prj.fix_next_id();
    assert!(prj.new_id() > 40);
}
