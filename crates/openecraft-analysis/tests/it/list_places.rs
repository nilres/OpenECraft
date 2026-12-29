//! The cross references from the schematic to the device lists (roadmap F07.5).

use openecraft_analysis::builtin_analysis;
use openecraft_core::analysis::Analysis;
use openecraft_core::geom::P;
use openecraft_core::model::*;
use openecraft_core::references::{shown, Reference};
use openecraft_core::render::{self, list_places, Draw, Ink, VAnchor};
use openecraft_core::report_blocks::*;
use openecraft_core::sample::demo_project;
use openecraft_core::symbols::{Anchor, Func};

/// The texts of a page and where they are.
#[derive(Default)]
struct Texts(Vec<(P, String)>);

impl Draw for Texts {
    fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
    fn poly(&mut self, _: &[P], _: bool, _: f32, _: Ink, _: bool) {}
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
    fn text(&mut self, at: P, text: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {
        self.0.push((at, text.into()));
    }
    fn image(&mut self, _: &ImageItem) {}
}

fn texts(prj: &Project, an: &Analysis, page: usize) -> Vec<(P, String)> {
    let mut d = Texts::default();
    render::draw_page(&mut d, prj, &an.index, an, page, &Default::default());
    d.0
}

fn is_list(prj: &Project, page: usize) -> bool {
    prj.pages[page].kind == PageKind::Report(ReportKind::DeviceList.into())
}

/// The references to pages with a device list at the first function of a device in the list that is `wanted`, with its tag.
fn refs(prj: &Project, an: &Analysis, wanted: fn(Func) -> bool) -> (String, Vec<Reference>) {
    let symbols = prj.pages.iter().enumerate().flat_map(|(i, p)| p.symbols.iter().map(move |s| (i, s)));
    let mut found = symbols.filter_map(|(i, s)| {
        let def = prj.symbol(&s.sym)?;
        (wanted(s.func(&def)) && an.index.devices.get(&s.tag).is_some_and(|d| !d.mains.is_empty() && !d.auxs.is_empty())).then(|| (s.tag.clone(), shown(prj, &an.index, i, &def, s)))
    });
    let (tag, all) = found.next().unwrap();
    (tag, all.into_iter().filter(|r| r.page.is_some_and(|p| is_list(prj, p))).collect())
}

const MAIN: fn(Func) -> bool = |f| matches!(f, Func::Main { .. });
const AUX: fn(Func) -> bool = |f| matches!(f, Func::Aux(_));

fn kept(prj: &Project) -> Analysis {
    let an = builtin_analysis(prj);
    list_places::keep(prj, &an.index, &an);
    an
}

#[test]
fn functions_refer_to_the_row_of_their_device_in_the_device_list() {
    let mut prj = demo_project();
    prj.xref.format.prefixes.insert("report".into(), ">".into());
    prj.xref.row = true;
    assert!(refs(&prj, &kept(&prj), MAIN).1.is_empty(), "off in a new project");

    prj.xref.device_lists = true;
    let an = kept(&prj);
    let (tag, main) = refs(&prj, &an, MAIN);
    assert_eq!(main.len(), 1);
    assert!(main[0].text.starts_with('>'), "{main:?}");
    assert!(refs(&prj, &an, AUX).1.is_empty(), "the auxiliary functions have a setting of their own");
    // The reference names column and row of the place the page draws the tag at.
    let page = main[0].page.unwrap();
    let (at, _) = texts(&prj, &an, page).into_iter().find(|(_, t)| *t == tag).unwrap();
    assert_eq!(main[0].text, openecraft_core::properties::position_from(&prj, page, at, 0));

    prj.xref.device_lists_auxs = true;
    let (tag, aux) = refs(&prj, &kept(&prj), AUX);
    assert_eq!(aux.len(), 1, "{tag}");

    // Without a page for the list there is nothing to refer to.
    prj.pages.retain(|p| p.kind != PageKind::Report(ReportKind::DeviceList.into()));
    assert!(refs(&prj, &kept(&prj), MAIN).1.is_empty());
}

#[test]
fn the_schematic_draws_the_reference_and_a_switch_hides_it() {
    let mut prj = demo_project();
    prj.xref.device_lists = true;
    prj.xref.format.prefixes.insert("report".into(), ">".into());
    // Drawing a page finds the places itself.
    let marks = |prj: &Project| -> usize { let an = builtin_analysis(prj); (0..prj.pages.len()).filter(|p| prj.pages[*p].kind == PageKind::Schematic).flat_map(|p| texts(prj, &an, p)).filter(|(_, t)| t.starts_with('>')).count() };
    let drawn = marks(&prj);
    assert!(drawn > 0);
    prj.xref.device_lists_auxs = true;
    assert!(marks(&prj) > drawn);
    prj.xref.device_lists = false;
    assert_eq!(marks(&prj), 0, "the auxiliary functions refer with the main ones only");
}

#[test]
fn a_device_with_several_parts_is_named_once_and_each_list_counts() {
    let mut prj = demo_project();
    prj.xref.device_lists = true;
    prj.xref.row = true;
    let (tag, _) = refs(&prj, &kept(&prj), MAIN);
    let more = prj.devices[&tag].parts.first().cloned().unwrap();
    let dev = prj.devices.entry(tag.clone()).or_default();
    dev.parts.extend(vec![more; 80]);
    prj.report_blocks.push(ReportBlock { name: "Devices".into(), kind: ReportKind::DeviceList.into(), ..Default::default() });
    prj.settle_report_blocks();
    let reports = openecraft_analysis::builtin_reports(&prj);
    generate_all_with(&mut prj, reports).unwrap();
    let block = report_pages(&prj, Some("Devices"));
    assert!(block.len() > 1, "its rows go over several pages");
    let an = kept(&prj);
    let (_, all) = refs(&prj, &an, MAIN);
    assert_eq!(all.len(), 2, "the page of the demo and the first row in the block: {all:?}");
    assert_eq!(all.iter().filter(|r| r.page.is_some_and(|p| block.contains(&p))).count(), 1);
    prj.xref.first_only = true;
    assert_eq!(refs(&prj, &kept(&prj), MAIN).1.len(), 1);

    // A frozen list still shows its rows.
    prj.xref.first_only = false;
    let at = prj.report_blocks.iter().position(|b| b.name == "Devices").unwrap();
    openecraft_core::report_blocks::set_frozen(&mut prj, &an, at, true).unwrap();
    assert_eq!(refs(&prj, &kept(&prj), MAIN).1, all);
}

#[test]
fn the_pages_laid_out_together_are_those_laid_out_alone() {
    let mut prj = demo_project();
    for (name, kind, per_group) in [("Devices", ReportKind::DeviceList, false), ("By place", ReportKind::DeviceList, true), ("Terminals", ReportKind::TerminalDiagram, true)] {
        prj.report_blocks.push(ReportBlock { name: name.into(), kind: kind.into(), per_group, ..Default::default() });
    }
    prj.settle_report_blocks();
    let reports = openecraft_analysis::builtin_reports(&prj);
    generate_all_with(&mut prj, reports).unwrap();
    // One page shows its rows another way.
    let last = report_pages(&prj, Some("Devices"))[0];
    prj.pages[last].report.as_mut().unwrap().view.hidden = vec!["Function text".into()];
    // Another list shows the product aspect of its tags alone.
    let short = prj.pages.iter().position(|p| p.kind == PageKind::Report(ReportKind::DeviceList.into()) && p.report.as_ref().is_some_and(|r| r.block == "By place")).unwrap();
    prj.pages[short].report.as_mut().unwrap().view.tag_parts = Some(TagParts { function: false, location: false, ..Default::default() });
    let an = builtin_analysis(&prj);
    for kind in [ReportKind::DeviceList, ReportKind::TerminalDiagram] {
        let all = all_page_tables(&prj, &an, kind.into());
        assert_eq!(all.len(), prj.pages.iter().filter(|p| p.kind == PageKind::Report(kind.into())).count());
        assert!(all.len() > 1);
        for (page, table) in all {
            let alone = page_table(&prj, &an, page).unwrap();
            assert_eq!(PageTable { mains: Default::default(), tag_pages: Default::default(), ..alone }, table, "page {page}");
        }
    }
}
