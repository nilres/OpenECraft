use super::*;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

fn unit(group: UnitGroup, symbol: &str) -> &'static Unit {
    group.unit(symbol).unwrap()
}

#[test]
fn every_group_has_a_base_unit_with_factor_one() {
    for &g in UnitGroup::ALL {
        let base = g.base();
        assert!(near(base.factor, 1.0) && base.offset == 0.0 || g == UnitGroup::Temperature, "{:?}", g);
        assert!(g.units().all(|u| u.group == g));
    }
}

#[test]
fn symbols_are_unique_within_a_group() {
    for &g in UnitGroup::ALL {
        let mut seen = std::collections::HashSet::new();
        for u in g.units() {
            assert!(seen.insert(u.symbol), "{} twice", u.symbol);
            assert!(u.aliases.iter().all(|a| seen.insert(a)), "alias of {} twice", u.symbol);
        }
    }
}

#[test]
fn round_trip_of_every_unit() {
    for u in UNITS {
        let back = u.from_si(u.to_si(12.5));
        assert!(near(back, 12.5), "{}", u.symbol);
    }
}

#[test]
fn power_units() {
    let g = UnitGroup::Power;
    assert!(near(parse("1,5 kW", g).unwrap(), 1500.0));
    assert!(near(parse("1500 W", g).unwrap(), 1500.0));
    assert!(near(parse("1500", g).unwrap(), 1500.0));
    assert!(near(parse("1 hp", g).unwrap(), 745.699872));
    assert!(near(convert(1.0, unit(g, "kW"), unit(g, "W")).unwrap(), 1000.0));
    assert!(near(convert(1.0, unit(g, "hp"), unit(g, "kW")).unwrap(), 0.745699872));
}

#[test]
fn temperature_offsets() {
    let g = UnitGroup::Temperature;
    assert!(near(parse("0 degC", g).unwrap(), 273.15));
    assert!(near(parse("20 °C", g).unwrap(), 293.15));
    assert!(near(convert(100.0, unit(g, "degC"), unit(g, "K")).unwrap(), 373.15));
    assert!(near(convert(32.0, unit(g, "degF"), unit(g, "degC")).unwrap(), 0.0) || convert(32.0, unit(g, "degF"), unit(g, "degC")).unwrap().abs() < 1e-9);
    assert!(near(convert(212.0, unit(g, "degF"), unit(g, "degC")).unwrap(), 100.0));
}

#[test]
fn bad_input_is_rejected() {
    let g = UnitGroup::Power;
    assert_eq!(parse("5 furlong", g), Err(UnitError::UnknownUnit("furlong".into())));
    assert_eq!(parse("5 m", g), Err(UnitError::UnknownUnit("m".into())));
    assert!(matches!(parse("kW", g), Err(UnitError::NoNumber(_))));
    assert!(matches!(parse("", g), Err(UnitError::NoNumber(_))));
    assert!(convert(1.0, unit(g, "kW"), unit(UnitGroup::Length, "m")).is_none());
}

#[test]
fn decimal_point_and_comma() {
    let g = UnitGroup::Length;
    assert!(near(parse("1,5 m", g).unwrap(), 1.5));
    assert!(near(parse("1.5 m", g).unwrap(), 1.5));
    assert!(near(parse("1.234,5 m", g).unwrap(), 1234.5));
    assert!(near(parse("1,234.5 m", g).unwrap(), 1234.5));
    assert!(near(parse("-2,5mm", g).unwrap(), -0.0025));
}

#[test]
fn grouped_thousands() {
    let g = UnitGroup::Length;
    assert!(near(parse("1.234.567 m", g).unwrap(), 1234567.0));
    assert!(near(parse("1,234,567 m", g).unwrap(), 1234567.0));
    assert!(near(parse("1.234.567,5 m", g).unwrap(), 1234567.5));
    assert!(near(parse("1,234,567.5 m", g).unwrap(), 1234567.5));
}

#[test]
fn malformed_numbers_are_rejected() {
    let g = UnitGroup::Length;
    for text in ["1.2.3", "1,2,3", "1.2.3,4", "1,2.3,4", "1.234,5,6", "1234.567.890", "1.,2.3"] {
        assert!(matches!(parse(text, g), Err(UnitError::NoNumber(_))), "{text}");
    }
}

#[test]
fn format_shows_the_unit() {
    let g = UnitGroup::Power;
    assert_eq!(format(1500.0, unit(g, "kW"), 2), "1.50 kW");
    assert_eq!(format(1500.0, unit(g, "W"), 0), "1500 W");
}

#[test]
fn aliases_and_names() {
    assert_eq!(UnitGroup::Resistance.unit("kΩ").unwrap().symbol, "kohm");
    assert_eq!(UnitGroup::Length.unit("\"").unwrap().symbol, "in");
    assert_eq!(UnitGroup::Power.base().name(), "Watt");
}
