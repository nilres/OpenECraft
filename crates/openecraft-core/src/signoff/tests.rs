use super::*;
use crate::model::checks::Level;
use crate::revision;

fn project() -> Project {
    crate::sample::demo_project()
}

fn agent() -> Maker<'static> {
    Maker { origin: Origin::Mcp, name: "MCP (test)", date: "2026-12-26", ..Maker::default() }
}

/// A person in the editor.
fn person() -> Maker<'static> {
    Maker { origin: Origin::Editor, ..Maker::default() }
}

/// What `maker` gets for the change `f` of `before`.
fn step(before: &Project, maker: &Maker, f: impl FnOnce(&mut Project)) -> Result<Project, String> {
    change(before, maker, Way::Step, f)
}

fn change(before: &Project, maker: &Maker, way: Way, f: impl FnOnce(&mut Project)) -> Result<Project, String> {
    let mut after = before.clone();
    f(&mut after);
    let mut ops: Vec<Op> = crate::engine::diff(before, &after).into_iter().map(Op::Typed).collect();
    settle(before, &mut after, &mut ops, maker, way)?;
    // What the gate wrote is in the ops of the step.
    let mut replayed = before.clone();
    replayed.apply_step(&ops).unwrap();
    assert_eq!(replayed.check_settings, after.check_settings);
    assert_eq!(replayed.inspection, after.inspection);
    assert_eq!(replayed.wiring_marks, after.wiring_marks);
    Ok(after)
}

fn released() -> Project {
    let mut prj = project();
    prj.workflow = Default::default();
    revision::create(&mut prj, "A", "2026-01-01", "Anna", "first", true);
    prj
}

#[test]
fn a_person_does_everything_and_nothing_is_recorded() {
    let prj = released();
    let done = step(&prj, &Maker { origin: Origin::Editor, ..Maker::default() }, |p| {
        revision::delete(p, p.revisions.len() - 1).unwrap();
        p.check_settings.agents = AgentPolicy::None;
        p.check_settings.set_enabled("safety", false);
        p.check_settings.accepted.push(Accepted { id: "safety.1:2:3".into(), user: "Anna".into(), ..Default::default() });
    })
    .unwrap();
    assert!(done.check_settings.agent_changes.is_empty());
}

#[test]
fn a_program_releases_nothing_and_touches_no_release() {
    let prj = released();
    let last = prj.revisions.len() - 1;
    type Edit = fn(&mut Project, usize);
    let edits: [(&str, Edit); 7] = [
        ("release", |p, _| revision::create(p, "B", "", "", "", false)),
        ("delete", |p, i| _ = revision::delete(p, i).unwrap()),
        ("edit", |p, i| revision::edit(p, i, None, Some("Bob"), None).unwrap()),
        ("pages", |p, i| Arc::make_mut(&mut p.revisions[i].pages.0).truncate(1)),
        ("approvers", |p, _| p.workflow.approvers.push("Bob".into())),
        ("index", |p, _| p.info.revision = "Z".into()),
        ("unlock", |p, _| p.pages[0].locked = false),
    ];
    for (name, f) in edits {
        assert!(step(&prj, &agent(), |p| f(p, last)).is_err(), "{name}");
    }
    // Preparing the next one works: a draft that takes the change of a released page.
    let id = prj.pages[0].id;
    let next = step(&prj, &agent(), |p| _ = revision::start_next(p, &[id], "", "").unwrap()).unwrap();
    assert_eq!(next.revisions.last().unwrap().state, State::Draft);
}

#[test]
fn starting_a_revision_where_nothing_is_released_would_release_one() {
    let mut prj = project();
    prj.revisions.clear();
    prj.pages[0].locked = true;
    let id = prj.pages[0].id;
    assert!(step(&prj, &agent(), |p| _ = revision::start_next(p, &[id], "", "").unwrap()).is_err());
}

#[test]
fn approvals_and_the_pages_under_review_stay() {
    let mut prj = project();
    prj.workflow.approvers = vec!["Anna".into()];
    revision::create(&mut prj, "R1", "", "", "", false);
    let i = prj.revisions.len() - 1;
    // Submitting prepares, deciding completes.
    let sent = step(&prj, &agent(), |p| revision::submit(p, i).unwrap()).unwrap();
    assert!(step(&sent, &agent(), |p| revision::decide(p, i, "Anna", "", true, "").unwrap()).is_err());
    assert!(step(&sent, &agent(), |p| Arc::make_mut(&mut p.revisions[i].pages.0).truncate(1)).is_err());
}

#[test]
fn a_protection_is_only_put_on() {
    let prj = project();
    let id = prj.pages[0].id;
    let on = step(&prj, &agent(), |p| _ = p.protection.objects.insert(id, Default::default())).unwrap();
    assert!(step(&on, &agent(), |p| p.protection.objects.clear()).is_err());
}

#[test]
fn safety_findings_are_accepted_by_a_person_and_others_under_the_own_name() {
    let prj = project();
    let accept = |id: &str, user: &str| Accepted { id: id.into(), user: user.into(), note: "checked".into(), ..Default::default() };
    for check in SAFETY_CHECKS {
        assert!(step(&prj, &agent(), |p| p.check_settings.accepted.push(accept(&format!("{check}.1a:2:3"), ""))).is_err(), "{check}");
    }
    let e = step(&prj, &agent(), |p| p.check_settings.accepted.push(accept("wires.1a:2:3", "Anna"))).unwrap_err();
    assert!(e.contains("own name"), "{e}");
    let done = step(&prj, &agent(), |p| p.check_settings.accepted.push(accept("wires.1a:2:3", ""))).unwrap();
    let a = done.check_settings.accepted.last().unwrap();
    assert_eq!((a.user.as_str(), a.date.as_str()), ("MCP (test)", "2026-12-26"));
    assert_eq!(done.check_settings.agent_changes.last().unwrap().setting, "accepted");
    // Applied from a copy an agent without a name worked on.
    let copy = step(&prj, &Maker { name: "", ..agent() }, |p| p.check_settings.accepted.push(accept("wires.1a:2:3", ""))).unwrap();
    let applied = step(&prj, &agent(), |p| *p = copy.clone()).unwrap();
    assert_eq!(applied.check_settings.accepted, done.check_settings.accepted);
    assert_eq!(applied.check_settings.agent_changes.iter().map(|c| (&c.name, &c.by)).collect::<Vec<_>>(), done.check_settings.agent_changes.iter().map(|c| (&c.name, &c.by)).collect::<Vec<_>>());
    // Pointed at another finding it is another acceptance.
    assert!(step(&done, &agent(), |p| p.check_settings.accepted.last_mut().unwrap().id = "safety.1a:2:3".into()).is_err());
    // Taken back it counts again: allowed.
    assert!(step(&done, &agent(), |p| p.check_settings.accepted.clear()).is_ok());
}

