use super::*;
use crate::sample::demo_project;

/// Two wires as `processing_rows` gives them (harness, wire, cable, core, colour,
/// mm2, length, cut, from, strip, terminal, seal, to, strip, terminal, seal, marking).
fn rows() -> Vec<Vec<String>> {
    let r = |wire: &str, to: &str| {
        ["-WH1", wire, "", "", "BK", "0.75", "98.2", "100", "-K1:A1", "8", "E0508", "", to, "6", "E0506", "S1", wire].iter().map(|s| s.to_string()).collect()
    };
    vec![r("W1", "-X1:1"), r("W;\"2\"", "-X1:<2>")]
}

#[test]
fn komax_matches_the_reference() {
    let want = "Nr;Wire;Color;CrossSection;Length;StripLeft;TerminalLeft;SealLeft;StripRight;TerminalRight;SealRight;Marking\n\
                1;W1;BK;0.75;100;8;E0508;;6;E0506;S1;W1\n\
                2;\"W;\"\"2\"\"\";BK;0.75;100;8;E0508;;6;E0506;S1;\"W;\"\"2\"\"\"\n";
    assert_eq!(komax_rows(&rows()), want);
}

#[test]
fn rittal_matches_the_reference() {
    let want = "Nr;Wire;Color;CrossSection;Length;From;FerruleFrom;To;FerruleTo;Marking\n\
                1;W1;BK;0.75;100;-K1:A1;E0508;-X1:1;E0506;W1\n\
                2;\"W;\"\"2\"\"\";BK;0.75;100;-K1:A1;E0508;-X1:<2>;E0506;\"W;\"\"2\"\"\"\n";
    assert_eq!(rittal_rows(&rows()), want);
}

#[test]
fn schleuniger_matches_the_reference_and_escapes() {
    let wire = |nr: &str, name: &str| {
        format!("  <Wire Nr=\"{nr}\" Name=\"{name}\" Color=\"BK\" CrossSection=\"0.75\" Length=\"100\">
    <Left Strip=\"8\" Terminal=\"E0508\" Seal=\"\"/>
    <Right Strip=\"6\" Terminal=\"E0506\" Seal=\"S1\"/>
  </Wire>
")
    };
    let want = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<WireProcessingList>
{}{}</WireProcessingList>
", wire("1", "W1"), wire("2", "W;&quot;2&quot;"));
    assert_eq!(schleuniger_rows(&rows()), want);
    crate::xml::parse(&schleuniger_rows(&rows())).unwrap();
}

#[test]
fn the_formats_have_one_entry_per_wire_of_the_project() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let n = processing_rows(&prj, &an, None).unwrap().len();
    assert!(n > 0);
    assert_eq!(komax(&prj, &an, None).unwrap().lines().count(), n + 1);
    assert_eq!(rittal(&prj, &an, None).unwrap().lines().count(), n + 1);
    assert_eq!(schleuniger(&prj, &an, None).unwrap().matches("<Wire ").count(), n);
    assert_eq!(komax(&prj, &an, Some("-X9")).err().as_deref(), Some("No harness -X9"));
}
