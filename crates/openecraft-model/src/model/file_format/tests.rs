use super::*;

#[test]
fn counted_formats_order_before_every_dated_one() {
    let dated = FileFormat::dated(2026, 12, 18);
    assert!(FileFormat::counted(0) < FileFormat::counted(11));
    assert!(FileFormat::counted(11) < dated);
    assert!(FileFormat::dated(1000, 1, 1) > FileFormat::counted(11));
    assert!(dated < FileFormat::dated(2026, 12, 19) && dated < FileFormat::dated(2027, 1, 1));
    assert!(dated > 11 && FileFormat::counted(8) < 11 && FileFormat::counted(11) == 11);
    assert_eq!(FileFormat::from(11), FileFormat::counted(11));
}

#[test]
fn a_dated_format_is_shown_as_its_date() {
    assert_eq!(FileFormat::dated(2026, 12, 18).to_string(), "2026.12.18");
    assert_eq!(FileFormat::dated(2027, 1, 5).to_string(), "2027.01.05");
    assert_eq!(FileFormat::counted(11).to_string(), "11");
    assert_eq!(FileFormat::dated(2026, 12, 18).number(), 20261218);
    assert_eq!(FileFormat::dated(2026, 12, 18).date(), Some((2026, 12, 18)));
    assert_eq!(FileFormat::counted(11).date(), None);
}

#[test]
fn parses_counted_and_dated_formats() {
    assert_eq!("11".parse(), Ok(FileFormat::counted(11)));
    assert_eq!("2026.12.18".parse(), Ok(FileFormat::dated(2026, 12, 18)));
    assert_eq!(" 20261218 ".parse(), Ok(FileFormat::dated(2026, 12, 18)));
    for wrong in ["", "next", "2026.13.01", "2026.12.32", "2026.1.5", "26.12.18", "-1", "20261318", "1.5"] {
        assert!(wrong.parse::<FileFormat>().is_err(), "{wrong}");
    }
}

#[test]
fn reads_a_number_or_a_text_and_writes_the_number() {
    let read = |json: &str| serde_json::from_str::<FileFormat>(json);
    assert_eq!(read("11").unwrap(), FileFormat::counted(11));
    assert_eq!(read("20261218").unwrap(), FileFormat::dated(2026, 12, 18));
    assert_eq!(read("\"2026.12.18\"").unwrap(), FileFormat::dated(2026, 12, 18));
    assert!(read("\"soon\"").is_err());
    assert_eq!(serde_json::to_string(&FileFormat::dated(2026, 12, 18)).unwrap(), "20261218");
    assert_eq!(serde_json::to_string(&FileFormat::counted(8)).unwrap(), "8");
    assert_eq!(of_value(&serde_json::json!("2026.12.18")), Some(FileFormat::dated(2026, 12, 18)));
    assert_eq!(of_value(&serde_json::json!(10)), Some(FileFormat::counted(10)));
    assert_eq!(of_value(&serde_json::json!(u64::MAX)), Some(FileFormat::from(u32::MAX)));
    assert_eq!(of_value(&serde_json::json!("soon")), None);
    assert_eq!(FileFormat::dated(2026, 12, 18).shown(), serde_json::json!("2026.12.18"));
    assert_eq!(FileFormat::counted(11).shown(), serde_json::json!(11));
}

/// A dated format on disk is a number far above 11, so the builds of the counted formats
/// refuse it as newer (they read the `format` of a file with `as_u64`).
#[test]
fn builds_of_the_counted_formats_read_a_dated_one_as_newer() {
    let text = serde_json::to_string(&serde_json::json!({ "format": FileFormat::dated(2026, 12, 18) })).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let old_reader = v.get("format").and_then(serde_json::Value::as_u64).unwrap_or(0) as u32;
    assert!(old_reader > LAST_COUNTED);
}

fn repo_file(path: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)).unwrap()
}

/// `NEWEST_FORMAT` is the one place that names the format of the unreleased work, and the
/// release names it after its date (`docs/releasing.md`): a format no release has is newer
/// than every release of `CHANGELOG.md`, and the table of `versions.md` has a row for it.
#[test]
fn newest_format_is_named_where_the_release_names_it() {
    let newest = crate::model::NEWEST_FORMAT;
    let releases: Vec<FileFormat> = repo_file("CHANGELOG.md")
        .lines()
        .filter_map(|l| l.strip_prefix("## [")?.split_once("] - ").map(|(_, date)| date.trim().replace('-', ".")))
        .map(|date| date.parse().unwrap_or_else(|e| panic!("{e}")))
        .collect();
    assert!(!releases.is_empty());
    match newest.date() {
        // 11 is the last counted format; 0.1.6 (2026-12-13), the last release before it, writes 10.
        None => {
            assert_eq!(newest, FileFormat::counted(LAST_COUNTED), "formats after 11 are dated");
            let later: Vec<String> = releases.iter().filter(|r| **r > FileFormat::dated(2026, 12, 13)).map(|r| r.to_string()).collect();
            assert!(later.is_empty(), "the release of {later:?} has to name NEWEST_FORMAT after its date (docs/releasing.md)");
        }
        Some(_) => assert!(releases.contains(&newest) || releases.iter().all(|r| *r < newest), "NEWEST_FORMAT {newest} is no release's date, and a release came after it: name it after that release"),
    }
    let versions = repo_file("docs/architecture/versions.md");
    assert!(versions.lines().any(|l| l.starts_with(&format!("| {newest} |"))), "versions.md has no row for the file format {newest}");
    let releasing = repo_file("docs/releasing.md");
    assert!(releasing.contains("`NEWEST_FORMAT`") && releasing.contains("crates/openecraft-model/src/model.rs") && releasing.contains("FileFormat::dated("));
}

#[test]
fn a_number_that_is_no_date_is_shown_as_it_is() {
    assert_eq!(FileFormat::from(u32::MAX).to_string(), "4294967295");
    assert_eq!(FileFormat::from(20261232).date(), None);
    assert!(FileFormat::from(u32::MAX) > FileFormat::dated(9999, 12, 31));
}