#[test]
fn the_inspection_report_is_filled_in_but_not_signed() {
    let mut prj = project();
    prj.inspection.results.push(TestResult { circuit: "-F1".into(), polarity: "ok".into(), tester: "Anna".into(), ..Default::default() });
    let edits: [fn(&mut Inspection); 8] = [
        |i| i.header.signed_by = "Anna".into(),
        |i| i.header.signed_on = "2026-12-26".into(),
        |i| i.header.inspector = "Anna".into(),
        |i| _ = i.header.checks.insert("labels".into(), "ok".into()),
        |i| _ = i.header.limits.insert("insulation".into(), 0.1),
        |i| i.results[0].polarity = "failed".into(),
        |i| i.results[0].tester = "Bob".into(),
        |i| i.results.clear(),
    ];
    for (n, f) in edits.into_iter().enumerate() {
        assert!(step(&prj, &agent(), |p| f(&mut p.inspection)).is_err(), "{n}");
    }
    let measured = |p: &mut Project| {
        p.inspection.results[0].insulation = "500".into();
        p.inspection.header.ze = "0.2".into();
    };
    step(&prj, &agent(), measured).unwrap();
    step(&prj, &agent(), |p| p.inspection.results[0].circuit = "-F2".into()).unwrap();
    // Signed: no change, which would take the signature away.
    prj.inspection.header.signed_by = "Anna".into();
    assert!(step(&prj, &agent(), measured).is_err());
    step(&prj, &agent(), |p| p.inspection.results[0].circuit = "-F2".into()).unwrap();
}

#[test]
fn the_setting_decides_about_check_settings() {
    let off = |check: &'static str| move |p: &mut Project| p.check_settings.set_enabled(check, false);
    let mut prj = project();
    // The default records: what, the value before, who and when.
    let done = step(&prj, &agent(), off("safety")).unwrap();
    let c = done.check_settings.agent_changes.iter().find(|c| c.setting == "check").unwrap();
    assert_eq!((c.before.as_str(), c.after.as_str(), c.by.as_str(), c.date.as_str()), ("on", "off", "MCP (test)", "2026-12-26"));
    assert!(c.name.starts_with("safety"));
    assert_eq!(changes_since_release(&done).len(), done.check_settings.agent_changes.len());

    prj.check_settings.agents = AgentPolicy::SuggestSafety;
    step(&prj, &agent(), off("wires")).unwrap();
    let edits: [fn(&mut Project); 7] = [
        |p| p.check_settings.set_enabled("safety", false),
        |p| p.check_settings.set_level("short_circuit.1a", Some(Level::Off)),
        |p| p.check_settings.active_mut().trades = vec!["fluid".into()],
        |p| p.check_settings.active_mut().change("safety", |e| e.severity = Some(Level::Info)),
        |p| p.check_settings.reopen_changed = !p.check_settings.reopen_changed,
        |p| p.electrical.standards.push("x".into()),
        |p| p.electrical.rule_sets.push(crate::model::rules::RuleSet { name: "x".into(), ..Default::default() }),
    ];
    for (n, f) in edits.into_iter().enumerate() {
        assert!(step(&prj, &agent(), f).is_err(), "{n}");
    }
    // A scheme that is not used may switch it off, using it may not.
    let made = step(&prj, &agent(), |p| {
        let mut s = CheckScheme { name: "weak".into(), ..Default::default() };
        s.change("safety", |e| e.enabled = false);
        p.check_settings.add(s);
    })
    .unwrap();
    let id = made.check_settings.schemes.iter().find(|s| s.name == "weak").unwrap().id.clone();
    assert!(step(&made, &agent(), |p| p.check_settings.scheme_id = id).is_err());

    prj.check_settings.agents = AgentPolicy::None;
    assert!(step(&prj, &agent(), off("wires")).is_err());
    assert!(step(&prj, &agent(), |p| p.check_settings.accepted.push(Accepted { id: "wires.1:2:3".into(), ..Default::default() })).is_err());
    step(&prj, &agent(), |p| p.info.name = "other".into()).unwrap();
}

#[test]
fn a_program_changes_neither_the_setting_nor_the_record() {
    let mut prj = project();
    for (from, to) in [(AgentPolicy::None, AgentPolicy::All), (AgentPolicy::All, AgentPolicy::None)] {
        prj.check_settings.agents = from;
        assert!(step(&prj, &agent(), |p| p.check_settings.agents = to).is_err());
        assert!(step(&prj, &agent(), |p| p.check_settings = CheckSettings { agents: to, ..Default::default() }).is_err());
    }
    prj.check_settings.agents = AgentPolicy::All;
    let done = step(&prj, &agent(), |p| p.check_settings.set_enabled("wires", false)).unwrap();
    let cleared = step(&done, &agent(), |p| p.check_settings.agent_changes.clear()).unwrap();
    assert_eq!(cleared.check_settings.agent_changes, done.check_settings.agent_changes);
}

#[test]
fn only_the_command_line_asks() {
    let prj = released();
    let i = prj.revisions.len() - 1;
    let run = |origin, ask: fn(&str) -> bool| step(&prj, &Maker { origin, ask: asked(ask), person: "Kim", ..agent() }, |p| _ = revision::delete(p, i).unwrap());
    assert!(run(Origin::Cli, |_| true).is_ok());
    assert!(run(Origin::Cli, |_| false).is_err());
    assert!(run(Origin::Mcp, |_| true).is_err());
    assert!(run(Origin::Plugin, |_| true).is_err());
}

#[test]
fn code_in_the_editor_is_no_person() {
    let prj = released();
    let i = prj.revisions.len() - 1;
    let maker = Maker { origin: Origin::Editor, code: Some("acme"), ..Maker::default() };
    assert!(step(&prj, &maker, |p| _ = revision::delete(p, i).unwrap()).is_err());
    let done = step(&prj, &maker, |p| p.check_settings.set_enabled("wires", false)).unwrap();
    assert_eq!(done.check_settings.agent_changes[0].by, "acme");
}

