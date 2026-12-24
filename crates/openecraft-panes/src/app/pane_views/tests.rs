use super::*;
use openecraft_core::forms::{ReportSort, ViewLevel};
use openecraft_core::parts::PartsDb;
use openecraft_core::sample;
use openecraft_view::{ViewParams, ViewRows};

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

fn session() -> Session {
    let mut s = Session::new(sample::demo_project(), None);
    s.wait_opened(&plugins());
    s
}

/// Stores `def` in the project of `s`.
fn define(s: &mut Session, def: ViewDef) {
    super::super::plugins_ui::run_named(s, &plugins(), "define_view", serde_json::json!({ "definition": serde_json::to_string(&def).unwrap() })).unwrap();
}

fn shown(s: &Session, views: &PaneViews, root: ReportRoot) -> String {
    views.shown(&plugins(), &s.prj, root).name
}

#[test]
fn every_navigator_but_the_layers_offers_its_shipped_views_and_shows_the_first() {
    let (s, p) = (session(), plugins());
    let mut names = Vec::new();
    for (tab, root, shipped) in SHIPPED {
        assert!(roots(tab).any(|r| r == root));
        assert_eq!(shown(&s, &PaneViews::default(), root.clone()), shipped);
        let offered = offered(&p, &s.prj, &root);
        assert_eq!(offered[0].name, shipped);
        names.extend(offered.into_iter().map(|v| v.name));
    }
    names.sort();
    let mut all: Vec<String> = openecraft_view::shipped().into_iter().map(|v| v.name).collect();
    all.sort();
    assert_eq!(names, all, "every shipped view has its pane");
    assert_eq!(roots(LeftTab::Layers).count(), 0);
}

#[test]
fn a_copy_is_one_undo_step_and_a_view_that_is_gone_gives_way_to_the_shipped_one() {
    let (mut s, p) = (session(), plugins());
    let mut views = PaneViews::default();
    let def = views.shown(&p, &s.prj, ReportRoot::Device);
    let (before, rev) = (s.prj.clone(), s.history.rev);
    let name = copy_to_project(&mut s, &p, &def).unwrap();
    assert_eq!((name.as_str(), s.history.rev), ("devices_by_structure_copy", rev + 1));
    let copy = p.view_of(&s.prj, &name).unwrap();
    assert_eq!(title(&copy), "Devices by structure (copy)");
    assert_eq!(ViewDef { name: def.name.clone(), title: def.title.clone(), ..copy }, def, "the same but for its name and title");
    assert_eq!(copy_to_project(&mut s, &p, &def).unwrap(), "devices_by_structure_copy_2");
    s.undo();

    views.choose(&ReportRoot::Device, &name);
    assert_eq!(shown(&s, &views, ReportRoot::Device), name);
    s.undo();
    assert!(s.prj == before);
    assert_eq!(shown(&s, &views, ReportRoot::Device), "devices_by_structure");
    s.redo();
    assert_eq!(shown(&s, &views, ReportRoot::Device), name, "the choice is kept while the view is gone");

    // A view of the name that lists another kind of object is not the one chosen.
    s.undo();
    define(&mut s, ViewDef { name: name.clone(), root: ReportRoot::Cable, ..Default::default() });
    assert_eq!(shown(&s, &views, ReportRoot::Device), "devices_by_structure");
    views.choose(&ReportRoot::Device, "devices_by_structure");
    assert_eq!(views, PaneViews::default());
}

/// The rows below each heading of the view `def`.
fn grouped(s: &mut Session, def: &ViewDef, own: &[&str]) -> (Vec<(String, Vec<usize>)>, ViewRows) {
    let db = PartsDb::default();
    let (tree, rows) = s.view(&plugins(), &def.name, &ViewParams { parts: Some(&db), ..Default::default() }).unwrap();
    (groups(def, &tree, own), rows.clone())
}

#[test]
fn the_levels_a_pane_groups_by_itself_give_no_heading_and_the_others_one_each() {
    let (mut s, p) = (session(), plugins());
    for (root, own) in [(ReportRoot::PlcPoint, vec!["channel.card"]), (ReportRoot::StripTerminal, vec!["strip.tag"]), (ReportRoot::Unplaced, vec!["unplaced.kind", "unplaced.device"])] {
        let def = PaneViews::default().shown(&p, &s.prj, root);
        let (groups, rows) = grouped(&mut s, &def, &own);
        assert_eq!(groups, [(String::new(), (0..rows.rows.len()).collect())], "{}: all rows in the order of the view", def.name);
    }
    let level = |f: &str| ViewLevel { by: LevelKey::Format(f.into()) };
    let def = ViewDef { name: "by_device".into(), root: ReportRoot::Unplaced, levels: vec![level("unplaced.kind"), level("unplaced.device")], ..Default::default() };
    define(&mut s, def.clone());
    let (groups, rows) = grouped(&mut s, &def, &["unplaced.kind"]);
    assert!(groups.len() > 1);
    let device = |i: usize| rows.rows[i].unplaced().unwrap().item.tag.clone();
    assert!(groups.iter().all(|(heading, at)| at.iter().all(|&i| device(i) == *heading || device(i).is_empty())));
    let (nested, _) = grouped(&mut s, &def, &[]);
    assert!(nested.iter().all(|(heading, _)| heading.contains(" › ")), "{nested:?}");
    assert_eq!(nested.iter().map(|g| g.1.len()).sum::<usize>(), rows.rows.len());
}

