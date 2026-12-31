use super::*;
use crate::analysis::Analysis;
use crate::sample::demo_project;

#[test]
fn steps_cover_the_routed_wires_in_order() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let all = steps(&prj, &an.ends, &an.wiring, None, Order::Device);
    assert_eq!(all.len(), an.wiring.len());
    assert!(all.iter().all(|s| s.status == Status::Open));
    for pair in all.windows(2) {
        let (a, b) = (&an.wiring[pair[0].wire], &an.wiring[pair[1].wire]);
        assert_ne!(natural_cmp(&a.from, &b.from), std::cmp::Ordering::Greater);
    }
    let thick = steps(&prj, &an.ends, &an.wiring, Some(0), Order::CrossSection);
    let cs: Vec<f32> = thick.iter().map(|s| cross_section_mm2(&an.wiring[s.wire].cross_section).unwrap_or(0.0)).collect();
    assert!(cs.windows(2).all(|w| w[0] >= w[1]), "{cs:?}");
    assert!(thick.iter().all(|s| s.ends.iter().all(|e| e.is_some())));
}

#[test]
fn marks_of_removed_wires_are_stale() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let mut gone = an.wiring[0].clone();
    gone.from = "-X99:1".into();
    set_mark(&mut prj, &gone, Some(Mark::Done), "");
    set_mark(&mut prj, &an.wiring[1], Some(Mark::Done), "");
    assert_eq!(stale(&prj, &an.wiring).len(), 1);
    assert_eq!(remove_stale(&mut prj, &an.wiring), 1);
    assert_eq!(prj.wiring_marks.len(), 1);
}

#[test]
fn next_open_skips_wired_steps_and_wraps() {
    let step = |status| Step { wire: 0, status, note: String::new(), ends: [None; 2], twins: [None, None] };
    let v = vec![step(Status::Open), step(Status::Done), step(Status::Changed), step(Status::Done)];
    assert_eq!(next_open(&v, None), Some(0));
    assert_eq!(next_open(&v, Some(0)), Some(2));
    assert_eq!(next_open(&v, Some(2)), Some(0));
    assert_eq!(next_open(&[step(Status::Done)], Some(0)), None);
    assert_eq!(next_open(&[], None), None);
}

#[test]
fn csv_lists_every_wire_with_its_state() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    set_mark(&mut prj, &an.wiring[0], Some(Mark::Problem), "a;b");
    let text = csv(&prj, &an.ends, &an.wiring, Order::Number);
    assert_eq!(text.lines().count(), an.wiring.len() + 1);
    assert!(text.lines().any(|l| l.ends_with(";problem;a b")));
    assert!(text.starts_with("Enclosure;Wire no.;From;To"));
}

#[test]
fn a_wire_at_one_end_counts_half_and_the_second_end_finishes_it() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let w = &an.wiring[0];
    set_state(&mut prj, w, State::End(Side::To), "").unwrap();
    assert_eq!(status(&prj, w), Status::OneEnd(Side::To));
    let list = csv(&prj, &an.ends, &an.wiring, Order::Device);
    assert!(list.lines().any(|l| l.ends_with(&format!(";one_end ({});", w.to))), "{list}");
    // Routed the other way round it is the same end.
    let mut turned = w.clone();
    std::mem::swap(&mut turned.from, &mut turned.to);
    assert_eq!(status(&prj, &turned), Status::OneEnd(Side::From));
    let p = progress(&prj, &an.wiring, None);
    assert_eq!((p.done, p.one_end), (0, 1));
    assert!((p.fraction() - 0.5 / p.total as f32).abs() < 1e-6);
    // The same end again changes nothing, the other one finishes the wire.
    set_state(&mut prj, w, State::End(Side::To), "").unwrap();
    assert_eq!(status(&prj, w), Status::OneEnd(Side::To));
    set_state(&mut prj, w, State::End(Side::From), "").unwrap();
    assert_eq!(status(&prj, w), Status::Done);
    // Changed in the schematic while only one end is connected.
    set_state(&mut prj, w, State::Open, "").unwrap();
    set_state(&mut prj, w, State::End(Side::From), "").unwrap();
    prj.wiring_marks[0].color = "other".into();
    assert_eq!(status(&prj, w), Status::Changed);
}