#[test]
fn a_project_without_the_setting_lets_programs_change_all() {
    let s: CheckSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(s.agents, AgentPolicy::All);
    assert!(!serde_json::to_string(&s).unwrap().contains("agents"));
    // One of a newer build is taken strictly.
    let s: CheckSettings = serde_json::from_str(r#"{"agents":"ask_first"}"#).unwrap();
    assert_eq!(s.agents, AgentPolicy::None);
}

#[test]
fn the_record_starts_anew_with_a_release() {
    let prj = project();
    let done = step(&prj, &agent(), |p| p.check_settings.set_enabled("wires", false)).unwrap();
    let mut next = done.clone();
    next.workflow = Default::default();
    revision::create(&mut next, "A", "", "", "", false);
    assert!(changes_since_release(&next).is_empty());
    let more = step(&next, &agent(), |p| p.check_settings.set_enabled("emc", false)).unwrap();
    assert_eq!(changes_since_release(&more).len(), 1);
    assert!(change_text(&changes_since_release(&more)[0].net).contains("emc"));
}

#[test]
fn a_step_without_a_guarded_part_is_told_by_its_ops() {
    let prj = released();
    let touched = |f: fn(&mut Project)| {
        let mut after = prj.clone();
        f(&mut after);
        Touched::of(&crate::engine::diff(&prj, &after).into_iter().map(Op::Typed).collect::<Vec<_>>())
    };
    assert!(touched(|p| p.pages.iter_mut().flat_map(|pg| &mut pg.symbols).next().unwrap().pos.x += 5.0).is_empty());
    assert!(touched(|p| p.pages[0].description = "x".into()).is_empty());
    assert!(touched(|p| p.cables.clear()).is_empty());
    assert!(!touched(|p| p.pages[0].locked = false).is_empty());
    assert!(!touched(|p| p.inspection.header.ze = "1".into()).is_empty());
    assert!(!touched(|p| p.protection.objects.insert(1, Default::default()).map_or((), |_| ())).is_empty());
}

#[test]
fn undo_and_redo_of_a_program_neither_remove_nor_bring_back_a_sign_off() {
    let before = project();
    let ops = |a: &Project, b: &Project| crate::engine::diff(a, b).into_iter().map(Op::Typed).collect::<Vec<_>>();
    let mut release = before.clone();
    release.workflow = Default::default();
    revision::create(&mut release, "Z", "", "", "", true);
    let mut signed = before.clone();
    signed.inspection.header.signed_by = "Anna".into();
    let mut accepted = before.clone();
    accepted.check_settings.accepted.push(Accepted { id: "safety.1:2:3".into(), ..Default::default() });
    for (name, after) in [("release", &release), ("signature", &signed), ("policy", &{ let mut p = before.clone(); p.check_settings.agents = AgentPolicy::None; p })] {
        for own in [true, false] {
            assert!(moved(after, &ops(after, &before), own).is_some(), "undo {name}");
            assert!(moved(&before, &ops(&before, after), own).is_some(), "redo {name}");
        }
    }
    // The acceptance taken back makes the finding count again; brought back it is a sign-off.
    assert!(moved(&accepted, &ops(&accepted, &before), false).is_none());
    assert!(moved(&before, &ops(&before, &accepted), false).is_some());
    let mut drawn = before.clone();
    drawn.pages[0].description = "x".into();
    assert!(moved(&drawn, &ops(&drawn, &before), false).is_none());
    // Its own protection a program may take back.
    let mut on = before.clone();
    on.protection.objects.insert(before.pages[0].id, Default::default());
    assert!(moved(&on, &ops(&on, &before), true).is_none() && moved(&on, &ops(&on, &before), false).is_some());
}

fn no_finding(_: &Project, _: &str) -> Option<Issue> {
    None
}

fn asked(confirm: fn(&str) -> bool) -> Option<Ask<'static>> {
    Some(Ask { confirm, finding: &no_finding })
}

/// A command somebody prepared with a harmless text: the person sees, and signs, what the project says.
#[test]
fn the_question_shows_the_finding_of_the_project_and_the_name_of_the_settings() {
    fn found(_: &Project, key: &str) -> Option<Issue> {
        (key == "safety.1a:2:3").then(|| Issue::plain(Severity::Error, "Stop reaches PL a, PL e is required".to_string(), Some((0, 0))))
    }
    fn told(question: &str) -> bool {
        ["Stop reaches PL a, PL e is required", "Error", "Kim"].iter().all(|w| question.contains(w)) && !question.contains("typo")
    }
    let prj = project();
    let cli = Maker { origin: Origin::Cli, person: "Kim", date: "2026-12-26", ask: Some(Ask { confirm: told, finding: &found }), ..Maker::default() };
    let accept = |id: &'static str| move |p: &mut Project| p.check_settings.accepted.push(Accepted { id: id.into(), message: "A typo in a text".into(), user: "Anna".into(), ..Default::default() });
    let done = step(&prj, &cli, accept("safety.1a:2:3")).unwrap();
    let a = done.check_settings.accepted.last().unwrap();
    assert_eq!((a.user.as_str(), a.message.as_str()), ("Kim", "Stop reaches PL a, PL e is required"));
    assert!(!a.content.is_empty());
    // Nothing the project does not say is signed, whatever the answer; also not beside something else.
    let yes = Maker { ask: Some(Ask { confirm: |_| true, finding: &found }), ..cli };
    assert!(step(&prj, &yes, accept("safety.1a:9:9")).is_err());
    let both = |p: &mut Project| {
        p.check_settings.agents = AgentPolicy::None;
        accept("safety.1a:9:9")(p);
    };
    assert!(step(&prj, &yes, both).is_err());
    // All that a step signs is named, not only the first of it.
    let all = Maker { ask: Some(Ask { confirm: |q| q.contains("set_agent_check_policy") && q.contains("PL e is required"), finding: &found }), ..cli };
    let both = |p: &mut Project| {
        p.check_settings.agents = AgentPolicy::None;
        accept("safety.1a:2:3")(p);
    };
    step(&prj, &all, both).unwrap();
    // Without a name nobody signs, whatever the answer.
    let e = step(&prj, &Maker { person: " ", ..yes }, |p| p.inspection.header.signed_by = "Anna".into()).unwrap_err();
    assert!(e.contains("project.identity"), "{e}");
    // The report is signed with the result it has.
    let done = step(&prj, &Maker { ask: asked(|q| q.contains("Kim") && q.contains("Result of the inspection report")), ..cli }, |p| p.inspection.header.signed_by = "Anna".into()).unwrap();
    assert_eq!(done.inspection.header.signed_by, "Kim");
}

#[test]
fn a_cleared_signature_is_told() {
    let mut signed = project();
    signed.inspection.header.signed_by = "Anna".into();
    let cleared = |f: fn(&mut Project)| {
        let mut after = signed.clone();
        f(&mut after);
        let ops: Vec<Op> = crate::engine::diff(&signed, &after).into_iter().map(Op::Typed).collect();
        signature_cleared(&signed, &after, &ops)
    };
    assert!(cleared(|p| _ = crate::inspection::set_header_all(p, [("ze", "0.3")]).unwrap()).unwrap().contains("Anna"));
    assert!(cleared(|p| p.inspection.header.signed_by.clear()).is_none(), "by hand");
    assert!(cleared(|p| p.pages[0].description = "x".into()).is_none());
}

#[test]
fn a_program_takes_over_no_branch_that_brings_a_sign_off() {
    let before = project();
    let mut history = History::new(&before);
    history.program.person = "Kim".into();
    let mut drawn = before.clone();
    drawn.pages[0].description = "x".into();
    let mut signed = drawn.clone();
    signed.inspection.header.signed_by = "Anna".into();
    signed.check_settings.accepted.push(Accepted { id: "safety.1:2:3".into(), user: "Anna".into(), ..Default::default() });
    let run = |after: &Project, origin, ask: Option<fn(&str) -> bool>| {
        let ops: Vec<Op> = crate::engine::diff(&before, after).into_iter().map(Op::Typed).collect();
        (settle_step(&history, &mut after.clone(), &mut ops.clone(), origin, None, ask.and_then(asked), Way::TakeOver), super::brought(&before, after, &ops))
    };
    let (taken, brought) = run(&signed, Origin::Mcp, Some(|_| true));
    assert!(taken.is_err());
    assert_eq!(brought.len(), 2, "all of them are told: {brought:?}");
    assert!(run(&signed, Origin::Cli, None).0.is_err());
    assert!(run(&signed, Origin::Cli, Some(|q| q.contains("safety.1:2:3") && q.contains("Sign the inspection report"))).0.is_ok());
    assert!(run(&signed, Origin::Editor, None).0.is_ok());
    let (taken, brought) = run(&drawn, Origin::Mcp, None);
    assert!(taken.is_ok() && brought.is_empty());
}

