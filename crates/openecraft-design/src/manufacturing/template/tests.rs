use super::*;

fn read(text: &str) -> Template {
    Template::parse(text).unwrap()
}

#[test]
fn numbers_are_written_as_the_control_reads_them() {
    let of = |settings: &str, v: f32| {
        let t = read(&format!("{settings}\n[header]"));
        (t.number(v), t.coordinate(v))
    };
    let same = |s: &str| (s.to_string(), s.to_string());
    assert_eq!((of("", 10.0), of("", 2.5), of("", -0.0001)), (same("10"), same("2.5"), same("0")));
    assert_eq!((of("whole_point = yes", 10.0), of("whole_point = yes", 2.5)), (same("10."), same("2.5")));
    assert_eq!((of("decimals = 0", 10.0), of("decimals = 0", 100.4)), (same("10"), same("100")));
    assert_eq!(of("decimals = 2\ntrailing_zeros = yes", 10.0), same("10.00"));
    // Only coordinates get a sign.
    assert_eq!(of("plus_sign = yes", 10.0), ("10".into(), "+10".into()));
    assert_eq!(of("plus_sign = yes", -10.0), ("-10".into(), "-10".into()));
}

#[test]
fn a_wrong_template_names_its_line() {
    for (text, line, what) in [
        ("[drill]\nX{x} Y{q}", "line 2", "\"q\""),
        ("[header]\nX{x}", "line 2", "\"x\""),
        ("[drill]\nX{x", "line 2", "brace"),
        ("\n[dril]", "line 2", "[dril]"),
        ("[drill]\n[drill]", "line 2", "twice"),
        ("decimals = 9", "line 1", "decimals"),
        ("extension = ../x", "line 1", "extension"),
        ("speed = 9", "line 1", "speed"),
        ("G0 Z50", "line 1", "setting"),
    ] {
        let e = Template::parse(text).unwrap_err();
        assert!(e.contains(line) && e.contains(what), "{text}: {e}");
    }
    assert!(Template::parse("decimals = 2").is_err());
    read(EXAMPLE);
}

#[test]
fn lines_are_numbered_and_ended_as_the_settings_say() {
    let m = Machine { dialect: Dialect::Template, template: "line_numbers = 10\nline_end = crlf\n[header]\n%\nA {{{SHEET}}} {enclosure}\n\nB\n\n[footer]\nM30\n%\n".into(), ..Default::default() };
    let plan = Plan { enclosure: "+C1".into(), face: crate::panel::Face::Plate, leaf: None, sheet: "plate".into(), program: "C1_plate".into(), machine: String::new(), width: 100.0, height: 50.0, thickness: 2.0, ops: Vec::new(), travel: 0.0, milled: 0.0, tool_changes: 0, time: 0.0, problems: Vec::new(), assumed: Vec::new(), left_out: Vec::new(), other_size: Vec::new() };
    assert_eq!(program(&plan, &m), "%\r\nN10 A {PLATE} +C1\r\n\r\nN20 B\r\nN30 M30\r\n%\r\n");
}
