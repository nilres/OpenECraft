use super::*;
// uses of the module
use crate::session::Session;
use openecraft_panes::app::keep_refusal;
use openecraft_core::project_templates::{TemplateFormula, TemplateParameter};

#[test]
fn the_pane_asks_to_save_only_when_the_button_is_used() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut save = true;
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 900.))), ..Default::default() }, |ui| {
        save = template_pane(&mut session, ui);
    })
    .drop_without_applying_deltas();
    assert!(!save);
}

fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

fn last_command(session: &Session) -> String {
    session.history.log().entries().last().unwrap().txn.command.clone()
}

/// The demo with two parameters and two formulas.
fn parametric() -> Session {
    let mut prj = openecraft_core::sample::demo_project();
    prj.template.parameters = ["POWER_KW", "CURRENT"].map(|name| TemplateParameter { name: name.into(), ..Default::default() }).to_vec();
    prj.template.formulas = ["SIZE", "FUSE"].map(|name| TemplateFormula { name: name.into(), formula: "1".into(), ..Default::default() }).to_vec();
    Session::new(prj, None)
}

fn draft(session: &Session) -> Draft {
    Draft { template: session.prj.template.clone(), conditions: session.prj.pages.iter().map(|p| p.condition.clone()).collect() }
}

/// Runs `f`, checks that it wrote one undo step named `name` that takes the project back exactly, and redoes it.
fn one_step<R>(session: &mut Session, name: &str, f: impl FnOnce(&mut Session) -> R) -> R {
    let before = project(session);
    let rev = session.history.rev;
    let r = f(session);
    let after = project(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(last_command(session), name);
    session.undo();
    assert_eq!(project(session), before);
    session.redo();
    assert_eq!(project(session), after);
    r
}

fn draw(session: &mut Session) -> bool {
    let ctx = egui::Context::default();
    let mut save = false;
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 900.))), ..Default::default() }, |ui| {
        save = template_pane(session, ui);
    })
    .drop_without_applying_deltas();
    save
}

#[test]
fn drawing_the_pane_twice_writes_nothing() {
    let mut session = parametric();
    let (rev, writes, before) = (session.history.rev, session.prj.writes(), project(&session));
    assert!(!draw(&mut session));
    assert!(!draw(&mut session));
    assert_eq!((session.history.rev, session.prj.writes(), session.has_open_ops()), (rev, writes, false));
    assert_eq!(project(&session), before);
}

#[test]
fn adding_and_removing_rows_are_one_named_step_each() {
    let mut session = parametric();
    one_step(&mut session, "add_template_parameter", |s| template_step(s, Step::AddParameter)).unwrap();
    assert_eq!(session.prj.template.parameters.len(), 3);
    assert_eq!(session.prj.template.parameters[2].name, "PARAMETER3");
    one_step(&mut session, "add_template_formula", |s| template_step(s, Step::AddFormula)).unwrap();
    assert_eq!(session.prj.template.formulas[2].name, "VALUE3");
    one_step(&mut session, "delete_template_parameter", |s| template_step(s, Step::DeleteParameter(1, "CURRENT".into()))).unwrap();
    assert!(session.prj.template.parameters.iter().all(|p| p.name != "CURRENT"));
    one_step(&mut session, "delete_template_formula", |s| template_step(s, Step::DeleteFormula(0, "SIZE".into()))).unwrap();
    assert!(session.prj.template.formulas.iter().all(|f| f.name != "SIZE"));
}

#[test]
fn removing_a_row_that_changed_is_refused_and_changes_nothing() {
    let mut session = parametric();
    let (before, rev) = (project(&session), session.history.rev);
    for step in [
        Step::DeleteParameter(0, "CURRENT".into()),
        Step::DeleteParameter(7, "POWER_KW".into()),
        Step::DeleteFormula(1, "SIZE".into()),
        Step::DeleteFormula(9, "FUSE".into()),
    ] {
        assert!(template_step(&mut session, step).is_err());
    }
    assert_eq!((project(&session), session.history.rev), (before, rev));
    assert!(!session.has_open_ops());
}

#[test]
fn typing_is_one_step_when_the_typing_ends_and_sets_the_page_conditions() {
    let mut session = parametric();
    let before = project(&session);
    let rev = session.history.rev;
    for text in ["Mo", "Motor"] {
        let mut d = draft(&session);
        d.template.name = text.into();
        d.template.parameters[0].label = text.into();
        d.conditions[0] = format!("REPORTS={text}");
        open_template(&mut session, d).unwrap();
    }
    assert_eq!(session.history.rev, rev, "still open");
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    let after = project(&session);
    assert_eq!((after.template.name.as_str(), after.template.parameters[0].label.as_str(), after.pages[0].condition.as_str()), ("Motor", "Motor", "REPORTS=Motor"));
    session.undo();
    assert_eq!(project(&session), before);
    session.redo();
    assert_eq!(project(&session), after);
}

#[test]
fn typing_that_changes_nothing_writes_nothing() {
    let mut session = parametric();
    let writes = session.prj.writes();
    let same = draft(&session);
    open_template(&mut session, same).unwrap();
    assert_eq!(session.prj.writes(), writes);
    assert!(!session.has_open_ops());
}

#[test]
fn a_click_commits_the_typing_before_it_as_a_step_of_its_own() {
    let mut session = parametric();
    let rev = session.history.rev;
    let mut d = draft(&session);
    d.template.description = "typed".into();
    open_template(&mut session, d).unwrap();
    template_step(&mut session, Step::AddFormula).unwrap();
    assert_eq!(session.history.rev, rev + 2);
    session.undo();
    assert_eq!(session.prj.template.description, "typed");
}

#[test]
fn a_refusal_stays_on_top_of_the_pane_through_idle_frames_until_the_user_acts() {
    let mut session = parametric();
    let ctx = egui::Context::default();
    let shown = |ctx: &egui::Context| ctx.data(|d| d.get_temp::<String>(egui::Id::unique(ERROR_KEY)));
    let refusal = template_step(&mut session, Step::DeleteParameter(0, "CURRENT".into())).unwrap_err();
    keep_refusal(&ctx, ERROR_KEY, Some(refusal.clone()), true);
    for n in 0..3 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 900.))), time: Some(f64::from(n) * 0.1), ..Default::default() }, |ui| {
            template_pane(&mut session, ui);
        })
        .drop_without_applying_deltas();
        assert_eq!(shown(&ctx), Some(refusal.clone()), "frame {n}");
    }
    keep_refusal(&ctx, ERROR_KEY, None, true);
    assert_eq!(shown(&ctx), None);
}

#[test]
fn typing_in_the_template_sets_the_template_field_and_not_the_pages() {
    let mut session = parametric();
    let mut d = draft(&session);
    d.template.name = "Only the name".into();
    open_template(&mut session, d).unwrap();
    session.commit(true);
    let entry = session.history.log().entries().last().unwrap();
    assert!(entry.txn.ops.iter().all(|op| matches!(op, openecraft_core::engine::Op::Typed(openecraft_core::engine::TypedOp::SetField { .. }))));
    assert_eq!(entry.txn.ops.len(), 1);
}
