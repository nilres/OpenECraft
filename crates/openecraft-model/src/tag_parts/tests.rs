use super::*;

fn level(digits: &str, letters: &str, counter: &str, subcounter: &str) -> Level {
    Level { digits: digits.into(), letters: letters.into(), counter: counter.into(), subcounter: subcounter.into() }
}

#[test]
fn a_device_splits_into_digits_letters_counter_and_subcounter() {
    for (text, parts) in [
        ("2K15.1", level("2", "K", "15", "1")),
        ("K1", level("", "K", "1", "")),
        ("KM", level("", "KM", "", "")),
        ("12.3", level("", "", "12", "3")),
        ("Q09.2B", level("", "Q", "09", "2B")),
        ("K1.2.3", level("", "K", "1", "2.3")),
        ("X.1", level("", "X", "", "1")),
        ("", Level::default()),
    ] {
        let l = Level::parse(text);
        assert_eq!(l, parts, "{text}");
        assert_eq!(l.text(), text);
    }
}

#[test]
fn a_tag_is_put_together_again_from_its_parts() {
    let n = Notation::default();
    for tag in ["-K1", "=A1.B2+CAB1-2K15.1", "==PRD=A1++HALL1+CAB1#S1-U1-A2-K1", "+CAB1-U1.2-X1"] {
        assert_eq!(TagForm::of(tag).tag(&n), Ok(tag.to_string()));
    }
    let mut form = TagForm::of("=A1+CAB1-U1-K1");
    assert_eq!((form.structure.get(Aspect::Location), form.levels.len()), ("CAB1", 2));
    *form.structure.get_mut(Aspect::Location) = "+CAB2".into();
    form.device_mut().counter = "7".into();
    assert_eq!(form.tag(&n), Ok("=A1+CAB2-U1-K7".into()), "the sign of an identifier may be typed");
    form.levels[0] = Level::default();
    assert_eq!(form.tag(&n), Ok("=A1+CAB2-K7".into()), "a device above without parts is left out");
}

#[test]
fn parts_that_would_read_back_differently_are_refused() {
    let n = Notation::default();
    for wrong in [
        Level::default(),
        level("2", "", "5", ""),
        level("a", "K", "1", ""),
        level("", "K1", "2", ""),
        level("", "K", "x", ""),
        level("", "K", "1.2", ""),
        level("", "K", "1", "=2"),
        level("", "K-L", "1", ""),
        level("", "K ", "1", ""),
    ] {
        let form = TagForm { structure: Dt::default(), levels: vec![wrong.clone()] };
        assert!(form.tag(&n).is_err(), "{wrong:?}: {:?}", form.tag(&n));
    }
    let mut form = TagForm::of("+CAB1-K1");
    *form.structure.get_mut(Aspect::Location) = "CAB 1".into();
    assert!(form.tag(&n).is_err());
    assert!(TagForm { structure: Dt::default(), levels: Vec::new() }.tag(&n).is_err());
}
