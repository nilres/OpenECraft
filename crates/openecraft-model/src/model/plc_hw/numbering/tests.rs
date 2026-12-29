use super::*;

fn fill(format: &str, of: Numbered) -> String {
    let value = |f: &str| match f {
        "address" => "I10.4",
        "byte" => "10",
        "bit" => "4",
        "letter" => "B",
        _ => "",
    };
    Format::parse(format, of).unwrap().fill(&|f| value(f).to_string())
}

#[test]
fn a_format_puts_the_data_of_the_point_into_the_text() {
    assert_eq!(fill("{address}", Numbered::Terminals), "I10.4");
    assert_eq!(fill("{byte}{bit}", Numbered::Terminals), "104");
    assert_eq!(fill("{letter}{byte:3}.{bit}", Numbered::Devices), "B010.4");
    assert_eq!(fill("{address}[/{symbolic}]", Numbered::Pins), "I10.4", "an optional part without its value");
    assert_eq!(fill("[{byte}-]{bit}", Numbered::Pins), "10-4");
}

#[test]
fn a_format_that_cannot_number_is_refused() {
    for bad in ["", "X", "{byte", "{word}", "[{byte}", "{byte}]", "{byte:x}", "{letter}{byte}"] {
        assert!(Format::parse(bad, Numbered::Terminals).is_err(), "{bad}");
    }
    assert!(Format::parse("{letter}{page}", Numbered::Devices).is_err(), "nothing of the point");
    assert!(PointNumbering { name: "A".into(), ..Default::default() }.problem().is_some());
}

#[test]
fn the_counters_of_an_address_are_read_from_its_end() {
    assert_eq!(components("I10.4"), (vec!["4", "10"], "I"));
    assert_eq!(components("%QX0.7"), (vec!["7", "0"], "%QX"));
    assert_eq!(components("Local:3:I.Data.5"), (vec!["5", "3"], "Local:"));
    assert_eq!(components("IW64"), (vec!["64"], "IW"));
    assert_eq!(components(""), (vec![], ""));
}

#[test]
fn keys_are_read_as_they_are_written() {
    for e in Extent::ALL {
        assert_eq!(Extent::parse(e.key()), Some(*e));
        assert_eq!(serde_json::to_value(e).unwrap(), e.key());
    }
    assert_eq!((Numbered::parse("pins"), Beyond::parse("x")), (Some(Numbered::Pins), None));
}