/// A frame with `body`.
fn draw(ctx: &egui::Context, body: impl FnMut(&mut egui::Ui)) {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
    ctx.run_ui(input, body).drop_without_applying_deltas();
}

/// Each pane drawn with a view of the project that has no input, two levels of headings and the
/// rows the other way round.
#[test]
fn the_panes_draw_a_view_of_the_project_with_its_groups() {
    use super::super::{cables_pane, check_ui, connections_pane, plc_pane, review_ui, strips_pane, unplaced_pane};
    let (mut s, p, ctx, db) = (session(), plugins(), egui::Context::default(), PartsDb::default());
    let page = s.prj.pages[0].id;
    s.edit(openecraft_core::engine::Origin::Editor, "comment", |prj| {
        openecraft_core::review::add_comment(prj, page, openecraft_core::geom::p(1.0, 1.0), "user", "2026-12-24", "text");
    });
    let mut views = PaneViews::default();
    for (root, by) in [
        (ReportRoot::WireUnit, "wire.number"),
        (ReportRoot::Cable, "cable.tag"),
        (ReportRoot::PlcPoint, "channel.card"),
        (ReportRoot::StripTerminal, "strip.tag"),
        (ReportRoot::PlugContact, "plug.tag"),
        (ReportRoot::Unplaced, "unplaced.title"),
        (ReportRoot::Issue, "issue.message"),
        (ReportRoot::Comment, "comment.author"),
    ] {
        let name = format!("own_{}", PaneViews::shipped(&root));
        // Twice, so that a level the pane groups by itself has a heading too.
        let levels = vec![ViewLevel { by: LevelKey::Format(by.into()) }, ViewLevel { by: LevelKey::Format(format!("{by} ")) }];
        define(&mut s, ViewDef { name: name.clone(), root: root.clone(), levels, sorts: vec![ReportSort { format: by.into(), descending: true }], ..Default::default() });
        views.choose(&root, &name);
    }
    s.refresh(&p, false);
    s.analysis.issues = vec![openecraft_core::issue::Issue::plain(openecraft_core::issue::Severity::Error, "message", None)];
    let mut connections = connections_pane::ConnectionsPane::default();
    connections.filter = "typed before".into();
    let mut cables = cables_pane::CablesPane::default();
    let mut plc = plc_pane::PlcPane::default();
    let mut strips = strips_pane::StripsPane::default();
    let mut unplaced = unplaced_pane::UnplacedPane::default();
    let (mut check, mut review) = (check_ui::CheckUi { filter: "typed before".into(), ..Default::default() }, review_ui::ReviewUi::default());
    review.all_pages = true;
    for _ in 0..2 {
        connections.update(&mut s, &p, &views);
        cables.update(&mut s, &p, &views);
        plc.update(&mut s, &p, &views);
        strips.update(&mut s, &p, &views);
        unplaced.update(&mut s, &p, &views, &db);
        check.update(&mut s, &p, &views);
        review.update(&mut s, &p, &views);
        draw(&ctx, |ui| {
            connections.ui(ui, &s, true);
            cables.ui(ui, &s, &cables_pane::CablesCan { add: true, rename: true, target: "" });
            plc.ui(ui, &s);
            strips.ui(ui, &s, true);
            unplaced.ui(ui, &s, &db);
        });
        check.shown(0);
        review.shown_comments(0, None);
    }
    assert_eq!(connections.units().count(), openecraft_view::wire_units(&s.prj, &s.analysis).len(), "a view without an input ignores the filter");
    let mut tags: Vec<String> = cables.tags().cloned().collect();
    assert!(!tags.is_empty());
    tags.sort();
    let mut all: Vec<String> = s.prj.cables.iter().map(|c| c.tag.clone()).collect();
    all.sort();
    assert_eq!(tags, all, "the cables in the groups are listed");
    assert!(plc.cards().count() > 0);
    assert!(unplaced.entries().count() > 0, "the insert center lists what the shipped view lists");
    assert!(check.view.error.is_none() && review.comments.error.is_none());
    assert_eq!(check.shown(0).iter().map(|g| (g.0, g.1.len())).collect::<Vec<_>>(), [("message › message", 1)]);
    assert_eq!(review.shown_comments(0, None).iter().map(|c| c.0).collect::<Vec<_>>(), ["user › user"]);
}
