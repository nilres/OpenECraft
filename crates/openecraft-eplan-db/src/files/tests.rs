use super::*;
use crate::testing::{backup, database, Row};

fn project() -> Vec<(String, Vec<u8>)> {
    let mut list = database("", 100, &[("Page", vec![Row::new(4, 1, Vec::new())])]);
    list.push(("_BAKINFO.XML".into(), b"<info><prodversion>2026.0.3\n</prodversion></info>".to_vec()));
    list.push(("DOC/plan.pdf".into(), b"%PDF".to_vec()));
    list
}

#[test]
fn a_backup_and_a_folder_give_the_same_tables() {
    let list = project();
    let from_backup = Files::from_backup(&backup(&list)).unwrap();
    assert_eq!(from_backup.version().as_deref(), Some("2026.0.3"));
    assert!(from_backup.get("DOC/plan.pdf").is_none(), "documents are not read");
    let dir = std::env::temp_dir().join(format!("oec-eplan-{}", std::process::id()));
    for (name, data) in &list {
        let at = dir.join(name);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, data).unwrap();
    }
    let from_folder = Files::from_folder(&dir);
    let small = Files::in_folder(&dir, 10);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(from_folder.unwrap().names().collect::<Vec<_>>(), from_backup.names().collect::<Vec<_>>());
    assert!(small.unwrap_err().contains("too many"));
}

#[test]
fn a_backup_beyond_the_limit_or_of_another_kind_is_refused() {
    assert!(Files::unpacked(&backup(&project()), 100).unwrap_err().contains("too many"));
    assert!(Files::from_backup(b"no archive").is_err());
}
