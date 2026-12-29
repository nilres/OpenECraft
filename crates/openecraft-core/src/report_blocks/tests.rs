use super::*;
use crate::forms::ReportScheme;
use crate::sample::demo_project;

#[test]
fn wildcards() {
    assert!(matches("", "-X1"));
    assert!(matches("-X*", "-X12"));
    assert!(matches("-x?", "-X1"));
    assert!(!matches("-X?", "-X12"));
    assert!(matches("-A1, -X*", "-X3"));
    assert!(!matches("-A1; -B*", "-X3"));
}

#[test]
fn named_schemes_are_found_by_report_and_name() {
    let mut prj = Project::default();
    prj.forms.reports.insert(ReportKind::DeviceList.into(), ReportForm { title: "Default".into(), ..Default::default() });
    let form = ReportForm { title: "Workshop".into(), ..Default::default() };
    prj.forms.schemes.push(ReportScheme { name: "Workshop".into(), kind: ReportKind::DeviceList.into(), form });
    assert_eq!(forms::report_form(&prj, ReportKind::DeviceList, "Workshop").unwrap().title, "Workshop");
    assert_eq!(forms::report_form(&prj, ReportKind::DeviceList, "").unwrap().title, "Default");
    assert_eq!(forms::report_form(&prj, ReportKind::DeviceList, "Other").unwrap().title, "Default");
    assert!(forms::report_form(&prj, ReportKind::BillOfMaterials, "Workshop").is_none());
    assert_eq!(forms::scheme_names(&prj, ReportKind::DeviceList), vec!["Workshop".to_string()]);
}

#[test]
fn totals_sum_numbers_with_their_unit() {
    assert_eq!(cell_number(" 2,5 m"), Some((2.5, "m")));
    assert_eq!(cell_number("-3"), Some((-3.0, "")));
    assert_eq!(cell_number("m 2"), None);
    let table = Table {
        headers: ["Tag", "Length", "Note"].map(crate::params::Text::Borrowed).to_vec(),
        widths: vec![1.0; 3],
        rows: vec![vec!["-W1".into(), "1.5 m".into(), "x".into()], vec!["-W2".into(), "2,25 m".into(), "".into()], vec!["-W3".into(), "".into(), "".into()]],
        targets: vec![None; 3],
        ..Default::default()
    };
    let totals = total_row(&table, &[0, 1, 2], &[0, 1, 2], &["Length".into()]);
    assert_eq!(totals, vec!["Total", "3.75 m", ""]);
    // Only the rows given (e.g. those of one group).
    assert_eq!(total_row(&table, &[1], &[1], &["Length".into()]), vec!["2.25 m"]);
    assert_eq!(total_row(&table, &[0], &[0], &["Nothing".into()]), vec![""]);
}

#[test]
fn totals_keep_units_and_unknown_values_apart() {
    let cells = |rows: &[[&str; 3]]| rows.iter().map(|r| r.map(String::from).to_vec()).collect::<Vec<_>>();
    let mut table = Table {
        headers: ["Unit price", "Total", "Length"].map(crate::params::Text::Borrowed).to_vec(),
        widths: vec![1.0; 3],
        rows: cells(&[["8.70 EUR", "8.70", "1 m"], ["0.08/100 EUR", "0.16 + ?", "?"], ["", "incl.", "200 mm"], ["10.00 USD", "10.00", "2.5 m"]]),
        targets: vec![None; 4],
        units: vec![(1, 0)],
        ..Default::default()
    };
    let summed = ["Total".to_string(), "Length".to_string()];
    // Prices in their currencies, named only when there are several.
    assert_eq!(total_row(&table, &[0, 1, 2, 3], &[1, 2], &summed), vec!["8.86 EUR + ?, 10.00 USD", "3.5 m, 200 mm + ?"]);
    assert_eq!(total_row(&table, &[0, 2], &[0, 1], &summed), vec!["Total", "8.70"]);
    assert_eq!(total_row(&table, &[1], &[2], &summed), vec!["?"]);
    // The report's own total rows give way to those of a form.
    table.rows.push(vec![String::new(), "18.86".into(), String::new()]);
    table.targets.push(None);
    table.sum_rows = 1;
    assert_eq!(scheme_table(&table, None).rows.len(), 5);
    let t = scheme_table(&table, Some(&ReportForm::default()));
    assert_eq!((t.rows.len(), t.targets.len(), t.sum_rows, t.units.as_slice()), (4, 4, 0, [(1, 0)].as_slice()));
    // A column whose value in the total row is no sum is added up only when the form asks for it.
    assert_eq!(form_totals(&table, &ReportForm::default()), ["Total"]);
    table.not_summed = vec![1];
    assert!(form_totals(&table, &ReportForm::default()).is_empty());
    assert_eq!(form_totals(&table, &ReportForm { totals: vec!["Total".into()], ..Default::default() }), ["Total"]);
}