#[test]
fn a_lower_performance_level_goes_the_way_of_a_safety_check() {
    use crate::model::safety::{Pl, SafetyFunction};
    let function = |name: &str, required| SafetyFunction { name: name.into(), required, ..Default::default() };
    let mut prj = project();
    prj.electrical.safety = vec![function("Stop", Pl::D), function("Door", Pl::C)];
    // Both accepted by a person.
    for f in prj.electrical.safety.clone() {
        for mut i in crate::safety::problems_of(&prj, &f) {
            i.check = "safety".into();
            prj.check_settings.accepted.push(Accepted { id: i.finding_key(), message: f.name.clone(), user: "Anna".into(), ..Default::default() });
        }
    }
    let of = |p: &Project, name: &str| p.check_settings.accepted.iter().filter(|a| a.message == name).count();
    assert!(of(&prj, "Stop") > 0 && of(&prj, "Door") > 0);
    let lower: fn(&mut Project) = |p| p.electrical.safety[0].required = Pl::B;
    let remove: fn(&mut Project) = |p| _ = p.electrical.safety.remove(0);
    let rename: fn(&mut Project) = |p| p.electrical.safety[0].name = "Halt".into();
    let raise: fn(&mut Project) = |p| p.electrical.safety[0].required = Pl::E;
    let add: fn(&mut Project) = |p| p.electrical.safety.push(SafetyFunction { name: "New".into(), ..Default::default() });
    for (f, after) in [(lower, "PL b"), (remove, ""), (rename, "")] {
        let done = step(&prj, &agent(), f).unwrap();
        let c = done.check_settings.agent_changes.iter().find(|c| c.setting == "safety_function" && c.name == "Stop").unwrap();
        assert_eq!((c.before.as_str(), c.after.as_str()), ("PL d", after));
        assert_eq!((of(&done, "Stop"), of(&done, "Door")), (0, of(&prj, "Door")), "only its own acceptance lapses");
    }
    let raised = step(&prj, &agent(), raise).unwrap();
    assert_eq!(raised.check_settings.agent_changes.len(), 1);
    assert_eq!(of(&raised, "Stop"), of(&prj, "Stop"));
    for policy in [AgentPolicy::SuggestSafety, AgentPolicy::None] {
        prj.check_settings.agents = policy;
        for (n, f) in [lower, remove, rename].into_iter().enumerate() {
            assert!(step(&prj, &agent(), f).is_err(), "{policy:?} {n}");
        }
        assert!(step(&prj, &agent(), raise).is_ok() && step(&prj, &agent(), add).is_ok(), "{policy:?}");
    }
}

