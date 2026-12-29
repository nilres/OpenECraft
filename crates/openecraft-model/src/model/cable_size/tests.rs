use super::*;

fn cable(kind: &str, cores: &str, section: &str, length: f32) -> Cable {
    Cable { cable_type: kind.into(), cores: cores.into(), cross_section: section.into(), length, ..Default::default() }
}

#[test]
fn the_size_says_whether_there_is_a_protective_core() {
    assert_eq!(size(&cable("", "BN BK GY GNYE", "1.5 mm²", 0.0)), "4G1.5 mm²");
    assert_eq!(size(&cable("", "1 2 3 gn-ye", "14 AWG", 0.0)), "4G14 AWG");
    assert_eq!(size(&cable("", "1 2", "0.75 mm²", 0.0)), "2x0.75 mm²");
    let mut coloured = cable("", "1 2 3", "1.5 mm²", 0.0);
    coloured.core_rows = vec![line::Core { name: "3".into(), color: "GNYE".into(), ..Default::default() }];
    assert_eq!(size(&coloured), "3G1.5 mm²");
}

#[test]
fn a_size_with_a_part_missing_is_empty() {
    assert_eq!(size(&cable("", "", "1.5 mm²", 5.0)), "");
    assert_eq!(size(&cable("", "1 2", " ", 5.0)), "");
    assert_eq!(type_and_size(&cable("LIYCY", "1 2", "", 0.0)), "LIYCY");
}

#[test]
fn a_type_that_names_the_size_is_not_given_it_again() {
    for kind in ["H07RN-F 4G1.5", "NYM-J 4x1,5", "Oilflex 4 × 1.5 mm²"] {
        assert_eq!(type_and_size(&cable(kind, "BN BK GY GNYE", "1.5 mm²", 0.0)), kind);
    }
    // Neither 14 cores nor 1.55 mm² is this size.
    assert_eq!(type_and_size(&cable("A 14G1.5", "BN BK GY GNYE", "1.5 mm²", 0.0)), "A 14G1.5 4G1.5 mm²");
    assert_eq!(type_and_size(&cable("A 4G1.55", "BN BK GY GNYE", "1.5 mm²", 0.0)), "A 4G1.55 4G1.5 mm²");
}

#[test]
fn the_length_is_in_the_unit_of_the_project() {
    let c = cable("LIYCY", "1 2", "0.75 mm²", 3.048);
    assert_eq!(with_length(&size(&c), &c, CableLengthUnit::Metre), "2x0.75 mm² 3.048 m");
    assert_eq!(with_length(&type_and_size(&c), &c, CableLengthUnit::Foot), "LIYCY 2x0.75 mm² 10 ft");
    assert_eq!(with_length("2x0.75 mm²", &cable("", "", "", 0.0), CableLengthUnit::Metre), "2x0.75 mm²");
}