#[test]
fn frozen_tables_keep_where_their_rows_lead() {
    let mut prj = demo_project();
    let (cover, last) = (prj.pages[0].id, prj.pages.last().unwrap().id);
    let id = prj.new_id();
    let mut page = Page::new(id, "99", "Contents", PageKind::Report(ReportId::new("plugin_contents")));
    let table = PageTable { title: "Contents".into(), headers: vec!["Page".into()], rows: vec![vec!["1".into()], vec!["2".into()], vec!["3".into()]], links: vec![Some([cover, 0]), None, Some([last, 5])], ..Default::default() };
    page.report = Some(ReportPart { frozen: Some(table), ..Default::default() });
    prj.pages.push(page);
    // Saved with the project and led to by page id: moving the pages keeps the links.
    let mut back = Project::from_json(&prj.to_json()).unwrap();
    let end = back.pages.pop().unwrap();
    back.pages.insert(0, end);
    let at = back.pages.iter().position(|p| p.id == id).unwrap();
    let t = page_table(&back, &Analysis::default(), at).unwrap();
    let pos = |id: u64| back.pages.iter().position(|p| p.id == id).unwrap();
    assert_eq!(t.targets, [Some((pos(cover), 0)), None, Some((pos(last), 5))]);
    // A page that was deleted leads nowhere.
    back.pages.retain(|p| p.id != cover);
    let at = back.pages.iter().position(|p| p.id == id).unwrap();
    assert_eq!(page_table(&back, &Analysis::default(), at).unwrap().targets[0], None);
    // Output into another project, the rows lead nowhere.
    let mut target = Project::default();
    output_to_project(&prj, &Analysis::default(), &[prj.pages.len() - 1], &mut target).unwrap();
    assert!(target.pages[1].report.as_ref().and_then(|r| r.frozen.as_ref()).is_some_and(|f| f.links.is_empty()));
}

#[test]
fn a_failed_report_keeps_the_pages_of_its_block_and_shows_why_on_each() {
    let reports = |failed: bool| {
        let mut reg = crate::ext::Registry::default();
        reg.report("of_plugin", "Of a plugin", move |_: &Project, _: &Analysis| {
            let mut t = Table::new([if failed { "Error" } else { "Name" }]);
            if failed {
                t.push(vec!["no answer".into()], None);
            } else {
                (0..25).for_each(|i| t.push(vec![format!("row {i}")], None));
            }
            t.failed = failed;
            Ok(t)
        });
        reg.reports
    };
    let mut prj = demo_project();
    let kind = ReportId::new("of_plugin");
    prj.forms.reports.insert(kind, ReportForm { rows: 10, columns: vec!["Name".into()], ..Default::default() });
    prj.report_blocks.push(ReportBlock { name: "Names".into(), kind, auto: true, ..Default::default() });
    let ids = |prj: &Project| report_pages(prj, Some("Names")).into_iter().map(|i| prj.pages[i].id).collect::<Vec<_>>();
    generate_all_with(&mut prj, reports(false)).unwrap();
    let pages = ids(&prj);
    assert!(pages.len() > 1);

    let mut an = Analysis::build(&prj);
    an.set_reports(reports(true));
    assert!(!outdated(&prj, &an), "a block that follows the project does not follow a failure");
    for i in report_pages(&prj, Some("Names")) {
        assert_eq!(page_table(&prj, &an, i).unwrap().rows, [["no answer"]], "every page says why");
    }
    let done = generate_blocks(&mut prj, &an, &["Names".to_string()]).unwrap();
    assert_eq!((done.blocks.len(), done.skipped), (0, vec!["Names".to_string()]));
    generate_all_with(&mut prj, reports(true)).unwrap();
    assert_eq!(ids(&prj), pages);
}

