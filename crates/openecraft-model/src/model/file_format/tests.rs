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

/// Whether `newest` is named as `docs/releasing.md` asks: a format no release has is newer than
/// every release of `changelog` (a section still `unreleased` is none), and the table of `versions`
/// has a row for it.
fn named_by_the_release(newest: FileFormat, changelog: &str, versions: &str) -> Result<(), String> {
    let releases: Vec<FileFormat> = openecraft_parts::changelog::releases(changelog)
        .into_iter()
        .filter_map(|r| r.date)
        .map(|date| date.replace('-', ".").parse())
        .collect::<Result<_, _>>()?;
    match newest.date() {
        // 11 is the last counted format; 0.1.6 (2026-12-13), the last release before it, writes 10.
        None if newest != FileFormat::counted(LAST_COUNTED) => return Err("formats after 11 are dated".into()),
        None => {
            if let Some(later) = releases.iter().find(|r| **r > FileFormat::dated(2026, 12, 13)) {
                return Err(format!("the release of {later} has to name NEWEST_FORMAT after its date (docs/releasing.md)"));
            }
        }
        Some(_) if !releases.contains(&newest) && releases.iter().any(|r| *r > newest) => {
            return Err(format!("NEWEST_FORMAT {newest} is no release's date, and a release came after it: name it after that release"));
        }
        Some(_) => {}
    }
    if !versions.lines().any(|l| l.starts_with(&format!("| {newest} |"))) {
        return Err(format!("versions.md has no row for the file format {newest}"));
    }
    Ok(())
}

/// `NEWEST_FORMAT` is the one place that names the format of the unreleased work, and the
/// release names it after its date (`docs/releasing.md`).
#[test]
fn newest_format_is_named_where_the_release_names_it() {
    assert_eq!(named_by_the_release(crate::model::NEWEST_FORMAT, &repo_file("CHANGELOG.md"), &repo_file("docs/architecture/versions.md")), Ok(()));
    let releasing = repo_file("docs/releasing.md");
    assert!(releasing.contains("`NEWEST_FORMAT`") && releasing.contains("crates/openecraft-model/src/model.rs") && releasing.contains("FileFormat::dated("));
}

#[test]
fn the_release_check_follows_the_changelog() {
    let changelog = |sections: &str| format!("# Changelog\n{sections}");
    let shipped = changelog("\n## [0.1.7] - unreleased\n\n- x\n\n## [0.1.6] - 2026-12-13\n\n- y\n");
    let released = changelog("\n## [0.1.7] - 2027-01-15\n\n- x\n\n## [0.1.6] - 2026-12-13\n\n- y\n");
    let table = "| 11 | development builds |\n| 2027.01.15 | 0.1.7 |\n";
    let (eleven, dated) = (FileFormat::counted(11), FileFormat::dated(2027, 1, 15));
    // While the next version is worked on, 11 or a date of a change after the last release.
    assert_eq!(named_by_the_release(eleven, &shipped, table), Ok(()));
    assert_eq!(named_by_the_release(dated, &shipped, table), Ok(()));
    // The release names it after its date.
    assert!(named_by_the_release(eleven, &released, table).unwrap_err().contains("2027.01.15"));
    assert_eq!(named_by_the_release(dated, &released, table), Ok(()));
    assert!(named_by_the_release(FileFormat::dated(2027, 1, 3), &released, "| 2027.01.03 | x |").is_err());
    assert!(named_by_the_release(FileFormat::dated(2027, 2, 1), &released, table).unwrap_err().contains("no row"));
}

#[test]
fn a_number_that_is_no_date_is_shown_as_it_is() {
    assert_eq!(FileFormat::from(u32::MAX).to_string(), "4294967295");
    assert_eq!(FileFormat::from(20261232).date(), None);
    assert!(FileFormat::from(u32::MAX) > FileFormat::dated(9999, 12, 31));
}
