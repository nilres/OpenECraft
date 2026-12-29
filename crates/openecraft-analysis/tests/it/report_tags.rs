//! The aspects of the device tags a report page shows, on the built-in reports (#2304).

use openecraft_core::analysis::Analysis;
use openecraft_core::geom::P;
use openecraft_core::model::report_blocks::ReportView;
use openecraft_core::model::*;
use openecraft_core::render::{draw_page, Draw, Ink, Opts, VAnchor};
use openecraft_core::report_blocks::{page_table, ReportPart};
use openecraft_core::sample::{demo_project, example, EXAMPLES};
use openecraft_core::structure::Dt;
use openecraft_core::symbols::Anchor;
use std::collections::BTreeSet;

const PRODUCT: TagParts = TagParts { product: true, ..TagParts::NONE };

/// `prj` with its schematic pages and their devices in the structure `=A1+CAB1`.
fn in_cabinet(mut prj: Project) -> Project {
    for i in 0..prj.pages.len() {
        if prj.pages[i].kind == PageKind::Schematic {
            openecraft_core::ops::set_page_structure(&mut prj, i, &Dt::parse("=A1+CAB1"), true);
        }
    }
    prj
}

/// A page of report `kind` added to `prj`, with the aspects `parts` of the device tags.
fn report_page(prj: &mut Project, kind: ReportKind, parts: Option<TagParts>, graphic: bool) -> usize {
    let mut page = Page::new(prj.new_id(), "R", "", PageKind::Report(kind.into()));
    let view = ReportView { tag_parts: parts, graphic: Some(graphic), ..Default::default() };
    page.report = Some(ReportPart { view, ..Default::default() });
    prj.pages.push(page);
    prj.pages.len() - 1
}

/// The texts and links of a page.
#[derive(Default)]
struct Rec {
    texts: Vec<String>,
    links: Vec<(P, P, usize)>,
}

