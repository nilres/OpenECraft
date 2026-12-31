use super::super::testkit::click;
use super::*;

#[test]
fn a_click_on_a_message_asks_the_window_to_show_its_object() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.wait_opened(&plugins);
    session.analysis.issues = vec![Issue::plain(Severity::Error, "A message of the test", Some((1, 7)))];
    let (views, mut st, rev) = (PaneViews::default(), CheckUi::default(), session.history.rev);
    let ctx = egui::Context::default();
    let out = click(&ctx, "A message of the test", egui::Modifiers::NONE, &mut |ui| {
        st.update(&mut session, &plugins, &views);
        check_pane(&mut session, &plugins, &mut st, &BTreeSet::new(), "user", ui)
    });
    assert_eq!(out.jump, Some((1, 7)));
    assert!(out.errors.is_empty() && out.csv.is_none() && !out.show_layout && out.ask.is_none());
    assert_eq!(session.history.rev, rev);
}

fn row(check: &str, message: &str, target: Option<(usize, u64)>, object: &str, objects: &[u64]) -> IssueRow {
    let mut issue = Issue::plain(Severity::Warning, message, target).about(objects.iter().copied());
    issue.check = check.into();
    IssueRow { issue, page: String::new(), object: object.into(), check: check.into(), category: String::new() }
}

/// Roadmap F15.4: the selection and the trade limit the messages.
#[test]
fn messages_are_limited_to_the_selection_and_to_a_trade() {
    let rows = vec![row("devices", "own", Some((0, 5)), "-K1", &[]), row("devices", "names it", Some((0, 9)), "-K2", &[5]), row("pages", "device", Some((1, 7)), "-K1", &[]), row("fluid", "other", Some((1, 8)), "-V1", &[])];
    let mut st = CheckUi::default();
    st.view.groups = vec![(String::new(), rows)];
    let selected = BTreeSet::from([5]);
    let limits = Limits { facts: Facts::default(), selected: &selected, tags: BTreeSet::from(["-K1".to_string()]), trades: HashMap::from([("devices", "electrical"), ("pages", ""), ("fluid", "fluid")]) };
    let shown = |st: &mut CheckUi| st.limited(0, &limits).into_iter().flat_map(|g| g.1).map(|m| m.issue.message()).collect::<Vec<_>>();
    assert_eq!(shown(&mut st).len(), 4);
    st.selection = true;
    assert_eq!(shown(&mut st), ["own", "names it", "device"]);
    (st.selection, st.trade) = (false, Some("fluid".into()));
    assert_eq!(shown(&mut st), ["device", "other"], "a check of no trade is shown with each");
}

#[test]
fn next_and_previous_go_round_the_messages_shown() {
    let rows = [row("a", "1", None, "", &[]), row("a", "2", None, "", &[]), row("a", "3", None, "", &[])];
    let rows: Vec<&IssueRow> = rows.iter().collect();
    let key = |i: usize| rows[i].issue.finding_key();
    let next = |current: Option<usize>, forward| next_message(&rows, current.map(key).as_deref(), forward).unwrap().issue.message();
    assert_eq!((next(None, true), next(None, false)), ("1".into(), "3".into()));
    assert_eq!((next(Some(0), true), next(Some(2), true), next(Some(0), false)), ("2".into(), "1".into(), "3".into()));
    assert!(next_message(&[], None, true).is_none() && next_message(&[], None, false).is_none());
}

#[test]
fn the_pane_goes_to_the_next_message_when_it_is_asked() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.wait_opened(&plugins);
    session.analysis.issues = vec![Issue::plain(Severity::Error, "first", Some((0, 7))), Issue::plain(Severity::Error, "second", Some((1, 8)))];
    let (views, mut st, ctx) = (PaneViews::default(), CheckUi::default(), egui::Context::default());
    let mut jumps = Vec::new();
    for forward in [None, None, Some(true), Some(true), Some(false)] {
        st.step = forward;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            st.update(&mut session, &plugins, &views);
            jumps.extend(check_pane(&mut session, &plugins, &mut st, &BTreeSet::new(), "user", ui).jump);
        })
        .textures_delta
        .clear();
    }
    assert_eq!(jumps, [(0, 7), (1, 8), (0, 7)]);
}

#[test]
fn the_other_objects_of_a_message_are_named_with_their_page() {
    let prj = openecraft_core::sample::demo_project();
    let (pi, s) = prj.pages.iter().enumerate().find_map(|(pi, p)| p.symbols.iter().find(|s| !s.tag.is_empty()).map(|s| (pi, s))).unwrap();
    let issue = Issue::plain(Severity::Error, "x", Some((0, 1))).about([s.id, prj.pages[0].id, 999_999_999]);
    let places = further_places(&prj, &issue);
    assert_eq!(places.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>(), [(pi, s.id), (0, 0)]);
    assert!(places[0].2.contains(s.tag.as_str()), "{places:?}");
}

