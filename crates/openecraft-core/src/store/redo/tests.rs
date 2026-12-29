use super::*;
use crate::engine::{ClientId, Txn};
use crate::history::History;
use crate::sample::demo_project;

const ALL: &Gate = &|before, after, line| crate::signoff::gate(before, after, line, &|_, _, _| None);

/// A session with steps on `before`.
struct Made {
    before: Project,
    now: Project,
    history: History,
}

impl Made {
    fn new() -> Made {
        let mut before = demo_project();
        before.normalize();
        Made { history: History::new(&before), now: before.clone(), before }
    }

    fn step(&mut self, origin: Origin, command: &str, edit: impl FnOnce(&mut Project)) {
        let mut next = self.now.clone();
        edit(&mut next);
        let ops = engine::diff(&self.now, &next).into_iter().map(Op::Typed).collect();
        self.history.origin = origin;
        self.history.track_told(&next, ops, command).unwrap();
        self.now = next;
    }

    fn rename(&mut self, origin: Origin, page: usize, name: &str) {
        self.step(origin, "rename_page", |p| p.pages[page].name = name.into());
    }

    /// The steps made again on the files `edit` makes of the project they began with.
    fn on(&self, edit: impl FnOnce(&mut Project)) -> (Project, Project, Report, Left) {
        let mut files = self.before.clone();
        edit(&mut files);
        let (next, report, left) = redo(&files, &self.before, &self.now, 7, self.history.log().entries(), ALL);
        (files, next, report, left)
    }
}

fn reasons(report: &Report) -> Vec<(&str, &str)> {
    report.conflicts.iter().filter_map(|c| c.step.as_ref()).map(|s| (s.command.as_str(), s.reason.as_str())).collect()
}

#[test]
fn steps_that_may_go_in_are_made_as_ever() {
    let mut made = Made::new();
    made.rename(Origin::Editor, 0, "Ours");
    made.rename(Origin::Mcp, 1, "Agent");
    let (files, next, report, left) = made.on(|p| p.pages[2].locked = true);
    assert!(left.is_empty() && report.conflicts.is_empty());
    assert_eq!((next.pages[0].name.as_str(), next.pages[1].name.as_str(), next.pages[2].locked), ("Ours", "Agent", true));
    assert!(next == super::super::replay::redo(&files, &made.before, &made.now, 7).0);
}

#[test]
fn a_step_on_a_released_page_is_left_out_whole_and_the_others_go_in() {
    let mut made = Made::new();
    made.rename(Origin::Editor, 1, "Before");
    made.step(Origin::Editor, "rename_pages", |p| {
        p.pages[0].name = "Zero".into();
        p.pages[2].name = "Two".into();
    });
    made.rename(Origin::Editor, 1, "After");
    let (files, next, report, left) = made.on(|p| p.pages[0].locked = true);
    assert!(next.pages[0] == files.pages[0], "the released page stays");
    assert_eq!((next.pages[1].name.as_str(), &next.pages[2].name), ("After", &files.pages[2].name), "no half of a step");
    assert!(left.refused.is_empty() && report.conflicts.len() == 1);
    let (command, reason) = reasons(&report)[0];
    assert!(command == "rename_pages" && reason.contains(&files.pages[0].name), "{reason}");
    assert_eq!(report.conflicts[0].step.as_ref().unwrap().ops.len(), 2);
}

#[test]
fn the_step_of_a_program_is_refused_and_named() {
    let mut made = Made::new();
    made.rename(Origin::Mcp, 0, "Agent");
    made.rename(Origin::Editor, 1, "Ours");
    let (files, next, report, left) = made.on(|p| p.pages[0].locked = true);
    assert!(next.pages[0] == files.pages[0] && next.pages[1].name == "Ours");
    assert!(report.conflicts.is_empty(), "nobody is asked for it");
    assert!(left.refused.len() == 1 && left.refused[0].starts_with("rename_page "), "{:?}", left.refused);
}