#[test]
fn a_level_holds_the_blocks_at_and_below_it() {
    let block = |function: &str, location: &str| ReportBlock { function: function.into(), location: location.into(), ..Default::default() };
    let a1 = BlockLevel::new("=A1", "");
    assert!(a1.holds(&block("A1", "")) && a1.holds(&block("A1.P2", "CAB1")));
    assert!(!a1.holds(&block("A10", "")) && !a1.holds(&block("", "")));
    let cab = BlockLevel::new("A1", "+CAB1");
    assert!(cab.holds(&block("A1", "CAB1.F1")) && !cab.holds(&block("A1", "CAB2")));
    assert!(BlockLevel::default().holds(&block("", "")));
    assert_eq!((cab.designation(), BlockLevel::default().designation()), ("=A1+CAB1".to_string(), String::new()));
}

#[test]
fn the_tree_nests_function_then_location_levels() {
    let mut prj = Project::default();
    for (name, function, location) in [("C", "A1.P2", ""), ("D", "A1", "CAB1"), ("A", "", ""), ("B", "A1", "")] {
        prj.report_blocks.push(ReportBlock { name: name.into(), function: function.into(), location: location.into(), ..Default::default() });
    }
    let tree = block_tree(&prj, &BlockLevel::default());
    assert_eq!(tree.blocks, vec![2]);
    let a1 = &tree.children[0];
    assert_eq!((a1.level.designation(), a1.blocks.clone()), ("=A1".to_string(), vec![3]));
    let below: Vec<String> = a1.children.iter().map(|c| c.level.designation()).collect();
    assert_eq!(below, ["=A1.P2", "=A1+CAB1"]);
}

#[test]
fn deleting_a_level_keeps_fixed_pages_and_refuses_to_leave_no_page() {
    let mut prj = Project::default();
    prj.report_blocks.push(ReportBlock { name: "B".into(), function: "A1".into(), ..Default::default() });
    let page = |id: u64, frozen: bool| {
        let mut p = Page::new(id, &id.to_string(), "", PageKind::Report(ReportKind::TerminalDiagram.into()));
        p.report = Some(ReportPart { block: "B".into(), frozen: frozen.then(PageTable::default), ..Default::default() });
        p
    };
    prj.pages = vec![page(1, false), page(2, false)].into();
    let before = prj.clone();
    assert!(delete_at(&mut prj, &BlockLevel::new("A1", "")).is_err());
    assert_eq!(prj, before);
    prj.pages.push(page(3, true));
    let (blocks, pages) = delete_at(&mut prj, &BlockLevel::new("A1", "")).unwrap();
    assert_eq!((blocks, pages), (vec!["B".to_string()], vec!["1".to_string(), "2".to_string()]));
    assert_eq!(prj.pages.iter().map(|p| p.id).collect::<Vec<_>>(), [3]);
    assert!(prj.report_blocks.is_empty());
}

