use super::*;
use crate::editor::Editor;
use egui::{Event, PointerButton, Pos2, RawInput};
use std::cell::Cell;
use openecraft_core::analysis::Analysis;
use openecraft_core::geom::p;
use openecraft_core::index::Index;
use openecraft_core::model::TextItem;

/// A project with the free text "Hello" on its page: the project and the id of the text.
fn with_text() -> (Project, u64) {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages[0].texts.push(TextItem { id, pos: p(120.0, 100.0), text: "Hello".into(), size: 5.0, ..Default::default() });
    (prj, id)
}

#[test]
fn the_frame_ends_by_the_keys_and_the_focus() {
    assert_eq!(end(true, false, false, false), End::Open, "typing");
    assert_eq!(end(false, false, false, true), End::Open, "takes the keys only now");
    assert_eq!(end(true, false, true, false), End::Write, "Enter");
    assert_eq!(end(false, false, false, false), End::Write, "clicked beside it");
    assert_eq!(end(false, true, false, false), End::Cancel, "Esc");
}

/// The text typed is an edit of its page, given as typed ops (the undo step of the
/// application); an unchanged text writes nothing, and a frame of another page nothing.
#[test]
fn the_text_typed_is_written_as_an_edit_of_its_page() {
    let (prj, id) = with_text();
    let mut ed = Editor::default();
    assert!(ed.edit_text_in_place(&prj, 0, id));
    assert_eq!(ed.selection, BTreeSet::from([id]));
    let mut cow = CopyOnWrite::new(&prj);
    ed.write_text_frame(&mut cow, 0);
    assert!(!cow.written() && ed.text_frame.is_none(), "unchanged: nothing written");

    ed.edit_text_in_place(&prj, 0, id);
    ed.text_frame.as_mut().unwrap().text = "Hello\nWorld".into();
    let mut cow = CopyOnWrite::new(&prj);
    ed.write_text_frame(&mut cow, 0);
    assert!(!cow.ops().is_empty());
    assert_eq!(cow.pages[0].texts[0].text, "Hello\nWorld");

    ed.edit_text_in_place(&prj, 0, id);
    ed.text_frame.as_mut().unwrap().page = 999;
    let mut cow = CopyOnWrite::new(&prj);
    ed.write_text_frame(&mut cow, 0);
    assert!(!cow.written());
    assert!(!ed.edit_text_in_place(&prj, 0, 999_999), "no free text");
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

fn click(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() }
}

/// #1149: a double-click on a free text with the Select tool edits it on the page; Shift+Enter
/// breaks the line, Enter writes it; Esc leaves it as it was.
#[test]
fn a_double_click_edits_a_free_text_on_the_page() {
    let (mut prj, id) = with_text();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    let time = Cell::new(0.0);
    let frame = |ed: &mut Editor, prj: &mut Project, events: Vec<Event>| {
        time.set(time.get() + 0.05);
        let (idx, an) = (Index::build(prj), Analysis::build(prj));
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.))), events, time: Some(time.get()), ..Default::default() };
        ctx.run_ui(input, |ui| {
            ed.ui(ui, &mut CopyOnWrite::direct(prj), 0, &idx, &an);
        })
        .drop_without_applying_deltas();
    };
    frame(&mut ed, &mut prj, vec![]);
    frame(&mut ed, &mut prj, vec![]);
    let bounds = openecraft_core::render::text_bounds(&prj, 0, &prj.pages[0].texts[0]);
    let at = ed.w2s(ed.screen, bounds.center());
    frame(&mut ed, &mut prj, vec![Event::PointerMoved(at)]);
    for _ in 0..2 {
        frame(&mut ed, &mut prj, vec![click(at, true)]);
        frame(&mut ed, &mut prj, vec![click(at, false)]);
    }
    assert_eq!(ed.text_frame.as_ref().map(|f| f.id), Some(id), "the frame is open");
    assert!(ed.busy(), "the application commits no edit while the frame is open");
    frame(&mut ed, &mut prj, vec![]);
    frame(&mut ed, &mut prj, vec![Event::Text("Motor".into())]);
    frame(&mut ed, &mut prj, vec![key(Key::Enter, Modifiers::SHIFT)]);
    frame(&mut ed, &mut prj, vec![Event::Text("M1".into())]);
    assert_eq!(ed.text_frame.as_ref().map(|f| f.text.as_str()), Some("Motor\nM1"), "all selected at first, typed over");
    assert_eq!(prj.pages[0].texts[0].text, "Hello", "not written while typing");
    frame(&mut ed, &mut prj, vec![key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(prj.pages[0].texts[0].text, "Motor\nM1");
    assert!(ed.text_frame.is_none());

    // Esc: the text stays as it was.
    let bounds = openecraft_core::render::text_bounds(&prj, 0, &prj.pages[0].texts[0]);
    let at = ed.w2s(ed.screen, bounds.center()) + vec2(0.0, 1.0);
    frame(&mut ed, &mut prj, vec![Event::PointerMoved(at)]);
    // Apart in time: the next clicks are no triple-click of the double-click before.
    time.set(time.get() + 1.0);
    for _ in 0..2 {
        frame(&mut ed, &mut prj, vec![click(at, true)]);
        frame(&mut ed, &mut prj, vec![click(at, false)]);
    }
    assert!(ed.text_frame.is_some());
    frame(&mut ed, &mut prj, vec![]);
    frame(&mut ed, &mut prj, vec![Event::Text("other".into())]);
    frame(&mut ed, &mut prj, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(ed.text_frame.is_none());
    assert_eq!(prj.pages[0].texts[0].text, "Motor\nM1");
}
