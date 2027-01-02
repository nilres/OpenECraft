use super::*;
use openecraft_core::zip::ZipWriter;

/// A backup with one file.
fn backup() -> Vec<u8> {
    let mut w = sevenz_rust2::ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
    w.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file("Page.eod"), Some(&b"content"[..])).unwrap();
    w.finish().unwrap().into_inner()
}

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = ZipWriter::new("2026-01-02");
    files.iter().for_each(|(n, d)| z.add(n, d));
    z.finish()
}

#[test]
fn the_project_file_names_the_project() {
    let files = |elk: &str, all: &[&str]| -> Files {
        let link: Vec<u8> = [0xFF, 0xFE].into_iter().chain(elk.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        all.iter().map(|p| (p.to_string(), Vec::new())).chain([("New.elk".to_string(), link)]).collect()
    };
    let two = ["Old.edb/Function.eod", "New.edb/Function.eod"];
    assert_eq!(files("", &["Function.eod"]).project_folder(), Ok(""));
    assert_eq!(files("x\r\nOld.edb\r\n", &two).project_folder(), Ok("old.edb/"));
    assert_eq!(files("", &two).project_folder(), Ok("new.edb/"));
    assert!(files("", &["A.edb/Function.eod", "B.edb/Function.eod"]).project_folder().unwrap_err().contains("a.edb, b.edb"));
    assert!(files("", &[]).project_folder().unwrap_err().contains("missing"));
}

#[test]
fn a_backup_in_parts_is_put_together() {
    let whole = backup();
    assert_eq!(stated_length(&whole), Some(whole.len() as u64));
    let (a, b) = whole.split_at(40);
    let (b, c) = b.split_at(20);
    // A whole one beside other files too, but not two of them.
    let read = Files::read(&backup()).unwrap();
    let paths = |files: &Files| files.paths().map(String::from).collect::<Vec<_>>();
    assert_eq!(paths(&Files::read(&zip(&[("p/Plant.zw1", &backup()), ("p/readme.txt", b"")])).unwrap()), paths(&read));
    assert!(Files::read(&zip(&[("A.zw1", &backup()), ("B.zw1", &backup())])).unwrap_err().contains("several project backups"));
    let all = zip(&[("P.002.zw1", c), ("P.000.zw1", a), ("P.001.ZW1", b)]);
    assert_eq!(Files::read(&all).unwrap().get("page.eod"), Some(&b"content"[..]));
    assert!(Files::read(&zip(&[("P.000.zw1", a), ("P.002.zw1", c)])).unwrap_err().contains("p.001.zw1 is missing"));
    assert!(Files::read(&zip(&[("P.001.zw1", b)])).unwrap_err().contains("p.000.zw1 is missing"));
    assert!(Files::read(a).unwrap_err().contains(&format!("40 of {} bytes", whole.len())));
    // Other files are a folder of a project.
    assert!(Files::read(&zip(&[("P.000.zw1", a), ("Page.eod", b)])).unwrap().get("Page.eod").is_some());
}

#[test]
fn an_export_beside_its_symbol_libraries_is_the_project() {
    let export = |id: u32| format!(r#"<EplanPxfRoot><O17 A1="17/{id}" A182="0"/></EplanPxfRoot>"#).into_bytes();
    let read = |names: &[&str]| {
        let all = names.iter().zip(1..).map(|(n, i)| (n.to_string(), if n.ends_with(".epj") { export(i) } else { Vec::new() }));
        all.collect::<Files>().with_export()
    };
    let files = read(&["Plan.epj", "Symbols\\Special.sdb\\Variant.eod"]).unwrap();
    assert_eq!(files.project_folder(), Ok("symbols/"));
    assert_eq!(files.exported_table("Symbols/Function.eod").map(|t| t.records.len()), Some(1));
    assert!(files.exported_table("function.eod").is_none());
    // The tables of a project say more than an export.
    assert!(read(&["Plan.epj", "a/function.eod", "a/Special.sdb/variant.eod"]).unwrap().export().is_none());
    assert!(read(&["a.epj", "b.epj", "Special.sdb/variant.eod"]).unwrap_err().contains("a.epj, b.epj"));
    assert!(read(&["a.epj", "x/Special.sdb/variant.eod", "y/Special.sdb/variant.eod"]).unwrap_err().contains("one folder"));
}
