use super::*;
use openecraft_core::model::Project;

fn draw(session: &mut Session, plugins: &Plugins, st: &mut BillUi) -> BillOut {
    let mut out = BillOut::default();
    let ctx = egui::Context::default();
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 1200.))), ..Default::default() }, |ui| {
            out = bill_pane(session, plugins, st, ui);
        })
        .drop_without_applying_deltas();
    }
    out
}

#[test]
fn drawing_the_pane_writes_nothing_in_every_grouping() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let (rev, writes) = (session.history.rev, session.prj.writes());
    let mut st = BillUi::default();
    for by in GroupBy::ALL {
        st.by = by;
        assert_eq!(draw(&mut session, &plugins, &mut st), BillOut::default());
        assert!(!st.made.as_ref().unwrap().1.is_empty());
    }
    assert_eq!((session.history.rev, session.prj.writes(), session.has_open_ops()), (rev, writes, false));
}

#[test]
fn a_quantity_is_one_undo_step_and_the_list_follows() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut st = BillUi::default();
    session.wait_opened(&plugins);
    draw(&mut session, &plugins, &mut st);
    let of = |st: &BillUi, part: &str| st.made.as_ref().unwrap().1.iter().flat_map(|g| &g.lines).find(|l| l.part == part).unwrap().clone();
    let (part, used) = st.made.as_ref().unwrap().1.iter().flat_map(|g| &g.lines).find_map(|l| Some((l.part.clone(), l.uses.iter().find(|u| u.index > 0 && u.quantity == u.count as f32)?.clone()))).unwrap();
    let (before, rev, total) = (Project::clone(&session.prj), session.history.rev, of(&st, &part).quantity);
    set_quantity(&mut session, &plugins, &used.tag, used.index, used.count + 3).unwrap();
    assert_eq!(session.history.rev, rev + 1);
    session.refresh(&plugins, false);
    draw(&mut session, &plugins, &mut st);
    assert_eq!(of(&st, &part).quantity, total + 3.0);
    session.undo();
    assert_eq!(Project::clone(&session.prj), before);
    assert!(set_quantity(&mut session, &plugins, "-NOPE1", 1, 2).is_err());
}

#[test]
fn the_menu_numbers_the_parts_in_one_undo_step() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.wait_opened(&plugins);
    let (before, rev) = (Project::clone(&session.prj), session.history.rev);
    number_parts(&mut session, &plugins, Numbering { start: 10, step: 10, ..Default::default() }).unwrap();
    assert_eq!(session.history.rev, rev + 1);
    session.refresh(&plugins, false);
    let mut st = BillUi::default();
    assert_eq!(draw(&mut session, &plugins, &mut st), BillOut::default());
    let items: Vec<_> = st.made.as_ref().unwrap().1[0].lines.iter().map(|l| l.item).collect();
    assert!(items.len() > 2 && items.iter().enumerate().all(|(i, n)| *n == Some(10 * (i as u32 + 1))), "{items:?}");
    session.undo();
    assert_eq!(Project::clone(&session.prj), before);
}

#[test]
fn the_menu_of_the_position_numbers_gives_and_removes_them() {
    use crate::app::testkit::{click, frame};
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.wait_opened(&plugins);
    let (mut st, rev) = (BillUi::default(), session.history.rev);
    let ctx = egui::Context::default();
    let mut draw = |ui: &mut egui::Ui| {
        let out = bill_pane(&mut session, &plugins, &mut st, ui);
        assert_eq!(out.error, None);
        session.refresh(&plugins, false);
        (session.history.rev, session.prj.bill_numbers.clone())
    };
    let none = egui::Modifiers::NONE;
    click(&ctx, "Position numbers", none, &mut draw);
    click(&ctx, "Per manufacturer", none, &mut draw);
    click(&ctx, "Number the parts", none, &mut draw);
    let ((now, given), texts) = frame(&ctx, Vec::new(), &mut draw);
    assert_eq!((now, given.restart), (rev + 1, openecraft_core::model::bill_numbers::Restart::Manufacturer), "one undo step");
    assert!(given.numbers.len() > 2 && texts.iter().any(|t| t.0.starts_with("1.   ")), "the lines show them");
    click(&ctx, "Position numbers", none, &mut draw);
    click(&ctx, "Remove the numbers", none, &mut draw);
    let ((now, given), _) = frame(&ctx, Vec::new(), &mut draw);
    assert_eq!((now, given.is_empty()), (rev + 2, true));
}

#[test]
fn a_part_without_a_device_is_listed_and_dragged_out_of_the_pane() {
    use crate::app::testkit::frame;
    use openecraft_ui::part_editor::PartDrag;
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    prj.parts.push(openecraft_core::parts::Part { number: "ZZ.SPARE-1".into(), description: "Spare lamp".into(), ..Default::default() });
    let mut session = Session::new(prj, None);
    session.wait_opened(&plugins);
    let mut st = BillUi { filter: "spare lamp".into(), ..Default::default() };
    let ctx = egui::Context::default();
    let mut draw = |ui: &mut egui::Ui| bill_pane(&mut session, &plugins, &mut st, ui);
    frame(&ctx, Vec::new(), &mut draw);
    let (_, texts) = frame(&ctx, Vec::new(), &mut draw);
    let at = texts.iter().find(|t| t.0.starts_with("ZZ.SPARE-1")).expect("listed").1.center();
    let press = egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE };
    frame(&ctx, vec![egui::Event::PointerMoved(at)], &mut draw);
    frame(&ctx, vec![press], &mut draw);
    frame(&ctx, vec![egui::Event::PointerMoved(at + egui::vec2(60.0, 40.0))], &mut draw);
    frame(&ctx, Vec::new(), &mut draw);
    assert_eq!(egui::DragAndDrop::payload::<PartDrag>(&ctx).as_deref(), Some(&PartDrag { number: "ZZ.SPARE-1".into() }), "what a page takes");
}
