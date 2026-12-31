use super::*;

fn list(pattern: &str) -> String {
    designations(pattern).unwrap().join(" ")
}

#[test]
fn a_range_goes_on_with_the_designations_before_it() {
    assert_eq!(list("13, 14"), "13 14");
    assert_eq!(list("1-6"), "1 2 3 4 5 6");
    assert_eq!(list("1a,1b,2a-4b"), "1a 1b 2a 2b 3a 3b 4a 4b");
    assert_eq!(list("13 14; 23-44"), "13 14 23 24 33 34 43 44");
    assert_eq!(list("X08-X11"), "X08 X09 X10 X11");
    // What does not go on is a designation as it is.
    for same in ["L1-N", "13 14 23-45", "13 14 24-44", "6-1", "1-1", "1 2 -3"] {
        assert_eq!(list(same), same);
    }
}

#[test]
fn a_pattern_without_designations_or_with_too_many_is_refused() {
    for pattern in ["", " , ;", "1-1001", "1-4294967295", "1, 2, 3-4000"] {
        assert!(designations(pattern).is_err(), "{pattern}");
    }
    assert_eq!(designations("1-1000").unwrap().len(), MAX_DESIGNATIONS);
}

#[test]
fn the_connection_points_of_the_symbol_divide_the_designations_into_functions() {
    let mut prj = Project::default();
    let made = generate(&mut prj, "-K1", "no", "13,14,23-44").unwrap();
    let pins: Vec<String> = made.iter().map(|(_, p)| p.join("/")).collect();
    assert_eq!(pins, ["13/14", "23/24", "33/34", "43/44"]);
    let stored: Vec<(u64, &str)> = prj.unplaced_functions().map(|s| (s.id, s.tag.as_str())).collect();
    assert_eq!(stored, made.iter().map(|(id, _)| (*id, "-K1")).collect::<Vec<_>>());
    assert!(prj.devices.contains_key("-K1"));
}

#[test]
fn no_connection_point_is_there_twice_and_nothing_changes_then() {
    let mut prj = Project::default();
    generate(&mut prj, "-K1", "no", "13,14").unwrap();
    let before = prj.clone();
    for (tag, sym, pattern, why) in [("-K1", "no", "14,15", "twice"), ("-K1", "no", "23,23", "twice"), ("-K1", "no", "1-5", "divided"), ("-K1", "term", "1-4", "strip"), ("K 1", "no", "1-4", ""), ("-K1", "no_such", "1-4", "")] {
        let e = generate(&mut prj, tag, sym, pattern).unwrap_err();
        assert!(e.contains(why), "{pattern}: {e}");
    }
    assert_eq!(prj, before);
    // Another device has its own.
    assert_eq!(generate(&mut prj, "-K2", "no", "13,14").unwrap().len(), 1);
}
