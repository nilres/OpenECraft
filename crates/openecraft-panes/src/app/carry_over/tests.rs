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
    assert_eq!(still_numbered(&session(&prj), "Q12", "Q15"), 0);
    conndef::set_number(&mut prj, &units[0], "Q15", true);
    assert_eq!(still_numbered(&session(&prj), "Q12", "Q15"), 2);
}

/// A number typed letter by letter is one change, from what the field showed before the first letter.
#[test]
fn a_number_typed_letter_by_letter_is_one_change() {
    let typed = |frames: &[(&str, &str, Focus)]| frames.iter().fold(Typing::default(), |t, (was, now, f)| t.frame(7, was, now, *f));
    let t = typed(&[("12", "12", Focus::Elsewhere), ("12", "12", Focus::Gained), ("12", "1", Focus::Held), ("1", "15", Focus::Held), ("15", "15", Focus::Held)]);
    assert_eq!((t.from.as_str(), &t.to), ("12", &None), "not while it is typed");
    let t = t.frame(7, "15", "15", Focus::Lost);
    assert_eq!((t.from.as_str(), t.to.as_deref()), ("12", Some("15")));
    // It stays until the field of another wire is drawn or this one is typed in again.
    let t = t.frame(7, "15", "15", Focus::Elsewhere);
    assert_eq!(t.to.as_deref(), Some("15"));
    assert_eq!(t.clone().frame(8, "3", "3", Focus::Elsewhere).to, None);
    assert_eq!(t.frame(7, "15", "15", Focus::Gained).to, None);
    // The button behind the field, a number typed back, an empty one before or after.
    assert_eq!(typed(&[("12", "12", Focus::Elsewhere), ("12", "13", Focus::Elsewhere)]).to.as_deref(), Some("13"));
    for end in ["12", ""] {
        assert_eq!(typed(&[("12", "12", Focus::Gained), ("12", end, Focus::Held), (end, end, Focus::Lost)]).to, None, "{end:?}");
    }
    assert_eq!(typed(&[("", "", Focus::Gained), ("", "5", Focus::Held), ("5", "5", Focus::Lost)]).to, None);
}