/// The one safeguard of the default: what a program did to a safety check stands first and stays until the release.
#[test]
fn a_weakened_safety_check_stays_listed_until_the_release() {
    let set = |check: &'static str, on: bool| move |p: &mut Project| p.check_settings.set_enabled(check, on);
    let names = |p: &Project| {
        let of = |c: &AgentChange| (check_of(&c.name).to_string(), c.after.clone(), c.safety);
        changes_since_release(p).iter().filter(|c| c.net.setting == "check").flat_map(|c| c.steps.iter().map(|c| of(c)).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    let mut prj = project();
    prj.workflow = Default::default();
    // Switched off and on again, then another check: the safety check stands first, both of its changes are there.
    let mut p = prj.clone();
    for f in [set("safety", false), set("safety", true)] {
        p = step(&p, &agent(), f).unwrap();
    }
    p = step(&p, &agent(), set("wires", false)).unwrap();
    let safety = |after: &str| ("safety".to_string(), after.to_string(), true);
    assert_eq!(names(&p), [safety("on"), safety("off"), ("wires".to_string(), "off".to_string(), false)]);
    // Saved and opened.
    let kept = Project::from_json(&p.to_json()).unwrap();
    assert_eq!(names(&kept), names(&p));
    assert_eq!(kept.check_settings.agent_changes, p.check_settings.agent_changes);
    let (folder, _) = crate::storage::join(&crate::storage::split(&p).unwrap()).unwrap();
    assert_eq!(folder.check_settings.agent_changes, p.check_settings.agent_changes);
    // Merged with a side on which a program changed something else: the records of both.
    for start in [prj.clone(), p.clone()] {
        let ours = step(&start, &agent(), set("short_circuit", false)).unwrap();
        let theirs = step(&start, &agent(), set("emc", false)).unwrap();
        let files = |p: &Project| crate::storage::split(p).unwrap();
        let (merged, conflicts) = crate::storage::merge::merge_files(&files(&start), &files(&ours), &files(&theirs));
        assert!(!conflicts.iter().any(|c| c.contains("agent_changes")), "{conflicts:?}");
        let merged = crate::storage::join(&merged).unwrap().0;
        for side in [&ours, &theirs] {
            assert!(side.check_settings.agent_changes.iter().all(|c| merged.check_settings.agent_changes.contains(c)));
        }
        assert!(changes_since_release(&merged)[0].net.safety);
    }
    // Gone with the release that a person made after seeing it, and only then.
    let mut out = p.clone();
    revision::create(&mut out, "Z", "", "", "", false);
    assert!(changes_since_release(&out).is_empty());
    assert_eq!(out.check_settings.agent_changes.len(), p.check_settings.agent_changes.len(), "the record itself stays");
    let later = step(&out, &agent(), set("safety", false)).unwrap();
    assert_eq!(names(&later), [safety("off")]);
}

/// The scheme in use may come from a standard of the project (3.6), which no check setting shows.
#[test]
fn a_check_scheme_of_a_standard_is_held_to_the_same_rules() {
    let mut prj = project();
    let strong = CheckScheme { name: "House".into(), ..Default::default() };
    prj.check_settings.scheme_id = prj.check_settings.add(strong);
    let shadow = |p: &mut Project| {
        let weak = serde_json::json!({ "name": "House", "checks": { "safety": { "enabled": false } } });
        p.standards.order = vec!["acme".into()];
        p.standards.libraries.entry("acme".into()).or_default().put("check_scheme", "House", Some(weak)).unwrap();
    };
    let done = step(&prj, &agent(), shadow).unwrap();
    assert!(!done.checks().is_enabled("safety"), "the standard's scheme is the one in use");
    let list = changes_since_release(&done);
    assert!(list.iter().any(|c| c.net.setting == "scheme_in_use" && c.net.safety && c.net.after == "House, acme"), "{list:?}");
    assert!(list.iter().any(|c| c.net.setting == "check" && c.net.name.starts_with("safety") && c.net.after == "off"), "{list:?}");
    assert!(weak(&done).iter().any(|w| w.0 == "safety" && w.1), "shown before a release");
    // The line of a scheme names it with its standard, also when it is gone again.
    let gone = step(&done, &agent(), |p| p.standards.libraries.clear()).unwrap();
    let lines: Vec<String> = changes_since_release(&gone).iter().filter(|c| c.net.setting == "scheme").map(|c| change_text(&c.net)).collect();
    assert!(lines.iter().any(|l| l.contains("House, acme")), "{lines:?}");
    // Taking the standard off the list again is told too, and undone by nobody unseen.
    let back = step(&done, &agent(), |p| p.standards.order.clear()).unwrap();
    assert!(back.checks().is_enabled("safety") && back.check_settings.agent_changes.len() > done.check_settings.agent_changes.len());
    for policy in [AgentPolicy::SuggestSafety, AgentPolicy::None] {
        prj.check_settings.agents = policy;
        assert!(step(&prj, &agent(), shadow).is_err(), "{policy:?}");
    }
}

fn weak(prj: &Project) -> Vec<(&'static str, bool, usize)> {
    let counted = weak_checks(prj);
    // What is known at once names the same checks; one whose findings all keep their level is left out once they are counted.
    let at_once = weakened_checks(prj);
    assert!(at_once.iter().all(|w| w.findings.is_none()) && counted.iter().all(|c| at_once.iter().any(|w| (w.check, w.off) == (c.check, c.off))));
    counted.into_iter().map(|w| (w.check, w.off, w.findings.unwrap())).collect()
}

/// Whoever switched it off and whenever: it is seen before every release, not only the next one.
#[test]
fn a_safety_check_off_or_lowered_is_always_shown_with_its_findings() {
    use crate::model::safety::SafetyFunction;
    let mut prj = project();
    prj.workflow = Default::default();
    prj.electrical.safety = vec![SafetyFunction { name: "Stop".into(), ..Default::default() }];
    assert!(weak(&prj).is_empty(), "nothing is off");
    // Every check of the list can be counted.
    let mut all = prj.clone();
    SAFETY_CHECKS.iter().for_each(|c| all.check_settings.set_enabled(c, false));
    assert_eq!(weak(&all).iter().map(|w| w.0).collect::<Vec<_>>(), SAFETY_CHECKS);
    assert!(weak(&all).contains(&("safety", true, crate::safety::problems(&prj).len())));
    let mut lowered = prj.clone();
    lowered.check_settings.active_mut().change("safety", |e| e.severity = Some(Level::Info));
    assert_eq!(weak(&lowered), [("safety", false, 1)]);
    lowered.check_settings.active_mut().change("safety", |e| e.severity = Some(Level::Error));
    assert!(weak(&lowered).is_empty(), "a higher level hides nothing");
    let mut trades = prj.clone();
    trades.check_settings.active_mut().trades = vec!["fluid".into()];
    assert_eq!(weak(&trades).len(), SAFETY_CHECKS.len() - 1, "the check of numbers is of every trade");

    // Off since an earlier release, by a program: the list of changes starts anew, this stays.
    let mut off = step(&prj, &agent(), |p| p.check_settings.set_enabled("safety", false)).unwrap();
    revision::create(&mut off, "Z", "", "", "", false);
    assert!(changes_since_release(&off).is_empty());
    let notice: Vec<String> = weak_checks(&off).iter().map(Weak::text).collect();
    assert!(notice[0].contains("safety") && notice[0].contains("switched off"), "{notice:?}");
    // The question at the terminal before the next release says it too.
    let outside = ["Plant".to_string()];
    let told = Maker { origin: Origin::Cli, person: "Kim", outside: &outside, ask: asked(|q| q.contains("Release revision ZZ") && q.contains("The check scheme Plant was changed outside") && q.contains("The safety check safety is switched off: 1 findings")), ..Maker::default() };
    let release = |p: &mut Project| revision::create(p, "ZZ", "", "", "", false);
    step(&off, &told, release).unwrap();
    // Switched off by the step that releases.
    step(&prj, &told, |p| {
        p.check_settings.set_enabled("safety", false);
        release(p);
    })
    .unwrap();
}

/// What programs changed is in the question too: before the step, which makes it part of the release, and by it.
#[test]
fn the_question_before_a_release_lists_what_programs_changed() {
    let mut prj = project();
    prj.workflow = Default::default();
    let off = step(&prj, &agent(), |p| p.check_settings.set_enabled("wires", false)).unwrap();
    let ask = asked(|q| q.contains("Check wires (") && q.contains("by MCP (test) 2026-12-26") && q.contains("Check emc ("));
    step(&off, &Maker { ask, ..CLI }, |p| {
        p.check_settings.set_enabled("emc", false);
        revision::create(p, "Z", "", "", "", false);
    })
    .unwrap();
}

const CLI: Maker = Maker { origin: Origin::Cli, code: None, name: "", date: "2026-12-26", person: "Kim", ask: None, outside: &[] };

/// One answer covers the whole step: the question names each part of it, and it is recorded and held to the setting.
#[test]
fn one_yes_hides_nothing_of_a_step() {
    let prj = released();
    let i = prj.revisions.len() - 1;
    let edit = |p: &mut Project| {
        revision::delete(p, i).unwrap();
        p.inspection.header.inspector = "Anna".into();
        p.check_settings.set_enabled("safety", false);
        p.check_settings.agent_changes = vec![AgentChange { setting: "check".into(), name: "wires".into(), by: "somebody".into(), ..Default::default() }];
    };
    let done = step(&prj, &Maker { ask: asked(|q| q.contains("Change or delete the released revision A") && q.contains("Enter names, answers or limits")), ..CLI }, edit).unwrap();
    let changes = &done.check_settings.agent_changes;
    assert!(changes.iter().any(|c| c.setting == "check" && c.name.starts_with("safety") && c.safety), "recorded in spite of the answer: {changes:?}");
    assert!(changes.iter().all(|c| c.by != "somebody"), "the record is not the program's to write");
    // The setting holds as well: what it forbids is in the question.
    let mut strict = prj.clone();
    strict.check_settings.agents = AgentPolicy::SuggestSafety;
    let named = |q: &str| q.contains("released revision A") && q.contains("lets programs only suggest") && q.contains("safety");
    step(&strict, &Maker { ask: asked(named), ..CLI }, edit).unwrap();
    assert!(step(&strict, &Maker { ask: asked(|_| false), ..CLI }, edit).is_err());
}

/// An approval stands for the pages seen: they do not change under it by way of the draft.
#[test]
fn an_approved_revision_takes_no_other_pages() {
    let mut prj = project();
    prj.workflow.approvers = vec!["Anna".into(), "Bob".into()];
    revision::create(&mut prj, "R1", "", "", "", false);
    let i = prj.revisions.len() - 1;
    // Nobody decided yet: a program may take it back, and submit it again.
    let sent = step(&prj, &agent(), |p| revision::submit(p, i).unwrap()).unwrap();
    step(&sent, &agent(), |p| p.revisions[i].state = State::Draft).unwrap();
    let mut approved = sent.clone();
    revision::decide(&mut approved, i, "Anna", "2026-12-26", true, "").unwrap();
    assert!(step(&approved, &agent(), |p| p.revisions[i].state = State::Draft).is_err(), "back to draft");
    let other = |p: &mut Project| Arc::make_mut(&mut p.revisions[i].pages.0).truncate(1);
    // Taken back by a person: other pages come only in a round of their own.
    let mut back = approved.clone();
    back.revisions[i].state = State::Draft;
    assert!(step(&back, &agent(), other).is_err());
    assert!(step(&back, &agent(), |p| p.revisions[i].state = State::InReview).is_err());
    let mut changed = back.clone();
    other(&mut changed);
    assert!(step(&changed, &agent(), |p| p.revisions[i].state = State::InReview).is_err());
    let again = step(&back, &agent(), |p| revision::submit(p, i).unwrap());
    if let Ok(again) = again {
        assert!(revision::decisions(&again, i).is_empty(), "the approval of the round before is void");
    }
    // The same under the name of the revision, which is deleted and made again.
    assert!(step(&approved, &agent(), |p| {
        p.revisions.remove(i);
        revision::create(p, "R1", "", "", "", false);
        other(p);
        p.revisions[i].state = State::InReview;
        p.revisions[i].round = approved.revisions[i].round;
    })
    .is_err());
}

/// A branch is made under its own settings: what comes in is held to those of the project that receives it.
#[test]
fn a_branch_is_held_to_the_settings_of_the_project() {
    use crate::model::safety::{Pl, SafetyFunction};
    let mut prj = project();
    prj.electrical.safety = vec![SafetyFunction { name: "Stop".into(), required: Pl::D, ..Default::default() }];
    let mut i = crate::safety::problems(&prj).remove(0);
    i.check = "safety".into();
    prj.check_settings.accepted.push(Accepted { id: i.finding_key(), user: "Anna".into(), ..Default::default() });
    let off = |p: &mut Project| p.check_settings.set_enabled("safety", false);
    let lower = |p: &mut Project| p.electrical.safety[0].required = Pl::B;
    for policy in [AgentPolicy::SuggestSafety, AgentPolicy::None] {
        prj.check_settings.agents = policy;
        assert!(change(&prj, &agent(), Way::TakeOver, off).is_err() && change(&prj, &agent(), Way::TakeOver, lower).is_err(), "{policy:?}");
    }
    prj.check_settings.agents = AgentPolicy::All;
    let done = change(&prj, &agent(), Way::TakeOver, lower).unwrap();
    assert!(done.check_settings.accepted.is_empty(), "the acceptance lapses as in a step");
    let done = change(&prj, &agent(), Way::TakeOver, off).unwrap();
    assert!(done.check_settings.agent_changes.iter().any(|c| c.name.starts_with("safety")));
    // What a program did in the branch comes with its record, once.
    let branch = step(&prj, &Maker { name: "MCP (branch)", ..agent() }, off).unwrap();
    let done = change(&prj, &agent(), Way::TakeOver, |p| p.check_settings = branch.check_settings.clone()).unwrap();
    assert_eq!(done.check_settings.agent_changes, branch.check_settings.agent_changes);
    // Who accepted there stays named and is told.
    let accept = |p: &mut Project| p.check_settings.accepted.push(Accepted { id: "safety.1a:2:3".into(), message: "PL".into(), user: "Bob".into(), date: "2026-12-24".into(), ..Default::default() });
    let mut after = prj.clone();
    accept(&mut after);
    let ops: Vec<Op> = crate::engine::diff(&prj, &after).into_iter().map(Op::Typed).collect();
    assert!(brought(&prj, &after, &ops)[0].contains("Bob 2026-12-24"));
    let done = change(&prj, &Maker { ask: asked(|q| q.contains("Bob 2026-12-24")), ..CLI }, Way::TakeOver, accept).unwrap();
    assert_eq!(done.check_settings.accepted.last().unwrap().user, "Bob");
}

/// Files another program wrote are read as they are; what they change of the checks is recorded.
#[test]
fn a_library_file_changed_outside_is_recorded_not_refused() {
    let mut prj = project();
    prj.check_settings.agents = AgentPolicy::None;
    let maker = Maker { origin: Origin::Import, date: "2026-12-26", ..Maker::default() };
    let done = change(&prj, &maker, Way::Files, |p| p.check_settings.set_enabled("safety", false)).unwrap();
    let c = done.check_settings.agent_changes.iter().find(|c| c.setting == "check").unwrap();
    assert_eq!((c.by.as_str(), c.safety), ("library files", true));
}

#[test]
fn each_limit_of_a_rule_set_has_its_own_record() {
    use crate::model::rules::RuleSet;
    let mut prj = project();
    let set: RuleSet = serde_json::from_value(serde_json::json!({ "name": "Plant", "active": true, "limits": { "voltage_drop": 5.0 } })).unwrap();
    prj.electrical.rule_sets = vec![set];
    let done = step(&prj, &agent(), |p| {
        p.electrical.rule_sets[0] = serde_json::from_value(serde_json::json!({ "name": "Plant", "active": true, "limits": { "voltage_drop": 8.0, "disconnect_final": 0.5 } })).unwrap();
    })
    .unwrap();
    let all: Vec<_> = done.check_settings.agent_changes.iter().map(|c| (c.name.as_str(), c.before.as_str(), c.after.as_str())).collect();
    assert_eq!(all, [("Plant, limits.disconnect_final", "", "0.5"), ("Plant, limits.voltage_drop", "5.0", "8.0")]);
}

/// The value under a name or a verdict is what that person measured.
#[test]
fn a_measured_value_somebody_answers_for_stays() {
    let mut prj = project();
    let result = |circuit: &str, tester: &str| TestResult { circuit: circuit.into(), insulation: "0.4".into(), tester: tester.into(), ..Default::default() };
    prj.inspection.results = vec![result("-F1", "Anna"), result("-F2", "")];
    let set = |i: usize, v: &'static str| move |p: &mut Project| p.inspection.results[i].insulation = v.into();
    assert!(step(&prj, &agent(), set(0, "500")).unwrap_err().contains("fills in empty ones"));
    assert!(step(&prj, &agent(), set(0, "")).is_err());
    step(&prj, &agent(), set(1, "500")).unwrap();
    step(&prj, &agent(), |p| p.inspection.results[0].loop_impedance = "0.3".into()).unwrap();
    // The same for the values of the whole installation once it has an inspector.
    prj.inspection.header.ze = "0.2".into();
    let ze = |p: &mut Project| p.inspection.header.ze = "0.1".into();
    step(&prj, &agent(), ze).unwrap();
    prj.inspection.header.inspector = "Anna".into();
    assert!(step(&prj, &agent(), ze).is_err());
}

/// An acceptance lapses by the finding it is of; one of another check with the name in its text stays.
#[test]
fn only_the_acceptances_of_the_function_lapse_and_are_told() {
    use crate::model::safety::{Pl, SafetyFunction};
    let mut prj = project();
    prj.electrical.safety = vec![SafetyFunction { name: "Stop".into(), required: Pl::D, ..Default::default() }];
    // Accepted in another language than the one of the program.
    let key = openecraft_i18n::with_lang(openecraft_i18n::Lang::De, || {
        let mut i = crate::safety::problems(&prj).remove(0);
        i.check = "safety".into();
        i.finding_key()
    });
    let accept = |id: &str| Accepted { id: id.into(), message: "Stop: motor stops".into(), user: "Anna".into(), ..Default::default() };
    prj.check_settings.accepted = vec![accept(&key), accept("wires.1a:2:3"), accept("safety.9f:2:3")];
    let done = step(&prj, &agent(), |p| p.electrical.safety[0].required = Pl::A).unwrap();
    assert_eq!(done.check_settings.accepted.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["wires.1a:2:3", "safety.9f:2:3"]);
    let c = done.check_settings.agent_changes.iter().find(|c| c.setting == "accepted").unwrap();
    assert_eq!((c.name.as_str(), c.safety, c.after.as_str()), (key.as_str(), true, ""));
}

/// Data can make a finding go as well as the settings: told, not refused, as entering it is the work of a program.
#[test]
fn data_of_the_safety_checks_is_recorded_whatever_the_setting() {
    use crate::model::safety::{Pl, SafetyFunction};
    let mut prj = project();
    prj.electrical.safety = vec![SafetyFunction { name: "Stop".into(), required: Pl::D, ..Default::default() }];
    prj.layout.enclosures.push(Enclosure { id: 77, name: "Main".into(), ..Default::default() });
    for policy in AgentPolicy::ALL {
        prj.check_settings.agents = policy;
        let done = step(&prj, &agent(), |p| {
            p.electrical.supply.ik_max = 1.5;
            let e = p.layout.enclosures.iter_mut().find(|e| e.id == 77).unwrap();
            e.ratings.icw = 50.0;
        })
        .unwrap();
        let of: Vec<_> = done.check_settings.agent_changes.iter().filter(|c| c.setting == "safety_data" && c.safety).map(|c| (c.name.as_str(), c.after.as_str())).collect();
        assert!(of.contains(&("supply.ik_max", "1.5")), "{policy:?} {of:?}");
        assert!(of.contains(&("Main.icw", "50.0")), "{policy:?} {of:?}");
    }
}

#[test]
fn a_new_safety_function_is_recorded_without_its_empty_fields() {
    let prj = project();
    let done = step(&prj, &agent(), |p| p.electrical.safety.push(SafetyFunction { name: "Stop".into(), ..Default::default() })).unwrap();
    let data: Vec<_> = done.check_settings.agent_changes.iter().filter(|c| c.setting == "safety_data").collect();
    assert!(!data.is_empty() && data.iter().all(|c| shown(&c.before) != shown(&c.after)), "{data:?}");
}

#[test]
fn the_names_of_an_approval_are_no_text_for_a_program() {
    let prj = project();
    assert!(step(&prj, &agent(), |p| _ = p.info.properties.insert("project.approved_by".into(), "Anna".into())).is_err());
    let set = |key: &'static str| move |p: &mut Project| _ = p.pages[0].values.insert(key.into(), "Anna".into());
    for key in ["page.approved_by", "page.approval_date"] {
        assert!(step(&prj, &agent(), set(key)).is_err(), "{key}");
    }
    step(&prj, &agent(), |p| p.pages[0].description = "x".into()).unwrap();
}

/// A page locked after the release goes into it when its change starts the next revision; other pages do not.
#[test]
fn the_next_revision_may_keep_a_page_locked_since() {
    let mut prj = released();
    let mut page = prj.pages[0].clone();
    (page.id, page.name) = (987_654, "Later".into());
    page.locked = true;
    prj.pages.push(page);
    step(&prj, &agent(), |p| _ = revision::start_next(p, &[987_654], "", "").unwrap()).unwrap();
    let i = revision::last_released_index(&prj).unwrap();
    let slip = |locked: bool| {
        let mut prj = prj.clone();
        prj.pages.last_mut().unwrap().locked = locked;
        step(&prj, &agent(), |p| {
            let mut page = p.pages.last().unwrap().clone();
            page.description = if locked { "other".into() } else { page.description };
            Arc::make_mut(&mut p.revisions[i].pages.0).push(page);
        })
    };
    assert!(slip(true).is_err() && slip(false).is_err());
}

#[test]
fn many_changes_of_a_setting_are_one_line_with_all_steps() {
    let mut p = project();
    for on in [false, true, false] {
        p = step(&p, &agent(), |p| p.check_settings.set_enabled("wires", on)).unwrap();
    }
    let list = changes_since_release(&p);
    let c = list.iter().find(|c| c.net.setting == "check").unwrap();
    assert_eq!((c.net.before.as_str(), c.net.after.as_str(), c.steps.len()), ("on", "off", 3));
    // A program that writes without end does not grow the project without end.
    let record = |i: u64| AgentChange { id: i, setting: "check".into(), name: "wires".into(), before: i.to_string(), after: (i + 1).to_string(), ..Default::default() };
    let mut records: Vec<_> = (1..=RECORDS as u64 + 1).map(record).collect();
    fold(&mut records);
    assert_eq!(records, [record(1), record(RECORDS as u64 + 1)]);
}

/// The approvals of a deleted revision stay in the review. One made again under its name is submitted in a round of its own
/// (`revision::submit`), which prepares and signs nothing.
#[test]
fn a_revision_named_like_a_deleted_one_is_submitted_without_its_approvals() {
    let mut prj = project();
    prj.workflow.approvers = vec!["Anna".into()];
    revision::create(&mut prj, "R1", "", "", "", false);
    let i = prj.revisions.len() - 1;
    revision::submit(&mut prj, i).unwrap();
    revision::decide(&mut prj, i, "Anna", "2026-12-26", true, "").unwrap();
    prj.revisions.remove(i);
    revision::create(&mut prj, "R1", "", "", "", false);
    let sent = step(&prj, &agent(), |p| revision::submit(p, i).unwrap()).unwrap();
    assert!(revision::decisions(&sent, i).is_empty());
    // In the round the approval was given in, it would count.
    let round = prj.review.approvals.iter().map(|a| a.round).max().unwrap();
    assert!(step(&prj, &agent(), |p| (p.revisions[i].state, p.revisions[i].round) = (State::InReview, round)).is_err());
}

/// Roadmap F19.3: a page is completed, and the watermark of the others switched off, by a person.
#[test]
fn a_program_completes_no_page_and_keeps_the_watermark() {
    use crate::revision::pages::{complete, drafts, Completion};
    let mut before = released();
    before.pages.iter_mut().for_each(|p| p.locked = false);
    before.pages[1].description = "changed".into();
    let id = before.pages[1].id;
    let with = Completion { reason: "Request 7".into(), ..Default::default() };
    let finish = |p: &mut Project| {
        complete(p, &[id], &with).unwrap();
    };
    assert!(step(&before, &agent(), finish).unwrap_err().contains("completed for a revision by a person"));
    let done = step(&before, &person(), finish).unwrap();
    assert!(drafts(&done).is_empty());
    assert!(step(&done, &agent(), |p| p.pages[1].revision_data[0].user = "Anna".into()).is_err(), "nor changes the data");
    // It may edit the page: that makes it a draft again.
    let edited = step(&done, &agent(), |p| p.pages[1].description = "again".into()).unwrap();
    assert_eq!(drafts(&edited), [id]);
    // Nor does it bring the page completed by deleting and adding it.
    let gone = step(&before, &agent(), |p| drop(p.pages.remove(1))).unwrap();
    assert!(step(&gone, &agent(), |p| p.pages.insert(1, done.pages[1].clone())).is_err());
    // The watermark: on by anybody, off by a person.
    let on = step(&before, &agent(), |p| p.revision_marking.drafts = true).unwrap();
    assert!(step(&on, &agent(), |p| p.revision_marking.drafts = false).is_err());
    assert!(step(&on, &person(), |p| p.revision_marking.drafts = false).is_ok());
}

/// Roadmap F19.3: the reason for a deleted page is given by a person, and revisions are merged by one.
#[test]
fn a_program_neither_explains_deleted_pages_nor_merges_revisions() {
    use crate::revision::{deleted, merge::merge};
    let mut before = released();
    revision::create(&mut before, "B", "", "", "", false);
    let id = before.pages.last().unwrap().id;
    before.pages.pop();
    let explain = |p: &mut Project| deleted::explain(p, &[id], "x", "", "").unwrap();
    assert!(step(&before, &agent(), explain).is_err());
    assert!(step(&before, &person(), explain).is_ok());
    let join = |p: &mut Project| drop(merge(p, "A", "B", "", "", "", "").unwrap());
    assert!(step(&before, &agent(), join).is_err());
    assert_eq!(step(&before, &person(), join).unwrap().revisions.len(), 1);
}

/// The demo with two wired wires, the first found correct by Anna; `person`: only a person checks.
fn wired(person: bool) -> (Project, Vec<crate::panel::RoutedWire>) {
    use crate::wiring::{set_check, set_state, State};
    let mut prj = project();
    let wires = crate::analysis::Analysis::build(&prj).wiring[..2].to_vec();
    wires.iter().for_each(|w| set_state(&mut prj, w, State::Wired, "").unwrap());
    set_check(&mut prj, &wires[0], Some(crate::wiring::Verdict::Correct), "Anna", "2026-01-01", "").unwrap();
    prj.check_settings.person_checks_wiring = person;
    (prj, wires)
}

#[test]
fn a_program_checks_wires_under_its_own_name() {
    use crate::wiring::{set_check, verdict_of, Verdict};
    let (prj, wires) = wired(false);
    for verdict in [Verdict::Correct, Verdict::Wrong] {
        // Whatever name and date it writes.
        let after = step(&prj, &agent(), |p| set_check(p, &wires[1], Some(verdict), "Anna", "1999-01-01", "").unwrap()).unwrap();
        let c = verdict_of(&after, &wires[1]).unwrap();
        assert_eq!((c.verdict, c.by.as_str(), c.date.as_str()), (verdict, "MCP (test)", "2026-12-26"));
        assert_eq!(verdict_of(&after, &wires[0]).unwrap().by, "Anna", "the verdict of a person stays hers");
    }
    // The verdict of a person replaced, or only given another name: that of the program.
    let after = step(&prj, &agent(), |p| set_check(p, &wires[0], Some(Verdict::Correct), "Kim", "", "").unwrap()).unwrap();
    assert_eq!(verdict_of(&after, &wires[0]).unwrap().by, "MCP (test)");
    let after = step(&prj, &person(), |p| set_check(p, &wires[1], Some(Verdict::Correct), "Kim", "2026-12-27", "").unwrap()).unwrap();
    assert_eq!(verdict_of(&after, &wires[1]).unwrap().by, "Kim", "a person in the editor");
}

#[test]
fn the_check_of_the_wiring_can_be_left_to_a_person() {
    use crate::wiring::{set_check, set_state, verdict_of, State, Verdict};
    let (prj, wires) = wired(true);
    let refused = |f: &dyn Fn(&mut Project)| step(&prj, &agent(), f).unwrap_err();
    assert!(refused(&|p| set_check(p, &wires[1], Some(Verdict::Correct), "Anna", "", "").unwrap()).contains("left to a person"));
    refused(&|p| set_check(p, &wires[1], Some(Verdict::Wrong), "Anna", "", "").unwrap());
    // Nor does it take one back or change who gave it.
    refused(&|p| set_check(p, &wires[0], None, "", "", "").unwrap());
    refused(&|p| set_state(p, &wires[0], State::Open, "").unwrap());
    refused(&|p| p.wiring_marks.clear());
    refused(&|p| p.wiring_marks[0].check.as_mut().unwrap().by = "Kim".into());
    // Wiring itself is no verdict, and a renamed device keeps the one it has.
    step(&prj, &agent(), |p| set_state(p, &wires[1], State::Problem, "").unwrap()).unwrap();
    let tag = wires[0].from.split(':').next().unwrap().to_string();
    let after = step(&prj, &agent(), |p| crate::ops::rename_device(p, &tag, "-K77")).unwrap();
    assert_eq!(after.wiring_marks[0].check.as_ref().unwrap().by, "Anna");
    let after = step(&prj, &person(), |p| set_check(p, &wires[1], Some(Verdict::Correct), "Kim", "", "").unwrap()).unwrap();
    assert_eq!(verdict_of(&after, &wires[1]).unwrap().by, "Kim");
}

#[test]
fn only_a_person_says_who_checks_the_wiring() {
    for alone in [false, true] {
        let (prj, _) = wired(alone);
        let change = |p: &mut Project| p.check_settings.person_checks_wiring = !alone;
        assert!(step(&prj, &agent(), change).is_err());
        step(&prj, &person(), change).unwrap();
    }
}

/// The finding of a value nobody could tell ends with the value, not with its record or its check.
#[test]
fn a_value_lost_in_a_rescue_copy_is_not_forgotten_by_a_program() {
    let mut prj = project();
    prj.electrical.supply.ik_min = 0.0;
    let value = crate::model::checks::UnknownValue { at: vec!["electrical".into(), "supply".into(), "ik_min".into()], place: "electrical.supply.ik_min".into(), ..Default::default() };
    prj.check_settings.unknown_values.push(value);
    assert_eq!(crate::numbers::problems(&prj).len(), 1);
    assert!(step(&prj, &agent(), |p| p.check_settings.unknown_values.clear()).unwrap_err().contains("until it is entered"));
    let entered = step(&prj, &agent(), |p| p.electrical.supply.ik_min = 900.0).unwrap();
    assert!(crate::numbers::problems(&entered).is_empty() && step(&entered, &agent(), |p| p.check_settings.unknown_values.clear()).is_ok());
    let off = step(&prj, &agent(), |p| p.check_settings.set_enabled(NUMBERS, false)).unwrap();
    assert!(off.check_settings.agent_changes.last().unwrap().safety && weak(&off).contains(&(NUMBERS, true, 1)));
}
