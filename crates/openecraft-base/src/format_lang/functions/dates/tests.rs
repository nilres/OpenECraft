use super::*;

#[test]
fn the_calendar_round_trips_over_every_year() {
    for days in (-719_162..2_932_897).step_by(37) {
        let (y, m, d) = civil_from_days(days);
        assert_eq!(days_from_civil(y, m, d), days);
        assert!(YEARS.contains(&y) && (1..=12).contains(&m) && d >= 1);
        assert!(d <= days_in_month(y, m), "{y}-{m}-{d}");
    }
    assert_eq!(civil(1, 1, 1), Some(-719_162));
    assert_eq!(civil(9999, 12, 31), Some(2_932_896));
    assert_eq!(civil(0, 1, 1), None);
    assert_eq!(civil(10_000, 1, 1), None);
}

#[test]
fn leap_years_follow_the_gregorian_rule() {
    let leaps: Vec<i64> = [1896, 1900, 1904, 2000, 2023, 2024, 2100].into_iter().filter(|y| leap(*y)).collect();
    assert_eq!(leaps, [1896, 1904, 2000, 2024]);
    assert_eq!(days_in_month(2024, 2), 29);
    assert_eq!(days_in_month(2100, 2), 28);
}

#[test]
fn the_weekday_of_known_dates() {
    // 1 = Monday.
    for (y, m, d, want) in [(1970, 1, 1, 4), (2000, 1, 1, 6), (2024, 2, 29, 4), (2026, 12, 2, 3), (1969, 12, 28, 7), (1, 1, 1, 1), (9999, 12, 31, 5)] {
        assert_eq!(weekday(civil(y, m, d).unwrap()), want, "{y}-{m}-{d}");
    }
}

#[test]
fn months_are_added_with_the_day_kept_or_the_last_one() {
    let add = |y, m, d, n| {
        let Ok(Value::Date(days)) = add_months(civil(y, m, d).unwrap(), n) else { return None };
        Some(civil_from_days(i64::from(days)))
    };
    assert_eq!(add(2026, 1, 31, 1), Some((2026, 2, 28)));
    assert_eq!(add(2026, 1, 31, 2), Some((2026, 3, 31)));
    assert_eq!(add(2026, 1, 31, 3), Some((2026, 4, 30)));
    assert_eq!(add(2026, 12, 15, 1), Some((2027, 1, 15)));
    assert_eq!(add(2026, 1, 15, -1), Some((2025, 12, 15)));
    assert_eq!(add(2026, 1, 15, 120_000), None);
    assert_eq!(add(2026, 1, 15, i64::MIN), None);
    assert_eq!(add(2026, 1, 15, i64::MAX), None);
}

#[test]
fn a_date_pattern_reads_letters_and_quotes() {
    let day = civil(2026, 3, 9).unwrap();
    assert_eq!(format_date(day, "yyyy-MM-dd").unwrap(), "2026-03-09");
    assert_eq!(format_date(day, "y/M/d").unwrap(), "2026/3/9");
    assert_eq!(format_date(day, "yy.MM.dd").unwrap(), "26.03.09");
    assert_eq!(format_date(day, "d. 'of' M, DDD").unwrap(), "9. of 3, 068");
    assert_eq!(format_date(day, "").unwrap(), "");
    assert_eq!(format_date(day, "''").unwrap(), "'");
    assert_eq!(format_date(day, "'a''b'").unwrap(), "a'b");
    assert_eq!(format_date(day, "yyyyMMdd").unwrap(), "20260309");
    for bad in ["ddd", "MMM", "DD", "EE", "H", "'open", "x"] {
        assert!(format_date(day, bad).is_err(), "{bad}");
    }
    // Years before 1000 have four digits.
    assert_eq!(format_date(civil(5, 1, 2).unwrap(), "yyyy-MM-dd").unwrap(), "0005-01-02");
}

#[test]
fn a_text_date_has_the_form_of_the_standard() {
    assert_eq!(parse("2026-12-02"), civil(2026, 12, 2));
    assert_eq!(parse(" 2026-12-02 10:00"), civil(2026, 12, 2));
    for bad in ["", "2026-1-2", "26-12-02", "2026/12/02", "2026-12-02x", "2026-+1-02", "2026-12", "-2026-01-01", "2026-12-32", "0000-01-01"] {
        assert_eq!(parse(bad), None, "{bad}");
    }
}

/// A date function only knows the dates it is given: the sources of the functions, of the
/// values and of the evaluators never ask a clock for the time (or a time zone), so a result
/// is the same on every computer and stays cached.
#[test]
fn no_date_function_reads_the_clock() {
    let sources = [
        include_str!("../dates.rs"),
        include_str!("../text.rs"),
        include_str!("../math.rs"),
        include_str!("../units.rs"),
        include_str!("../../functions.rs"),
        include_str!("../../eval.rs"),
        include_str!("../../compile.rs"),
        include_str!("../../value.rs"),
    ];
    for source in sources {
        for forbidden in ["SystemTime", "Instant", "std::time", "UNIX_EPOCH", "chrono", "::now(", "js_sys", "Date::new", "libc::time"] {
            assert!(!source.contains(forbidden), "a format function uses {forbidden}");
        }
    }
}

#[test]
fn a_date_function_gives_the_same_on_every_call() {
    for source in ["date(2026, 12, 2)", "add_months(date(2026, 1, 31), 1)", "days_between(date(2026, 1, 1), date(2027, 1, 1))"] {
        let run = || {
            let options = crate::format_lang::Options::default();
            crate::format_lang::compile(&crate::format_lang::parse(source).unwrap(), &options).run(&mut Fixed, options.budget)
        };
        assert_eq!(run(), run(), "{source}");
    }
}

struct Fixed;

impl crate::format_lang::Resolve for Fixed {
    fn path(&mut self, _: &[crate::format_lang::Step]) -> Result<Value, crate::format_lang::ResolveError> {
        Err(crate::format_lang::ResolveError::Unknown)
    }
}
