use super::*;

#[test]
fn only_a_value_other_than_empty_or_zero_skips_the_time_limits() {
    assert!(!skipped_by(None));
    assert!(!skipped_by(Some(OsStr::new(""))));
    assert!(!skipped_by(Some(OsStr::new("0"))));
    assert!(skipped_by(Some(OsStr::new("1"))));
    assert!(skipped_by(Some(OsStr::new("true"))));
}

#[test]
fn a_skipped_limit_still_stops_a_hang() {
    let short = Duration::from_millis(200);
    assert_eq!(limit_in(short, false), short);
    assert_eq!(limit_in(short, true), HANG);
    assert_eq!(limit_in(Duration::from_secs(120), true), Duration::from_secs(120));
}