#[test]
fn stored_identifiers_with_signs_or_spaces_are_found() {
    let b = ReportBlock { name: "B".into(), function: " =A1.P2".into(), location: "+CAB1 ".into(), ..Default::default() };
    assert!(BlockLevel::new("A1", "").holds(&b) && BlockLevel::new("=A1.P2", "+CAB1").holds(&b));
    let mut prj = Project::default();
    prj.report_blocks.push(b);
    let tree = block_tree(&prj, &BlockLevel::default());
    assert_eq!(tree.children[0].level.designation(), "=A1");
    assert_eq!(tree.children[0].children[0].children[0].level.designation(), "=A1.P2+CAB1");
    assert_eq!(tree.subtree(), [0]);
}

#[test]
fn a_node_shows_only_the_blocks_of_its_own_level_and_below() {
    let mut prj = Project::default();
    for (name, function, location) in [("P", "", "CAB1"), ("Q", "A1", "CAB1"), ("R", "A1.P2", "CAB1")] {
        prj.report_blocks.push(ReportBlock { name: name.into(), function: function.into(), location: location.into(), ..Default::default() });
    }
    let tree = block_tree(&prj, &BlockLevel::default());
    let by: Vec<(String, Vec<usize>)> = flatten_nodes(&tree).into_iter().map(|n| (n.level.designation(), n.subtree())).collect();
    assert_eq!(by, [("".into(), vec![2, 1, 0]), ("=A1".into(), vec![2, 1]), ("=A1.P2".into(), vec![2]), ("=A1.P2+CAB1".into(), vec![2]), ("=A1+CAB1".into(), vec![1]), ("+CAB1".into(), vec![0])]);
}

fn flatten_nodes(node: &BlockNode) -> Vec<&BlockNode> {
    std::iter::once(node).chain(node.children.iter().flat_map(flatten_nodes)).collect()
}

#[test]
fn an_output_of_a_project_without_a_name_keeps_the_frozen_pages_of_the_target() {
    let mut src = demo_project();
    src.info.name.clear();
    let page = |id, part| {
        let mut page = Page::new(id, "R", "", PageKind::Report(ReportKind::DeviceList.into()));
        page.report = Some(part);
        page
    };
    let id = src.new_id();
    src.pages.push(page(id, ReportPart { frozen: Some(PageTable::default()), ..Default::default() }));
    let mut target = demo_project();
    target.report_blocks.push(ReportBlock { name: "List".into(), frozen: true, ..Default::default() });
    let id = target.new_id();
    target.pages.push(page(id, ReportPart { block: "List".into(), held: true, frozen: Some(PageTable::default()), ..Default::default() }));
    let before = target.pages.clone();
    assert_eq!(output_to_project(&src, &Analysis::default(), &[src.pages.len() - 1], &mut target), Ok(1));
    assert!(before.iter().all(|p| target.pages.iter().any(|q| q == p)));
    assert_eq!(target.pages.len(), before.len() + 1);
}

#[test]
fn the_frozen_pages_of_a_removed_block_are_live_again() {
    let mut prj = demo_project();
    let frozen = |block: &str, held| ReportPart { block: block.into(), held, frozen: Some(PageTable::default()), ..Default::default() };
    for part in [frozen("List", true), frozen("List", false)] {
        let mut page = Page::new(prj.new_id(), "R", "", PageKind::Report(ReportKind::DeviceList.into()));
        page.report = Some(part);
        prj.pages.push(page);
    }
    prj.report_blocks.push(ReportBlock { name: "List".into(), frozen: true, ..Default::default() });
    let block = prj.report_blocks.len() - 1;
    remove_block(&mut prj, block);
    let parts: Vec<ReportPart> = prj.pages.iter().rev().take(2).filter_map(|p| p.report.clone()).collect();
    assert!(parts.iter().all(|r| r.block.is_empty() && !r.held));
    // One the user froze alone stays frozen.
    assert_eq!(parts.iter().map(|r| r.frozen.is_some()).collect::<Vec<_>>(), [true, false]);
}

