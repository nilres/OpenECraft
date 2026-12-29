use super::*;
use crate::Part;

fn source(value: &str, source: &str) -> PartSource {
    PartSource { value: value.into(), source: source.into(), url: "https://example.com/p".into(), retrieved: "2026-12-01".into(), ..Default::default() }
}

fn et563() -> Discrepancy {
    Discrepancy {
        field: "description".into(),
        reason: "The specs table and the NEMA badge give 5-15R; the description names 5-20R.".into(),
        sources: vec![source("NEMA 5-20R", "Leviton product page, description"), source("NEMA 5-15R", "Leviton product page, specs")],
    }
}

fn ss720() -> Vec<Discrepancy> {
    vec![
        Discrepancy {
            field: "tech_data".into(),
            reason: "The MasterSpec lists both magnetic and non-magnetic; the part keeps the value of the drawing.".into(),
            sources: vec![source("magnetic", "Pass & Seymour MasterSpec"), source("non-magnetic", "Pass & Seymour MasterSpec, other paragraph")],
        },
        Discrepancy {
            field: "mounting_data.hole_thread".into(),
            reason: "The opening is given as 1.59 in and as 1.5938 in; the part keeps 1.5938 in.".into(),
            sources: vec![source("1.59 in", "Pass & Seymour MasterSpec"), source("1.5938 in", "Pass & Seymour MasterSpec, drawing")],
        },
    ]
}

#[test]
fn a_part_without_discrepancies_stays_readable_and_writes_none() {
    let old: Part = serde_json::from_str(r#"{"number":"LEV.ET563-W","description":"Receptacle"}"#).unwrap();
    assert!(old.discrepancies.is_empty());
    let json = serde_json::to_string(&Part { number: "LEV.ET563-W".into(), description: "Receptacle".into(), ..Default::default() }).unwrap();
    assert!(!json.contains("discrepancies"), "{json}");
}

#[test]
fn et563_and_ss720_round_trip() {
    let et = Part { number: "LEV.ET563-W".into(), description: "NEMA 5-15R receptacle".into(), discrepancies: vec![et563()], ..Default::default() };
    let json = serde_json::to_string(&et).unwrap();
    assert!(json.contains(r#""field":"description""#), "{json}");
    assert_eq!(serde_json::from_str::<Part>(&json).unwrap(), et);

    let ss = Part { number: "PASA.SS720".into(), description: "Wall plate".into(), discrepancies: ss720(), ..Default::default() };
    let json = serde_json::to_string(&ss).unwrap();
    assert!(json.contains("mounting_data.hole_thread"), "{json}");
    assert_eq!(serde_json::from_str::<Part>(&json).unwrap(), ss);
}

#[test]
fn empty_optional_source_fields_are_omitted() {
    let json = serde_json::to_string(&PartSource { value: "Grey".into(), ..Default::default() }).unwrap();
    assert_eq!(json, r#"{"value":"Grey"}"#);
    let with_archive = PartSource { value: "Silver".into(), archive_url: Some("https://web.archive.org/web/2026/https://example.com".into()), ..Default::default() };
    let json = serde_json::to_string(&with_archive).unwrap();
    assert!(json.contains("archive_url"), "{json}");
    assert_eq!(serde_json::from_str::<PartSource>(&json).unwrap(), with_archive);
}

#[test]
fn part_json_keys_include_skipped_fields() {
    let keys = part_json_keys();
    for key in ["description", "tech_data", "mounting_data", "links", "licence", "discrepancies"] {
        assert!(keys.contains(key), "{key} missing in {keys:?}");
    }
    assert!(is_part_field("description"));
    assert!(is_part_field("mounting_data.hole_thread"));
    assert!(is_part_field("licence"));
    assert!(!is_part_field("not_a_field"));
    assert!(!is_part_field(""));
}

/// A field left out of the JSON while it is empty has to be filled in `part_json_keys`.
#[test]
fn every_field_of_a_part_can_have_a_discrepancy() {
    let body = include_str!("../part.rs").split("pub struct Part {").nth(1).unwrap().split("\n}").next().unwrap();
    let fields: Vec<&str> = body.lines().filter_map(|l| l.strip_prefix("    pub ")?.split(':').next()).collect();
    assert!(fields.contains(&"number") && fields.contains(&"discrepancies"), "{fields:?}");
    let missing: Vec<&str> = fields.into_iter().filter(|f| !is_part_field(f)).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn a_calendar_day_is_yyyy_mm_dd() {
    assert!(is_ymd("2026-12-01"));
    assert!(is_ymd(" 2026-02-28 "));
    assert!(!is_ymd("2026-02-31"));
    assert!(!is_ymd("2026-13-01"));
    assert!(!is_ymd("23.10.2026"));
    assert!(!is_ymd("2026-12-01T00:00:00"));
    assert!(!is_ymd(""));
}