#[test]
fn a_step_that_builds_on_one_left_out_is_left_out_too() {
    let mut made = Made::new();
    made.step(Origin::Editor, "rename_pages", |p| {
        p.pages[0].name = "Zero".into();
        p.pages[1].name = "One".into();
    });
    made.rename(Origin::Editor, 1, "One again");
    made.rename(Origin::Mcp, 1, "Agent");
    made.step(Origin::Editor, "describe", |p| p.pages[1].description = "Free".into());
    let (files, next, report, left) = made.on(|p| p.pages[0].locked = true);
    assert_eq!((&next.pages[1].name, next.pages[1].description.as_str()), (&files.pages[1].name, "Free"));
    let found = reasons(&report);
    assert_eq!(found.iter().map(|(c, _)| *c).collect::<Vec<_>>(), ["rename_pages", "rename_page"]);
    assert_eq!(found[1].1, "It builds on a change that was left out");
    assert_eq!(left.refused.len(), 1);
}

#[test]
fn a_step_taken_back_is_no_step() {
    let mut made = Made::new();
    made.rename(Origin::Editor, 0, "Ours");
    assert!(made.history.undo(&mut made.now).is_none());
    made.rename(Origin::Editor, 1, "Other");
    let (_, next, report, left) = made.on(|p| p.pages[0].locked = true);
    assert!(report.conflicts.is_empty() && left.is_empty());
    assert_eq!(next.pages[1].name, "Other");
}

#[test]
fn what_a_person_protected_meanwhile_stays_as_it_is() {
    let mut made = Made::new();
    let id = made.before.pages[0].id;
    made.rename(Origin::Editor, 0, "Ours");
    let (files, next, report, _) = made.on(|p| {
        p.protection.objects.insert(id, Default::default());
    });
    assert!(next.pages[0] == files.pages[0]);
    assert_eq!(reasons(&report).len(), 1);
}

#[test]
fn a_program_does_not_get_past_check_settings_a_person_set_meanwhile() {
    use crate::model::checks::AgentPolicy;
    let mut made = Made::new();
    let off = |p: &mut Project| p.check_settings.reopen_changed = !p.check_settings.reopen_changed;
    let was = made.before.check_settings.reopen_changed;
    made.step(Origin::Mcp, "set_check", off);
    let (_, next, _, left) = made.on(|_| {});
    assert!(left.is_empty() && next.check_settings.reopen_changed != was, "allowed as it was");
    let (_, next, report, left) = made.on(|p| p.check_settings.agents = AgentPolicy::None);
    assert!(next.check_settings.reopen_changed == was && report.conflicts.is_empty());
    assert_eq!(left.refused.len(), 1);
    // The person's own step goes in.
    let mut made = Made::new();
    made.step(Origin::Editor, "set_check", off);
    let (_, next, _, left) = made.on(|p| p.check_settings.agents = AgentPolicy::None);
    assert!(left.is_empty() && next.check_settings.reopen_changed != was);
}

#[test]
fn what_the_rights_do_not_allow_is_left_out() {
    let mut made = Made::new();
    made.rename(Origin::Editor, 0, "Ours");
    let mut files = made.before.clone();
    files.pages[1].description = "Theirs".into();
    let no: &Gate = &|before, after, line| crate::signoff::gate(before, after, line, &|_, _, command| (command == "rename_page" || command.is_empty()).then(|| "No right".to_string()));
    let (next, report, _) = redo(&files, &made.before, &made.now, 7, made.history.log().entries(), no);
    assert!(next.pages[0] == files.pages[0]);
    assert_eq!(reasons(&report), [("rename_page", "No right")]);
}

#[test]
fn steps_that_cannot_be_told_apart_wait_for_a_person() {
    let mut made = Made::new();
    made.rename(Origin::Editor, 0, "Ours");
    made.rename(Origin::Mcp, 1, "Agent");
    // The log does not reach back to the project the changes began with.
    let log = &made.history.log().entries()[1..];
    let mut files = made.before.clone();
    files.pages[0].locked = true;
    let (next, report, left) = redo(&files, &made.before, &made.now, 7, log, ALL);
    assert!(next.pages == files.pages && report.conflicts.len() == 1 && left.refused.is_empty());
    assert_eq!(report.conflicts[0].step.as_ref().unwrap().command, SEVERAL);
}