#[test]
fn a_page_output_from_another_project_keeps_the_name_of_its_block() {
    let mut prj = demo_project();
    let mut page = Page::new(prj.new_id(), "R", "", PageKind::Report(ReportKind::DeviceList.into()));
    page.report = Some(ReportPart { block: "List".into(), frozen: Some(PageTable { source: "Other".into(), ..Default::default() }), ..Default::default() });
    prj.pages.push(page.clone());
    prj.report_blocks.push(ReportBlock { name: "List".into(), ..Default::default() });
    let block = prj.report_blocks.len() - 1;
    remove_block(&mut prj, block);
    assert_eq!(prj.pages.last().unwrap().report, page.report);
}

/// A project with a report block "Names" and the reports that give it the rows `groups` (one of each group named).
fn with_rows(groups: &[&str], block: ReportBlock) -> (Project, Vec<crate::ext::Report>) {
    let rows: Vec<String> = groups.iter().map(|g| (*g).to_string()).collect();
    let mut reg = crate::ext::Registry::default();
    reg.report("of_plugin", "Of a plugin", move |_: &Project, _: &Analysis| {
        let mut t = Table::new(["Group", "Row"]);
        t.tag_columns = vec![0];
        rows.iter().enumerate().for_each(|(i, g)| t.push(vec![g.clone(), i.to_string()], None));
        Ok(t)
    });
    let mut prj = demo_project();
    let kind = ReportId::new("of_plugin");
    prj.forms.reports.insert(kind, ReportForm { rows: 5, ..Default::default() });
    let id = prj.new_id();
    prj.report_blocks.push(ReportBlock { id, name: "Names".into(), kind, ..block });
    (prj, reg.reports)
}

fn analysis_of(prj: &Project, reports: &[crate::ext::Report]) -> Analysis {
    let mut an = Analysis::build(prj);
    an.set_reports(reports.to_vec());
    an
}

/// The second column of the rows on every page of the block.
fn shown(prj: &Project, reports: &[crate::ext::Report], block: &str) -> Vec<Vec<String>> {
    let an = analysis_of(prj, reports);
    report_pages(prj, Some(block)).into_iter().map(|i| page_table(prj, &an, i).unwrap().rows.into_iter().map(|r| r[1].clone()).collect()).collect()
}

#[test]
fn a_group_starts_on_a_page_only_where_enough_of_its_rows_fit() {
    let groups = ["a", "a", "a", "b", "b", "b", "b", "b", "b", "b", "b", "c"];
    let pages = |keep| {
        let (mut prj, reports) = with_rows(&groups, ReportBlock { per_group: false, group_rows: keep, ..Default::default() });
        generate_all_with(&mut prj, reports.clone()).unwrap();
        let rows = shown(&prj, &reports, "Names");
        assert_eq!(rows.concat(), (0..groups.len()).map(|i| i.to_string()).collect::<Vec<_>>(), "every row once, in order");
        assert_eq!(stale_blocks(&prj, || analysis_of(&prj, &reports)), (vec![], vec![]));
        rows.iter().map(Vec::len).collect::<Vec<_>>()
    };
    assert_eq!(pages(0), [5, 5, 2]);
    assert_eq!(pages(2), [5, 5, 2], "two rows of b fit on the first page");
    // b starts on the second page; it does not fit on one and goes on on the third.
    assert_eq!(pages(3), [3, 5, 4]);
    assert_eq!(pages(100), [3, 5, 4]);
}

#[test]
fn changing_the_least_rows_of_a_group_changes_the_pages_that_are_there() {
    let (mut prj, reports) = with_rows(&["a", "a", "a", "b", "b", "b"], ReportBlock { per_group: false, auto: true, ..Default::default() });
    generate_all_with(&mut prj, reports.clone()).unwrap();
    let first = prj.pages[report_pages(&prj, Some("Names"))[0]].id;
    prj.report_blocks[0].group_rows = 3;
    let an = analysis_of(&prj, &reports);
    assert!(outdated(&prj, &an));
    assert_eq!(follow(&mut prj, &an), 1);
    assert_eq!(shown(&prj, &reports, "Names"), [["0", "1", "2"], ["3", "4", "5"]]);
    assert_eq!(prj.pages[report_pages(&prj, Some("Names"))[0]].id, first);
    assert!(!outdated(&prj, &analysis_of(&prj, &reports)));
}