#[test]
fn a_locked_wire_refuses_every_state_until_it_is_open_again() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let w = &an.wiring[0];
    set_state(&mut prj, w, State::Locked, "waits").unwrap();
    for state in [State::Wired, State::Problem, State::End(Side::From)] {
        assert!(set_state(&mut prj, w, state, "").unwrap_err().contains("locked"));
    }
    assert_eq!((status(&prj, w), mark_of(&prj, w).unwrap().note.as_str()), (Status::Locked, "waits"));
    // It is passed over, but the cabinet is not finished.
    let steps = steps(&prj, &an.ends, &an.wiring, None, Order::Device);
    let at = steps.iter().position(|s| s.wire == 0).unwrap();
    assert_ne!(next_open(&steps, Some(at + steps.len() - 1)), Some(at));
    for other in &an.wiring[1..] {
        set_state(&mut prj, other, State::Wired, "").unwrap();
    }
    assert!(progress(&prj, &an.wiring, None).fraction() < 1.0);
    set_state(&mut prj, w, State::Open, "").unwrap();
    set_state(&mut prj, w, State::Wired, "").unwrap();
    assert_eq!(progress(&prj, &an.wiring, None).fraction(), 1.0);
}

/// A version that knows only the mark must not take a wire at one end or a locked one for wired.
#[test]
fn unfinished_wires_are_stored_as_a_problem_with_their_step() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    for (i, state) in [State::End(Side::From), State::End(Side::To), State::Locked].into_iter().enumerate() {
        set_state(&mut prj, &an.wiring[i], state, "").unwrap();
    }
    assert!(prj.wiring_marks.iter().all(|m| m.mark == Mark::Problem && !m.step.is_whole()));
    set_state(&mut prj, &an.wiring[3], State::Wired, "").unwrap();
    let json = serde_json::to_value(prj.wiring_marks.last().unwrap()).unwrap();
    assert!(json.get("step").is_none(), "as before for a wired wire: {json}");
    // A step of a later version is a problem, not wired.
    let later: WiringMark = serde_json::from_str(r#"{ "from": "-K1:A1", "to": "-X1:1", "mark": "Problem", "step": "Tested" }"#).unwrap();
    assert_eq!(later.step, WireStep::Unknown);
}

#[test]
fn a_wired_wire_is_checked_and_a_change_makes_the_verdict_void() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let w = &an.wiring[0];
    assert_eq!(check(&prj, w), Check::NotWired);
    assert!(set_check(&mut prj, w, Some(Verdict::Correct), "Anna", "2026-12-27", "").unwrap_err().contains("not wired"));
    set_state(&mut prj, w, State::Wired, "").unwrap();
    assert_eq!(check(&prj, w), Check::ToCheck);
    set_check(&mut prj, w, Some(Verdict::Correct), "Anna", "2026-12-27", "").unwrap();
    assert_eq!((check(&prj, w), progress(&prj, &an.wiring, None).checked), (Check::Correct, 1));
    // Marked as wired once more: it was wired, the verdict stays.
    set_state(&mut prj, w, State::Wired, "").unwrap();
    assert_eq!(verdict_of(&prj, w).unwrap().by, "Anna");
    // Wrong: to do again, and to be checked again once it is wired.
    set_check(&mut prj, w, Some(Verdict::Wrong), "Anna", "2026-12-27", "wrong terminal").unwrap();
    assert_eq!((status(&prj, w), check(&prj, w)), (Status::Wrong, Check::Wrong));
    assert_eq!(mark_of(&prj, w).unwrap().mark, Mark::Problem, "an older version does not take it for wired");
    let p = progress(&prj, &an.wiring, None);
    assert_eq!((p.done, p.wrong, p.checked), (0, 1, 0));
    set_state(&mut prj, w, State::Wired, "").unwrap();
    assert_eq!(check(&prj, w), Check::ToCheck);
    // Changed in the schematic after it was found correct.
    set_check(&mut prj, w, Some(Verdict::Correct), "Anna", "2026-12-27", "").unwrap();
    prj.wiring_marks[0].color = "other".into();
    assert_eq!((status(&prj, w), check(&prj, w)), (Status::Changed, Check::NotWired));
}

#[test]
fn the_check_goes_on_with_the_next_wired_wire() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let steps = steps(&prj, &an.ends, &an.wiring, None, Order::Device);
    assert_eq!(next_to_check(&prj, &an.wiring, &steps, None), None);
    for i in [1, 4] {
        set_state(&mut prj, &an.wiring[steps[i].wire], State::Wired, "").unwrap();
    }
    assert_eq!(next_to_check(&prj, &an.wiring, &steps, None), Some(1));
    assert_eq!(next_to_check(&prj, &an.wiring, &steps, Some(1)), Some(4));
    set_check(&mut prj, &an.wiring[steps[4].wire], Some(Verdict::Correct), "Anna", "", "").unwrap();
    assert_eq!(next_to_check(&prj, &an.wiring, &steps, Some(4)), Some(1));
}

/// A verdict of a later version is not taken for correct.
#[test]
fn an_unknown_verdict_is_to_be_checked() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    set_state(&mut prj, &an.wiring[0], State::Wired, "").unwrap();
    prj.wiring_marks[0].check = Some(serde_json::from_str(r#"{ "verdict": "Later", "by": "Anna" }"#).unwrap());
    assert_eq!(check(&prj, &an.wiring[0]), Check::ToCheck);
}