#[test]
fn the_switches_are_kept_for_the_next_start() {
    let st = CheckUi { notes: false, trade: Some("fluid".into()), ..Default::default() };
    let kept: MessageFilter = serde_json::from_str(&serde_json::to_string(&st.kept()).unwrap()).unwrap();
    assert_eq!(CheckUi::with_filter(&kept).kept(), st.kept());
}

/// Roadmap F15.4: the columns chosen and the one sorted by are kept too; settings of an older version have the usual ones.
#[test]
fn the_columns_are_kept_for_the_next_start() {
    let st = CheckUi { columns: vec![Column::Message, Column::X], sort: (Column::X.number(), true), ..Default::default() };
    let kept: MessageFilter = serde_json::from_str(&serde_json::to_string(&st.kept()).unwrap()).unwrap();
    let next = CheckUi::with_filter(&kept);
    assert_eq!((next.columns, next.sort), (st.columns, st.sort));
    let old: MessageFilter = serde_json::from_str(r#"{ "errors": false }"#).unwrap();
    assert_eq!(old.columns, Column::DEFAULT);
}

/// Roadmap F13.9: a run over three faulty parts lists one finding each, one marked done stays it in the next run, the
/// tree marks the others and a click names the part to open.
#[test]
fn the_findings_of_faulty_parts_are_marked_accepted_and_opened() {
    use openecraft_core::parts::{portal::Lifecycle, Part};
    let part = |number: &str| Part { number: number.into(), description: "Contactor".into(), manufacturer: "ACME".into(), ..Default::default() };
    let parts = vec![
        part("ACME.GOOD"),
        Part { erp_number: "100".into(), ..part("ACME.ERP-1") },
        Part { width: -5.0, ..part("ACME.WIDTH") },
        Part { lifecycle: Lifecycle::Discontinued, successor: "ACME.GOOD".into(), ..part("ACME.OLD") },
        Part { erp_number: "100".into(), ..part("ACME.ERP-2") },
    ];
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::model::Project { parts, ..Default::default() }, None);
    session.wait_opened(&plugins);
    session.refresh(&plugins, true);
    let found = |s: &Session| s.analysis.issues.iter().filter(|i| !i.parts.is_empty()).map(|i| (i.message(), i.accepted)).collect::<BTreeSet<_>>();
    let (erp, width, old) = ("The parts ACME.ERP-1, ACME.ERP-2 have the same ERP number 100", "Part ACME.WIDTH: the width -5 is not plausible", "Part ACME.OLD is discontinued, successor ACME.GOOD");
    assert_eq!(found(&session), [erp, width, old].map(|m| (m.to_string(), false)).into());

    // The done flag is the acceptance of the message: it holds in the next run, also when the value is another one.
    let issue = session.analysis.issues.iter().find(|i| i.message() == width).unwrap().clone();
    check_step(&mut session, &plugins, Step::Accept { issue, on: true, note: String::new(), user: "user".into(), date: "2026-12-27".into() }).unwrap();
    edit_copy(&mut session, "set_width", |prj| {
        prj.parts[2].width = -6.0;
        Ok(())
    })
    .unwrap();
    session.refresh(&plugins, true);
    let width = "Part ACME.WIDTH: the width -6 is not plausible";
    assert_eq!(found(&session), [(erp.to_string(), false), (width.to_string(), true), (old.to_string(), false)].into());

    let marks = crate::parts_ui::part_marks(&session.analysis.issues);
    assert_eq!(marks.keys().map(String::as_str).collect::<Vec<_>>(), ["ACME.ERP-1", "ACME.ERP-2", "ACME.OLD"]);
    assert_eq!(marks["ACME.OLD"], (Severity::Warning, vec![old.to_string()]));

    let (views, mut st, ctx) = (PaneViews::default(), CheckUi::default(), egui::Context::default());
    let out = click(&ctx, old, egui::Modifiers::NONE, &mut |ui| {
        st.update(&mut session, &plugins, &views);
        check_pane(&mut session, &plugins, &mut st, &BTreeSet::new(), "user", ui)
    });
    assert_eq!((out.part.as_deref(), out.jump), (Some("ACME.OLD"), None));

    // The check scheme of the project switches the check off.
    check_step(&mut session, &plugins, Step::Check("part_properties".into(), false)).unwrap();
    session.refresh(&plugins, true);
    assert!(!found(&session).iter().any(|(m, _)| m == width));
}
