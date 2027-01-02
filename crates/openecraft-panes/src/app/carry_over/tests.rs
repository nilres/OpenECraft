use super::*;
use openecraft_core::{conndef, sample};

/// F06.7: the pane offers to carry a changed number over while other connections have the old one and one has the new.
#[test]
fn the_connections_that_still_have_a_changed_number_are_counted() {
    let session = |prj: &Project| {
        let mut s = Session::new(prj.clone(), None);
        s.wait_opened(&openecraft_api::Plugins::new(Vec::<String>::new()));
        s
    };
    let mut prj = sample::demo_project();
    let open = openecraft_core::netlist::Netlist::build(&prj, false);
    let units: Vec<Vec<(usize, u64)>> = wirenum::units(&prj, &open).iter().filter(|u| !u.wires.is_empty() && !u.fluid).take(3).map(|u| u.wires.clone()).collect();
    conndef::set_numbers(&mut prj, &units.iter().map(|w| (w.as_slice(), "Q12")).collect::<Vec<_>>(), true);
    assert_eq!(still_numbered(&session(&prj), &|_| false, "Q12", "Q15"), 0);
    conndef::set_number(&mut prj, &units[0], "Q15", true);
    assert_eq!(still_numbered(&session(&prj), &|_| false, "Q12", "Q15"), 2);
    let s = session(&prj);
    assert_eq!(command(&s, &|_| false, "Q12", "Q15"), Some((COMMAND, serde_json::json!({ "from": "Q12", "to": "Q15" }))));
    // A page that may no longer be changed keeps its numbers; with none left there is nothing to run.
    let page = |u: usize| s.prj.pages[units[u][0].0].id;
    let (first, left) = carried(&s, &|id| id == page(1), "Q12", "Q15");
    assert!(left && first.len() == usize::from(page(1) != page(2)));
    assert_eq!(command(&s, &|id| id == page(1) || id == page(2), "Q12", "Q15"), None);
    // Of two on different pages the other one is named.
    let far = wirenum::units(&prj, &open).iter().find(|u| !u.fluid && u.wires.first().is_some_and(|w| prj.pages[w.0].id != page(1)) && u.wires.iter().all(|w| prj.pages[w.0].id != page(1))).unwrap().wires.clone();
    conndef::set_number(&mut prj, &far, "Q12", true);
    let s = session(&prj);
    let (_, args) = command(&s, &|id| id == page(1) || id == page(2), "Q12", "Q15").unwrap();
    let ids: Vec<String> = far.iter().map(|w| w.1.to_string()).collect();
    assert!(ids.iter().any(|id| args["wires"] == id.as_str()), "{args}");
}

/// A number typed letter by letter is one change, from what the field showed before the first letter.
#[test]
fn a_number_typed_letter_by_letter_is_one_change() {
    let typed = |frames: &[(&str, &str, Focus)]| frames.iter().fold(Typing::default(), |t, (was, now, f)| t.frame((0, 7), was, now, *f));
    let t = typed(&[("12", "12", Focus::Elsewhere), ("12", "12", Focus::Gained), ("12", "1", Focus::Held), ("1", "15", Focus::Held), ("15", "15", Focus::Held)]);
    assert_eq!((t.from.as_str(), &t.to), ("12", &None), "not while it is typed");
    let t = t.frame((0, 7), "15", "15", Focus::Lost);
    assert_eq!((t.from.as_str(), t.to.as_deref()), ("12", Some("15")));
    // It stays until the field of another wire is drawn or this one is typed in again.
    let t = t.frame((0, 7), "15", "15", Focus::Elsewhere);
    assert_eq!(t.to.as_deref(), Some("15"));
    assert_eq!(t.clone().frame((0, 8), "3", "3", Focus::Elsewhere).to, None);
    assert_eq!(t.frame((0, 7), "15", "15", Focus::Gained).to, None);
    // The button behind the field, a number typed back, an empty one before or after.
    assert_eq!(typed(&[("12", "12", Focus::Elsewhere), ("12", "13", Focus::Elsewhere)]).to.as_deref(), Some("13"));
    for end in ["12", ""] {
        assert_eq!(typed(&[("12", "12", Focus::Gained), ("12", end, Focus::Held), (end, end, Focus::Lost)]).to, None, "{end:?}");
    }
    assert_eq!(typed(&[("", "", Focus::Gained), ("", "5", Focus::Held), ("5", "5", Focus::Lost)]).to, None);
}

/// Another project has wires of the same ids: a number changed in one is not offered in the other, and goes with its own.
#[test]
fn a_changed_number_belongs_to_its_project() {
    let changed = Typing::default().frame((1, 7), "12", "15", Focus::Elsewhere);
    assert_eq!(changed.to.as_deref(), Some("15"));
    assert_eq!(changed.clone().frame((2, 7), "15", "15", Focus::Elsewhere).to, None);
    let mut t = changed.clone();
    t.forget_project(2);
    assert_eq!(t, changed);
    t.forget_project(1);
    assert_eq!(t, Typing::default());
}
