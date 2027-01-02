use super::*;
use crate::app::testkit::{click, frame};
use openecraft_core::collab::SectionRights;

const NONE: egui::Modifiers = egui::Modifiers::NONE;

fn change_to(to: &str, joins: bool, error: Option<&str>) -> Change {
    Change { aspect: Aspect::Function, from: "A1".into(), to: to.into(), own: to.into(), description: String::new(), new_description: String::new(), new: false, joins, error: error.map(String::from) }
}

struct Kit {
    session: Session,
    plugins: Plugins,
    st: BulkUi,
    ctx: egui::Context,
    view_only: bool,
    sections: Vec<Arc<ReadOnly>>,
    width: f32,
}

impl Kit {
    /// The demo project with the functions `pump1` and `PUMP1` on its first pages, and the section open.
    fn new() -> Kit {
        let mut prj = openecraft_core::sample::demo_project();
        (prj.pages[0].function, prj.pages[1].function) = ("pump1".into(), "PUMP1".into());
        prj.normalize();
        let mut kit = Kit { session: Session::new(prj, None), plugins: Plugins::new(Vec::<String>::new()), st: BulkUi::default(), ctx: egui::Context::default(), view_only: false, sections: Vec::new(), width: 800.0 };
        kit.click(tr("Edit several identifiers"));
        kit.frame();
        kit
    }

    fn run<R>(&mut self, go: impl FnOnce(&egui::Context, &mut dyn FnMut(&mut egui::Ui) -> Option<Step>) -> R) -> R {
        let Kit { session, plugins, st, ctx, view_only, sections, width } = self;
        go(ctx, &mut |ui| {
            ui.scope(|ui| {
                ui.set_max_width(*width);
                bulk_section(ui, session, plugins, st, *view_only, sections)
            })
            .inner
        })
    }

    fn click(&mut self, text: &str) -> Option<Step> {
        self.run(|ctx, draw| click(ctx, text, NONE, draw))
    }

    fn frame(&mut self) -> Vec<(String, egui::Rect)> {
        self.run(|ctx, draw| frame(ctx, Vec::new(), draw).1)
    }

    /// Types `find` and `with` for the functions, in the case typed.
    fn replace(&mut self, find: &str, with: &str) {
        self.st.descriptions = false;
        (self.st.aspect, self.st.find, self.st.with, self.st.match_case) = (Some(Aspect::Function), find.into(), with.into(), true);
    }

    fn changes(&self) -> &[Change] {
        self.st.preview.as_ref().unwrap().changes.as_ref().unwrap()
    }
}

#[test]
fn nothing_is_replaced_or_pasted_before_something_is_typed() {
    let mut st = BulkUi::default();
    assert_eq!(st.edit(), None);
    st.find = "A".into();
    assert!(matches!(st.edit(), Some(Edit::Replace { identifiers: true, descriptions: true, match_case: false, .. })));
    st.mode = Mode::UpperCase;
    assert_eq!(st.edit(), Some(Edit::UpperCase(None)));
    st.mode = Mode::Paste;
    assert_eq!(st.edit(), None);
    st.rows = "A1".into();
    assert_eq!(st.edit(), Some(Edit::Paste(Aspect::Function, "A1".into())));
}

#[test]
fn a_change_that_is_not_valid_or_joins_without_leave_cannot_be_made() {
    assert!(!ready(&[], false));
    assert!(ready(&[change_to("B1", false, None)], false));
    assert!(!ready(&[change_to("B1", false, None), change_to("B 1", false, Some("blank"))], true));
    assert!(!ready(&[change_to("B1", true, None)], false));
    assert!(ready(&[change_to("B1", true, None)], true));
}

#[test]
fn the_preview_is_made_once_for_a_state_of_the_project() {
    let mut kit = Kit::new();
    kit.replace("pump", "P");
    kit.frame();
    let first = kit.changes().as_ptr();
    kit.frame();
    assert_eq!(kit.changes().as_ptr(), first, "made again without a change");
    super::super::edit_copy(&mut kit.session, "test", |prj| {
        prj.structures.define(Aspect::Function, "pump2", "");
        Ok(())
    })
    .unwrap();
    kit.frame();
    assert_eq!(kit.changes().iter().map(|c| c.to.as_str()).collect::<Vec<_>>(), ["P1", "P2"]);
}

#[test]
fn the_button_gives_the_changes_shown_and_they_are_made_only_as_shown() {
    let mut kit = Kit::new();
    kit.replace("pump", "P");
    let Some(Step::Bulk(bulk)) = kit.click(tr("Change the identifiers")) else { panic!("no step") };
    let mut prj = Project::clone(&kit.session.prj);
    bulk.run(&mut prj).unwrap();
    assert_eq!(prj.pages[0].function, "P1");
    // Another identifier the same edit would change now.
    let mut later = Project::clone(&kit.session.prj);
    later.structures.define(Aspect::Function, "pump2", "");
    assert_eq!(bulk.run(&mut later).unwrap_err(), stale_list());
    assert_eq!(later.pages[0].function, "pump1");
}

#[test]
fn the_leave_to_join_ends_with_the_edit_it_was_given_for() {
    let mut kit = Kit::new();
    kit.replace("pump", "PUMP");
    assert!(kit.click(tr("Change the identifiers")).is_none(), "joins without leave");
    kit.click(tr("Join identifiers that get the same text"));
    assert!(kit.st.merge);
    assert!(matches!(kit.click(tr("Change the identifiers")), Some(Step::Bulk(Bulk { merge: true, .. }))));
    kit.st.with = "PUM".into();
    kit.frame();
    assert!(!kit.st.merge);
}

#[test]
fn a_viewer_and_a_working_section_keep_the_button_off_and_say_why() {
    let mut kit = Kit::new();
    kit.replace("pump", "P");
    kit.view_only = true;
    assert!(kit.click(tr("Change the identifiers")).is_none());
    assert!(kit.frame().iter().any(|(t, _)| t == tr("Read only")));
    kit.view_only = false;
    // A user whose section has none of the pages.
    let rights: SectionRights = serde_json::from_value(serde_json::json!({ "pages": ["Elsewhere"], "data": null, "review": true })).unwrap();
    kit.sections = vec![Arc::new(rights.read_only(&kit.session.prj))];
    kit.frame();
    let why = kit.st.preview.as_ref().unwrap().kept.clone().expect("kept by the section");
    assert!(kit.click(tr("Change the identifiers")).is_none());
    assert!(kit.frame().iter().any(|(t, _)| *t == why));
}

#[test]
fn a_narrow_pane_shows_every_control() {
    let mut kit = Kit::new();
    kit.width = 240.0;
    kit.replace("pump", "PUMP");
    kit.frame();
    let texts = kit.frame();
    for text in [tr("Paste rows"), tr("Descriptions"), tr("Join identifiers that get the same text"), tr("Change the identifiers")] {
        let (_, rect) = texts.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text} is missing"));
        assert!(rect.right() <= 260.0, "{text} ends at {}", rect.right());
    }
}