#[test]
fn a_step_that_unlocks_a_page_knew_of_its_release() {
    let mut p = demo_project();
    p.pages[0].locked = true;
    let mut free = p.clone();
    free.pages[0].locked = false;
    let mut line = Line::at(1, 1, "", &Txn::new(ClientId(1), Origin::Editor, "start_revision", 0, engine::diff(&p, &free).into_iter().map(Op::Typed).collect()), 0);
    line.author = "anna".into();
    let mut lines = vec![line];
    assert!(judged(&p, &mut lines, ALL).is_empty() && lines.len() == 1);
}

#[test]
fn a_guest_is_told_by_the_name_it_gave_its_step() {
    let mut made = Made::new();
    (made.history.sent, made.history.author) = ("a-1".into(), "anna".into());
    made.rename(Origin::Editor, 0, "Ours");
    let (_, _, report, left) = made.on(|p| p.pages[0].locked = true);
    assert_eq!(left.told.iter().map(|t| t.sent.as_str()).collect::<Vec<_>>(), ["a-1"]);
    assert_eq!(report.conflicts[0].step.as_ref().unwrap().author, "anna");
}

#[test]
fn what_a_person_accepted_meanwhile_does_not_cover_a_requirement_a_program_lowered() {
    use crate::model::checks::Accepted;
    use crate::model::safety::{Pl, SafetyFunction};
    let mut made = Made::new();
    made.before.electrical.safety = vec![SafetyFunction { name: "Stop".into(), required: Pl::D, ..Default::default() }];
    (made.now, made.history) = (made.before.clone(), History::new(&made.before));
    made.step(Origin::Mcp, "set_safety", |p| p.electrical.safety[0].required = Pl::A);
    let mut finding = crate::safety::problems(&made.before).remove(0);
    finding.check = "safety".into();
    let accepted = Accepted { id: finding.finding_key(), message: "Stop".into(), user: "Anna".into(), ..Default::default() };
    let (_, next, _, left) = made.on(|p| p.check_settings.accepted.push(accepted));
    assert!(left.is_empty() && next.electrical.safety[0].required == Pl::A);
    assert!(next.check_settings.accepted.is_empty(), "the acceptance was of the higher requirement");
    assert!(next.check_settings.agent_changes.iter().any(|c| c.setting == "accepted"), "and it is told");
}

#[test]
fn an_edit_brings_back_the_page_another_program_removed_and_no_other() {
    let mut made = Made::new();
    made.rename(Origin::Editor, 1, "Ours");
    let gone = made.before.pages[2].id;
    let (_, next, report, _) = made.on(|p| {
        p.pages.remove(2);
        p.pages.remove(1);
    });
    assert!(next.pages.iter().any(|pg| pg.name == "Ours") && report.conflicts.is_empty());
    assert!(!next.pages.iter().any(|pg| pg.id == gone));
}

/// A program decides the conflicts of its own steps only: with a step of a person among them, or steps that are not known,
/// a person does. Also where a step is left out and each is made again on its own.
#[test]
fn a_conflict_is_a_programs_only_where_all_steps_are() {
    for released in [false, true] {
        for (others, known, own) in [(None, true, true), (Some(Origin::Mcp), true, true), (Some(Origin::Editor), true, false), (None, false, false)] {
            let mut made = Made::new();
            made.rename(Origin::Mcp, 0, "Agent");
            made.rename(Origin::Mcp, 2, "Released");
            if let Some(origin) = others {
                made.rename(origin, 1, "Other");
            }
            let mut files = made.before.clone();
            files.pages[0].name = "Theirs".into();
            files.pages[2].locked = released;
            let entries = made.history.log().entries();
            // Without the first step the log does not reach back; the last one is a program's.
            let log = if known { entries } else { &entries[1..] };
            let (_, report, _) = redo(&files, &made.before, &made.now, 7, log, ALL);
            let values: Vec<bool> = report.conflicts.iter().filter(|c| c.step.is_none()).map(|c| c.program).collect();
            // What cannot be told apart is left out as one step, which is never a program's to decide.
            let expected = if released && !known { vec![] } else { vec![own] };
            assert_eq!(values, expected, "{released} {others:?} {known}");
            assert!(report.conflicts.iter().all(|c| c.step.is_none() || !c.program));
        }
    }
}