#[test]
fn every_row_stays_on_one_page_until_a_block_with_least_rows_is_generated_again() {
    let groups = |a: usize| [vec!["a"; a], vec!["b"; 8]].concat();
    for auto in [false, true] {
        let (mut prj, reports) = with_rows(&groups(4), ReportBlock { per_group: false, group_rows: 3, auto, ..Default::default() });
        generate_all_with(&mut prj, reports.clone()).unwrap();
        assert_eq!(shown(&prj, &reports, "Names").iter().map(Vec::len).collect::<Vec<_>>(), [4, 5, 3]);
        // A row less: the page breaks wait for the next generation, and until then no row is lost or shown twice.
        let (_, fewer) = with_rows(&groups(3), ReportBlock::default());
        assert_eq!(shown(&prj, &fewer, "Names").concat(), (0..11).map(|i| i.to_string()).collect::<Vec<_>>());
        // As many pages are needed, with other breaks: told also where a locked page keeps the block from following.
        let page = report_pages(&prj, Some("Names"))[1];
        prj.pages[page].locked = true;
        let an = analysis_of(&prj, &fewer);
        assert_eq!(follow(&mut prj, &an), 0);
        assert_eq!(stale_blocks(&prj, || analysis_of(&prj, &fewer)), (vec![], vec!["Names".to_string()]));
        prj.pages[page].locked = false;
        generate_all_with(&mut prj, fewer.clone()).unwrap();
        assert_eq!(shown(&prj, &fewer, "Names").iter().map(Vec::len).collect::<Vec<_>>(), [3, 5, 3]);
        assert_eq!(stale_blocks(&prj, || analysis_of(&prj, &fewer)), (vec![], vec![]));
    }
}

#[test]
fn shortened_tags_do_not_change_the_rows_of_the_pages() {
    let groups = ["-X0", "=A1-X1", "=A1-X1", "=A2-X1", "=A2-X1", "=A2-X1", "=A2-X1", "=A2-X1"];
    let product = crate::model::TagParts { product: true, ..crate::model::TagParts::NONE };
    let pages = |per_group, block_groups: &str| {
        let view = crate::model::report_blocks::ReportView { tag_parts: Some(product), ..Default::default() };
        let (mut prj, reports) = with_rows(&groups, ReportBlock { per_group, group_rows: 10, groups: block_groups.into(), view, ..Default::default() });
        generate_all_with(&mut prj, reports.clone()).unwrap();
        let first = page_table(&prj, &analysis_of(&prj, &reports), report_pages(&prj, Some("Names"))[0]).unwrap();
        assert!(first.rows.iter().all(|r| !r[0].contains('=')), "{:?}", first.rows);
        shown(&prj, &reports, "Names")
    };
    assert_eq!(pages(false, ""), [vec!["0", "1", "2"], vec!["3", "4", "5", "6", "7"]]);
    // The groups are those of the full tags on the pages too.
    assert_eq!(pages(true, ""), [vec!["0"], vec!["1", "2"], vec!["3", "4", "5", "6", "7"]]);
    assert_eq!(pages(false, "=A1*"), [["1", "2"]]);
}

