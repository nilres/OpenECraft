use super::*;

#[test]
fn an_identifier_keeps_what_the_target_accepts() {
    let cs = Charset::iec_identifier();
    assert_eq!(cs.map("Motor_on"), "Motor_on");
    assert!(cs.accepts_name("Motor_on"));
    assert!(!cs.accepts_name("Motor on"));
}

#[test]
fn spaces_and_signs_become_single_underscores_and_marks_plain_letters() {
    let cs = Charset::iec_identifier();
    assert_eq!(cs.map("Motor  1 - Ein"), "Motor_1_Ein");
    assert_eq!(cs.map("-K1:13"), "K1_13");
    assert_eq!(cs.map("Störung Größe"), "Stoerung_Groesse");
    assert_eq!(cs.map("Señal élevée"), "Senal_elevee");
    assert_eq!(cs.map("1st"), "_1st");
}

#[test]
fn a_mark_the_target_cannot_write_plainly_is_replaced() {
    let cs = Charset::iec_identifier();
    assert_eq!(cs.map("Ω_ok"), "ok");
    let unicode = Charset { unicode: true, ..Charset::iec_identifier() };
    assert_eq!(unicode.map("Störung"), "Störung");
}

#[test]
fn a_name_too_long_is_cut() {
    let cs = Charset::iec_identifier().with_max_len(5);
    assert_eq!(cs.map("abcdefgh"), "abcde");
    // A cut never ends in an underscore of an identifier.
    assert_eq!(cs.map("abcd efg"), "abcd");
}

#[test]
fn names_stay_unique_within_the_length() {
    // Cut to six characters all three are `Pump_1`; the number counts in the length.
    let mut names = Names::new(Charset::iec_identifier().with_max_len(6));
    assert_eq!(names.name("Pump_1", "", true), "Pump_1");
    assert_eq!(names.name("Pump_12", "", true), "Pump_2");
    assert_eq!(names.name("Pump_123", "", true), "Pump_3");
    let mut long = Names::new(Charset::iec_identifier());
    long.name("Pump", "", true);
    assert_eq!(long.name("Pump", "", true), "Pump_2");
}

#[test]
fn only_kept_names_that_changed_are_listed() {
    let mut names = Names::new(Charset::iec_identifier());
    names.name("Ok_name", "", true);
    names.name("Not ok", "", true);
    names.name("from a function text", "", false);
    names.name("Ok_name", "", true);
    assert_eq!(
        names.changed(),
        [Changed { from: "Not ok".into(), to: "Not_ok".into() }, Changed { from: "Ok_name".into(), to: "Ok_name_2".into() }]
    );
}

#[test]
fn an_empty_name_takes_the_fallback() {
    let mut names = Names::new(Charset::iec_identifier());
    assert_eq!(names.name("§§", "Card_1", true), "Card_1");
    assert_eq!(names.name("", "", false), "_");
}

#[test]
fn a_charset_reads_with_defaults() {
    let cs: Charset = serde_json::from_str(r#"{"extra":"_","max_len":24}"#).unwrap();
    assert_eq!(cs, Charset { extra: "_".into(), replacement: '_', unicode: false, max_len: Some(24), no_leading_digit: false, collapse: false });
    let back: Charset = serde_json::from_str(&serde_json::to_string(&Charset::iec_identifier()).unwrap()).unwrap();
    assert_eq!(back, Charset::iec_identifier());
}

#[test]
fn windows_1252_bytes_become_their_characters() {
    assert_eq!(windows_1252(b"St\xfcck 60\xb0C \x80 \x96"), "St\u{fc}ck 60\u{b0}C \u{20ac} \u{2013}");
}

#[test]
fn windows_1252_is_written_as_it_is_read_and_names_what_it_lacks() {
    let text = "St\u{fc}ck 60\u{b0}C \u{20ac} \u{2013};\n";
    let bytes = to_windows_1252(text).unwrap();
    assert_eq!(bytes, b"St\xfcck 60\xb0C \x80 \x96;\n");
    assert_eq!(windows_1252(&bytes), text);
    assert_eq!(to_windows_1252("5 k\u{3a9}, \u{141}"), Err('\u{3a9}'));
    assert_eq!(to_windows_1252("\u{81}"), Err('\u{81}'), "a byte without a character");
}