impl Draw for Rec {
    fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
    fn poly(&mut self, _: &[P], _: bool, _: f32, _: Ink, _: bool) {}
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
    fn text(&mut self, _: P, t: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {
        self.texts.push(t.into());
    }
    fn link(&mut self, a: P, b: P, page: usize) {
        self.links.push((a, b, page));
    }
}

fn drawn(prj: &Project, an: &Analysis, page: usize) -> Rec {
    let mut d = Rec::default();
    draw_page(&mut d, prj, &an.index, an, page, &Opts::default());
    d
}

fn cabinet_tags(d: &Rec) -> usize {
    d.texts.iter().filter(|t| t.contains("+CAB1")).count()
}

/// The five reports of the issue, as graphics and as tables: no text of the page names the cabinet.
#[test]
fn the_reports_of_the_issue_show_the_aspects_chosen() {
    use ReportKind::*;
    let mut prj = in_cabinet(example("star_delta_starter").unwrap());
    let mut pages = Vec::new();
    for (kind, graphic) in [(TerminalDiagram, true), (TerminalDiagram, false), (CableOverview, false), (CableDiagram, true), (CableDiagram, false), (DeviceList, false), (BillOfMaterials, false)] {
        pages.push((kind, graphic, report_page(&mut prj, kind, None, graphic), report_page(&mut prj, kind, Some(PRODUCT), graphic)));
    }
    let an = openecraft_analysis::builtin_analysis(&prj);
    for (kind, graphic, full, short) in pages {
        let (full, short) = (drawn(&prj, &an, full), drawn(&prj, &an, short));
        assert!(cabinet_tags(&full) > 0, "{kind:?} {graphic}: the full tags by default");
        assert_eq!(cabinet_tags(&short), 0, "{kind:?} {graphic}: {:?}", short.texts.iter().filter(|t| t.contains("+CAB1")).collect::<Vec<_>>());
        assert!(short.texts.iter().any(|t| t.starts_with('-')), "{kind:?} {graphic}: the devices are named: {:?}", short.texts);
    }
}

/// The columns in which a device tag stands without being one of the tag columns, on purpose: texts of the user
/// or generated from them, what is printed on a marker and what a change was.
const TEXTS: [(&str, &str); 3] = [("board_overview", "Function text"), ("marking", "Text"), ("revision_overview", "Description (since last revision)")];

/// Every other column of a built-in report in which a device tag stands shows the aspects chosen; without a choice
/// the page has the rows of the report and links as it did.
#[test]
fn every_built_in_report_names_its_tag_columns() {
    let mut named: BTreeSet<(&str, String)> = BTreeSet::new();
    let projects = std::iter::once(("demo", demo_project())).chain(EXAMPLES.iter().map(|e| (e.key, (e.build)())));
    for (name, prj) in projects {
        let mut prj = in_cabinet(prj);
        let pages: Vec<(ReportKind, usize, usize)> = ReportKind::ALL.into_iter().map(|k| (k, report_page(&mut prj, k, None, false), report_page(&mut prj, k, Some(PRODUCT), false))).collect();
        let an = openecraft_analysis::builtin_analysis(&prj);
        for (kind, full, short) in pages {
            let (full, short) = (page_table(&prj, &an, full).unwrap(), page_table(&prj, &an, short).unwrap());
            let link = if kind == ReportKind::BoardOverview { Some(1) } else { None };
            assert_eq!((full.link_column, short.link_column), (link, link), "{name} {kind:?}");
            assert!(full.full_rows.is_empty(), "{name} {kind:?}");
            assert_eq!((&full.targets, &full.device_links, &full.headers), (&short.targets, &short.device_links, &short.headers), "{name} {kind:?}");
            if !short.full_rows.is_empty() {
                assert_eq!(short.full_rows, full.rows, "{name} {kind:?}");
            }
            for (row, cells) in full.rows.iter().zip(&short.rows) {
                for (c, (full, short)) in row.iter().zip(cells).enumerate().filter(|(_, (full, _))| full.contains("+CAB1-")) {
                    if TEXTS.contains(&(kind.name(), header(&an, &prj, kind, c).as_str())) {
                        continue;
                    }
                    assert!(!short.contains("+CAB1-"), "{name} {kind:?} column {c}: {full} is shown as {short}");
                    named.insert((kind.name(), header(&an, &prj, kind, c)));
                }
            }
        }
    }
    assert!(named.len() > 50, "{named:?}");
}

/// The key of column `c` of the table form of a report (all its own columns in front of the helpers of the graphic).
fn header(an: &Analysis, prj: &Project, kind: ReportKind, c: usize) -> String {
    an.report(prj, kind).unwrap().header_keys()[c].to_string()
}

/// Devices of the same name in two cabinets: the rows of a table, the bands of a graphic and the groups of a page go by
/// the full tags, and the links of the bill of materials lead to each device.
#[test]
fn devices_shown_the_same_stay_apart() {
    // The cables =P1-W1 and =P2-W1.
    let mut prj = example("cabinet_lineup").unwrap();
    let page = report_page(&mut prj, ReportKind::CableDiagram, Some(PRODUCT), true);
    let grouped = report_page(&mut prj, ReportKind::CableDiagram, Some(PRODUCT), false);
    prj.pages[grouped].report.as_mut().unwrap().group = Some("=P2-W1".into());
    let an = openecraft_analysis::builtin_analysis(&prj);
    let bands = drawn(&prj, &an, page).texts.iter().filter(|t| t.split(' ').next() == Some("-W1")).count();
    assert_eq!(bands, 2, "a band of each cable");
    let t = page_table(&prj, &an, grouped).unwrap();
    assert!(t.title.ends_with(" -W1"), "{}", t.title);
    assert!(!t.rows.is_empty() && t.full_rows.iter().all(|r| r[0] == "=P2-W1") && t.rows.iter().all(|r| r[0] == "-W1"));
}

/// The devices of the bill of materials and the device list link to the same places with shortened tags.
#[test]
fn the_links_of_the_tags_stay() {
    let mut prj = in_cabinet(example("star_delta_starter").unwrap());
    let pages = [ReportKind::BillOfMaterials, ReportKind::DeviceList].map(|k| [None, Some(PRODUCT)].map(|parts| report_page(&mut prj, k, parts, false)));
    let an = openecraft_analysis::builtin_analysis(&prj);
    for page in pages {
        let [full, short] = page.map(|p| drawn(&prj, &an, p).links.iter().map(|l| l.2).collect::<BTreeSet<usize>>());
        assert!(!full.is_empty());
        assert_eq!(full, short);
    }
}
