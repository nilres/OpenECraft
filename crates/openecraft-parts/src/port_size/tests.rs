use super::*;
use crate::{from_csv, to_csv, FnKind, FunctionTemplate, Part};

#[test]
fn sizes_fit_without_regard_to_blanks() {
    for (a, b) in [("G 3/4", "G3/4"), ("8 mm", "8"), ("Ø8", "8,0 mm"), ("G 1 1/4", "G1 1/4"), ("G1-1/4", "G 1 1/4"), ("M16x1,5", "M 16x1.5"), ("DN25", "DN 25")] {
        assert!(fits(a, b), "{a} {b}");
    }
    for (a, b) in [("g3/4", "G3/4"), ("G1/2", "G3/4"), ("8 mm", "10 mm"), ("G 1 1/4", "G11/4"), ("G1/4", "R1/4"), ("DN25", "25 mm")] {
        assert!(!fits(a, b), "{a} {b}");
    }
    assert_eq!(diameter("6,5 mm"), Some(6.5));
    assert_eq!(["G1/4", "DN25", "", "mm", "1.2.3"].map(diameter), [None; 5]);
}

#[test]
fn a_pipe_has_a_wall() {
    for size in ["20x2", "20 x 2", "Ø20x2 mm", "20 mm × 2 mm", "Ø 20X2,0"] {
        assert_eq!((pipe(size), diameter(size), designation(size).as_str()), (Some((20.0, 2.0)), Some(20.0), "Ø20x2"), "{size}");
    }
    assert_eq!(["M16x1.5", "20", "DN25", "4x2", "20x0", "x2", "20x2x1"].map(pipe), [None; 7]);
    assert_eq!(["8 mm", "12x1,5", " DN25 ", "G 1/4", "M16x1.5", ""].map(designation), ["Ø8", "Ø12x1.5", "DN25", "G 1/4", "M16x1.5", ""]);
    assert!(fits("20x2", "20 mm") && fits("20x2", "20x1.5") && !fits("16x2", "20 mm"), "a port takes the outside diameter");
}

#[test]
fn a_function_gives_the_size_of_each_of_its_points() {
    let valve = FunctionTemplate { sizes: "G1/4; G1/4;; G 1/8".into(), ..FunctionTemplate::new(FnKind::Valve, "1 2 3 12") };
    assert_eq!(["1", "2", "3", "12", "14"].map(|pin| valve.size_of(pin)), [Some("G1/4"), Some("G1/4"), None, Some("G 1/8"), None]);
    let cylinder = FunctionTemplate { sizes: "G1/8".into(), ..FunctionTemplate::new(FnKind::Cylinder, "1 2") };
    assert_eq!(["1", "2", "3"].map(|pin| cylinder.size_of(pin)), [Some("G1/8"), Some("G1/8"), None]);
    assert_eq!(FunctionTemplate::new(FnKind::Cylinder, "1 2").size_of("1"), None);
}

#[test]
fn sizes_are_exchanged_with_the_part() {
    let part = Part { number: "V1".into(), functions: vec![FunctionTemplate { sizes: "G1/4;G1/8".into(), ..FunctionTemplate::new(FnKind::Valve, "1 2") }, FunctionTemplate::new(FnKind::Coil, "A1 A2")], ..Default::default() };
    let plain = Part { number: "V2".into(), functions: vec![FunctionTemplate::new(FnKind::Valve, "1 2")], ..Default::default() };
    assert_eq!(from_csv(&to_csv(&[part.clone(), plain.clone()])).unwrap(), [part.clone(), plain.clone()]);
    assert!(!to_csv(&[plain]).contains("Function sizes"), "written only when a part has one");
    let json = serde_json::to_string(&part).unwrap();
    assert_eq!(serde_json::from_str::<Part>(&json).unwrap(), part);
    assert_eq!(json.matches("sizes").count(), 1);
}