#[test]
fn only_the_tags_of_a_cell_are_shortened() {
    let parts = |keys: &[Aspect]| {
        let mut parts = crate::model::TagParts::NONE;
        keys.iter().for_each(|a| *parts.get_mut(*a) = true);
        parts
    };
    let product = parts(&[Aspect::Product]);
    let keep = ["+24V-1"].into_iter().collect();
    for (cell, short) in [
        ("=A1+CAB1-X1", "-X1"),
        ("=A1+CAB1-X1:3, ==P=A1++H1+CAB2#Z-K1-F2:A1", "-X1:3, -K1-F2:A1"),
        ("=A1+CAB1-F2:2 =A1+CAB1-W1 BN", "-F2:2 -W1 BN"),
        ("=A1+CAB1-W1 NYM-J 3x1.5", "-W1 NYM-J 3x1.5"),
        ("Too warm: =A1+CAB1-K1 70 > 55 °C, =A1+CAB1-K2 71 > 55 °C", "Too warm: -K1 70 > 55 °C, -K2 71 > 55 °C"),
        ("=A1+CAB1-G1:+, =A1+CAB1-G1:-", "-G1:+, -G1:-"),
        // An enclosure, potentials, numbers, texts.
        ("+CAB1, +24V, +24V-1, -5, – , -", "+CAB1, +24V, +24V-1, -5, – , -"),
        ("reserve", "reserve"),
        ("", ""),
    ] {
        assert_eq!(shorten_tags(cell, &product, &keep), short);
    }
    // The connection point is no part of the tag, whatever is in it.
    assert_eq!(shorten_tags("=A1+CAB1-U1-K1:A1-2", &parts(&[Aspect::Location]), &keep), "+CAB1-K1:A1-2");
}

#[test]
fn a_block_without_rows_has_a_page_when_it_says_so() {
    let count = |per_group, empty_page| {
        let (mut prj, reports) = with_rows(&["a"], ReportBlock { per_group, empty_page, groups: "-X9".into(), ..Default::default() });
        generate_all_with(&mut prj, reports.clone()).unwrap();
        let rows = shown(&prj, &reports, "Names");
        assert!(rows.concat().is_empty(), "no rows of other groups: {rows:?}");
        assert_eq!(stale_blocks(&prj, || analysis_of(&prj, &reports)), (vec![], vec![]));
        rows.len()
    };
    assert_eq!([count(true, false), count(true, true)], [0, 1]);
    assert_eq!([count(false, false), count(false, true)], [1, 1]);
}

#[test]
fn an_empty_result_leaves_frozen_pages_and_the_last_page_of_the_project() {
    let (mut prj, reports) = with_rows(&["a"], ReportBlock { per_group: true, ..Default::default() });
    generate_all_with(&mut prj, reports.clone()).unwrap();
    let (_, none) = with_rows(&[], ReportBlock::default());
    // The page fixed for itself stays, that of the block goes.
    let mut alone = prj.pages[report_pages(&prj, Some("Names"))[0]].clone();
    alone.id = prj.new_id();
    alone.report.as_mut().unwrap().frozen = Some(PageTable::default());
    prj.pages.push(alone.clone());
    let mut emptied = prj.clone();
    generate_all_with(&mut emptied, none.clone()).unwrap();
    assert_eq!(report_pages(&emptied, Some("Names")).into_iter().map(|i| emptied.pages[i].id).collect::<Vec<_>>(), [alone.id]);
    // A frozen block keeps its pages.
    let an = analysis_of(&prj, &reports);
    set_frozen(&mut prj, &an, 0, true).unwrap();
    let frozen = prj.clone();
    generate_all_with(&mut prj, none.clone()).unwrap();
    assert_eq!(prj, frozen);
    // A project never loses its only page.
    let an = analysis_of(&prj, &none);
    set_frozen(&mut prj, &an, 0, false).unwrap();
    let of_block = prj.pages[report_pages(&prj, Some("Names"))[0]].id;
    prj.pages.retain(|p| p.id == of_block);
    assert!(generate_all_with(&mut prj, none).is_err());
    assert_eq!(prj.pages.len(), 1);
}

