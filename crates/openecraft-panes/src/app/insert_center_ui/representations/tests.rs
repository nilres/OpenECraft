use super::super::super::testkit::{click, click_icon, click_nth, frame};
use super::*;
use openecraft_core::model::Page;
use openecraft_core::parts::Part;
use serde_json::json;

fn variant(kind: u64, id: u64, description: &str) -> Value {
    let symbol = json!({ "key": format!("user:ema:card:{kind}:{id}"), "name": format!("Card ({kind}/{id})"), "pins": [{ "label": "1" }] });
    json!({ "function_type": kind, "variant_id": id, "description": description, "symbol": symbol, "warnings": [] })
}

/// A session whose open page is of `kind`, and a part with the variants of an import.
fn card(kind: PageKind) -> (Session, Part) {
    let mut prj = Project::new_default();
    prj.pages = vec![Page::new(1, "1", "", kind)].into();
    let mut warned = variant(1, 1, "");
    warned["warnings"] = json!(["property 20010/0", "property 20029/1"]);
    warned["unresolved"] = json!([{ "master": "LIB/1/0", "object": "O26" }]);
    let mut model = variant(10, 0, "");
    model["symbol"]["pins"] = json!([]);
    let unread = json!({ "source": "x.ema", "error": "Missing EMA x.ema" });
    let variants = [variant(1, 0, "All channels"), warned, variant(2, 0, ""), variant(4, 0, "Front"), variant(6, 0, ""), variant(7, 0, ""), model, unread];
    let part = Part { number: "CARD".into(), eplan_variants: variants.into_iter().map(Into::into).collect(), ..Default::default() };
    (Session::new(prj, None), part)
}

fn texts(ctx: &egui::Context, session: &Session, part: &Part) -> Vec<String> {
    frame(ctx, Vec::new(), &mut |ui| show(ui, session, part));
    frame(ctx, Vec::new(), &mut |ui| show(ui, session, part)).1.into_iter().map(|(t, _)| t).collect()
}

/// #2579: the headings are the names of the types, an unknown number as it is, and those of the page come first.
#[test]
fn the_variants_are_grouped_by_their_type_with_those_of_the_page_first() {
    let headings = |kind| {
        let (session, part) = card(kind);
        texts(&egui::Context::default(), &session, &part).into_iter().filter(|t| t.ends_with(')') && !t.starts_with("Macros")).collect::<Vec<_>>()
    };
    assert_eq!(headings(PageKind::Schematic), ["Multi-line (2)", "Single-line (1)", "Overview (1)", "Panel layout (1)", "Representation type 7 (1)", "3D (1)"]);
    assert_eq!(headings(PageKind::Overview)[..3], ["Overview (1)", "Single-line (1)", "Multi-line (2)"]);
    assert_eq!(headings(PageKind::Mounting(1))[..2], ["Panel layout (1)", "Multi-line (2)"]);
    assert_eq!(headings(PageKind::Model(1))[..2], ["3D (1)", "Multi-line (2)"]);
}

#[test]
fn a_variant_is_named_by_its_description_else_by_its_letter_and_is_picked_by_a_click() {
    let ctx = egui::Context::default();
    let (session, part) = card(PageKind::Schematic);
    let shown = texts(&ctx, &session, &part);
    assert_eq!(shown[1..4], ["All channels", "Variant A", "Variant B"], "{shown:?}");
    let mut draw = |ui: &mut egui::Ui| show(ui, &session, &part);
    assert_eq!(click(&ctx, "All channels", egui::Modifiers::NONE, &mut draw).as_deref(), Some("user:ema:card:1:0"));
    assert_eq!(click(&ctx, "Variant B", egui::Modifiers::NONE, &mut draw).as_deref(), Some("user:ema:card:1:1"));
    // The 3D macro has nothing a page can take.
    let last = shown.iter().filter(|t| t.contains("Variant A")).count() - 1;
    assert_eq!(click_nth(&ctx, "Variant A", last, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut draw), None);
}

#[test]
fn the_technical_notes_show_after_a_click_on_their_icon() {
    let ctx = egui::Context::default();
    let (session, part) = card(PageKind::Schematic);
    let notes = |texts: &[String]| texts.iter().filter(|t| t.contains("property 200") || t.contains("Unresolved") || t.contains("Missing EMA")).cloned().collect::<Vec<_>>();
    assert!(notes(&texts(&ctx, &session, &part)).is_empty());
    click_icon(&ctx, "Technical notes", &mut |ui| show(ui, &session, &part));
    assert_eq!(notes(&texts(&ctx, &session, &part)), ["property 20010/0", "property 20029/1", "Unresolved placements (1)"]);
}

#[test]
fn a_large_preview_shows_while_the_pointer_is_over_an_entry() {
    let ctx = egui::Context::default();
    let (session, part) = card(PageKind::Schematic);
    let mut draw = |ui: &mut egui::Ui| show(ui, &session, &part);
    frame(&ctx, Vec::new(), &mut draw);
    let at = frame(&ctx, Vec::new(), &mut draw).1.into_iter().find(|(t, _)| t == "All channels").unwrap().1.center();
    frame(&ctx, vec![egui::Event::PointerMoved(at)], &mut draw);
    for _ in 0..8 {
        frame(&ctx, Vec::new(), &mut draw);
    }
    assert!(texts(&ctx, &session, &part).iter().any(|t| t == "Card (1/0)"));
}
