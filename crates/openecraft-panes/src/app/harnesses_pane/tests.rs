use super::*;
use openecraft_core::engine::Origin;
use openecraft_core::harness::{Fixing, Protection};
use openecraft_core::sample::demo_project;

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

fn session() -> Session {
    let mut s = Session::new(demo_project(), None);
    s.wait_opened(&plugins());
    s
}

/// A frame as the editor draws it: the view brought up to date, then the pane. Gives the texts drawn.
fn frame(ctx: &egui::Context, pane: &mut HarnessesPane, s: &mut Session, selection: &BTreeSet<u64>) -> String {
    pane.update(s, &plugins(), &PaneViews::default());
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 2000.0))), ..Default::default() };
    let out = ctx.run_ui(input, |ui| {
        pane.ui(ui, s, selection);
    });
    let texts: Vec<String> = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
    out.drop_without_applying_deltas();
    texts.join("\n")
}

fn of(pane: &HarnessesPane, kind: HarnessKind) -> Vec<HarnessItem> {
    pane.items().filter(|h| h.kind == kind).cloned().collect()
}

#[test]
fn the_rows_follow_an_edit_and_an_idle_frame_evaluates_none() {
    let (mut s, mut pane, ctx) = (session(), HarnessesPane::default(), egui::Context::default());
    for _ in 0..2 {
        frame(&ctx, &mut pane, &mut s, &BTreeSet::new());
    }
    let wires = of(&pane, HarnessKind::Wire).len();
    assert!(wires > 0 && of(&pane, HarnessKind::Fixing).is_empty());
    let evaluated = s.views_evaluated();
    frame(&ctx, &mut pane, &mut s, &BTreeSet::new());
    assert_eq!(s.views_evaluated(), evaluated, "an idle frame evaluates no row");

    s.edit(Origin::Editor, "set_harness_fixing", |prj| {
        let id = prj.new_id();
        prj.harnesses[0].fixings.push(Fixing { id, name: "F9".into(), ..Default::default() });
        prj.harnesses[0].protections.push(Protection { id: id + 1, name: "P9".into(), ..Default::default() });
    });
    s.refresh(&plugins(), false);
    s.analysis_now(&plugins());
    for _ in 0..2 {
        frame(&ctx, &mut pane, &mut s, &BTreeSet::new());
    }
    assert!(of(&pane, HarnessKind::Fixing).iter().any(|f| f.name == "F9"));
    assert_eq!(of(&pane, HarnessKind::Wire).len(), wires);
}

/// A wire selected on the page opens its harness at its row; what is selected already opens nothing again.
#[test]
fn a_wire_is_found_from_its_harness_and_back() {
    let (mut s, mut pane, ctx) = (session(), HarnessesPane::default(), egui::Context::default());
    for _ in 0..2 {
        frame(&ctx, &mut pane, &mut s, &BTreeSet::new());
    }
    let wire = of(&pane, HarnessKind::Wire).into_iter().find(|w| !w.places.is_empty()).unwrap();
    let text = frame(&ctx, &mut pane, &mut s, &BTreeSet::new());
    assert!(text.contains(&wire.harness) && !text.contains(&wire.name), "{text}");
    let (page, id) = wire.places[0];
    s.page = page;
    let mut text = String::new();
    // The headings open with an animation.
    for _ in 0..30 {
        text = frame(&ctx, &mut pane, &mut s, &BTreeSet::from([id]));
    }
    assert!(text.contains(&wire.title()), "{} in {text}", wire.title());
}

#[test]
fn the_filter_keeps_what_contains_it() {
    let (mut s, mut pane, ctx) = (session(), HarnessesPane::default(), egui::Context::default());
    for _ in 0..2 {
        frame(&ctx, &mut pane, &mut s, &BTreeSet::new());
    }
    let wire = of(&pane, HarnessKind::Wire)[0].name.clone();
    pane.filter = wire.clone();
    for _ in 0..2 {
        frame(&ctx, &mut pane, &mut s, &BTreeSet::new());
    }
    assert_eq!(pane.items().map(|h| h.name.as_str()).collect::<Vec<_>>(), [wire.as_str()]);
}