#[test]
fn a_block_keeps_its_pages_through_a_rename_and_a_new_block_of_the_old_name() {
    let (mut prj, reports) = with_rows(&["a", "b"], ReportBlock::default());
    generate_all_with(&mut prj, reports.clone()).unwrap();
    let ids = |prj: &Project, name: &str| report_pages(prj, Some(name)).into_iter().map(|i| prj.pages[i].id).collect::<Vec<_>>();
    let pages = ids(&prj, "Names");
    assert!(rename_block(&mut prj, "Names", "Renamed"));
    let id = prj.new_id();
    let copy = ReportBlock { id, name: "Names".into(), result: String::new(), ..prj.report_blocks[0].clone() };
    prj.report_blocks.push(copy);
    generate_all_with(&mut prj, reports.clone()).unwrap();
    assert_eq!(ids(&prj, "Renamed"), pages);
    let own = ids(&prj, "Names");
    assert!(own.len() == 2 && own.iter().all(|p| !pages.contains(p)), "a copy of a block makes its own pages");
    // Pages copied within the project are the user's.
    let of_block = report_pages(&prj, Some("Names"));
    let copied = crate::transfer::duplicate_pages(&mut prj, &of_block, None).unwrap().pages;
    assert_eq!(ids(&prj, "Names"), own);
    assert!(prj.pages.iter().filter(|p| copied.contains(&p.id)).all(|p| p.report.as_ref().unwrap().block_id == 0));
}

#[test]
fn detached_pages_keep_their_content_and_the_block_makes_new_ones() {
    let (mut prj, reports) = with_rows(&["a", "b"], ReportBlock::default());
    generate_all_with(&mut prj, reports.clone()).unwrap();
    assert!(detach_pages(&mut prj, 0).is_err(), "the pages of a live block are not detached");
    let an = analysis_of(&prj, &reports);
    set_frozen(&mut prj, &an, 0, true).unwrap();
    let pages = report_pages(&prj, Some("Names"));
    let mut locked = prj.clone();
    locked.pages[pages[1]].locked = true;
    let before = locked.clone();
    assert!(detach_pages(&mut locked, 0).unwrap_err().contains("locked"));
    assert_eq!(locked, before);
    let tables: Vec<_> = pages.iter().map(|&i| page_table(&prj, &an, i)).collect();
    assert_eq!(detach_pages(&mut prj, 0).unwrap().len(), 2);
    assert!(report_pages(&prj, Some("Names")).is_empty() && prj.report_blocks[0].frozen);
    // Neither a new block of the name, a removal nor another generation touches them.
    set_frozen(&mut prj, &an, 0, false).unwrap();
    generate_all_with(&mut prj, reports.clone()).unwrap();
    assert_eq!(report_pages(&prj, Some("Names")).len(), 2);
    remove_block(&mut prj, 0);
    let read = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(pages.iter().map(|&i| page_table(&read, &an, i)).collect::<Vec<_>>(), tables);
    assert_eq!(refuse_fixed(&read.pages[pages[0]]).unwrap_err(), format!("Page {} has fixed content", read.pages[pages[0]].name));
}

#[test]
fn a_page_output_from_another_project_is_none_of_a_block_of_the_same_name() {
    let (mut src, reports) = with_rows(&["a"], ReportBlock::default());
    src.info.name = "Source".into();
    generate_all_with(&mut src, reports.clone()).unwrap();
    let an = analysis_of(&src, &reports);
    let pages = report_pages(&src, Some("Names"));
    let (mut target, _) = with_rows(&["a"], ReportBlock::default());
    assert_eq!(output_to_project(&src, &an, &pages, &mut target), Ok(1));
    let read = Project::from_json(&target.to_json()).unwrap();
    assert!(report_pages(&read, Some("Names")).is_empty());
    assert_eq!(block_tree(&read, &BlockLevel::default()).fixed.len(), 1);
    // Nothing tells the block of a project without a name from one of the target.
    src.info.name.clear();
    let (mut target, _) = with_rows(&["a"], ReportBlock::default());
    output_to_project(&src, &an, &pages, &mut target).unwrap();
    assert!(report_pages(&Project::from_json(&target.to_json()).unwrap(), Some("Names")).is_empty());
}
