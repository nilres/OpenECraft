use super::*;
use crate::pdf::{document_pages_with, Options};
use openecraft_core::sample::demo_project;

fn demo() -> String {
    let prj = demo_project();
    let an = openecraft_analysis::builtin_analysis(&prj);
    document_pages_with(&prj, &an, &[0, 1], Options::default())
}

fn opened(pdf: &[u8], password: &str) -> Result<Document, String> {
    Document::load_mem_with_options(pdf, lopdf::LoadOptions::with_password(password)).map_err(|e| e.to_string())
}

/// The permission bits of the document, counted from 1 as in the standard.
fn bits(pdf: &[u8]) -> Vec<i32> {
    let text = String::from_utf8_lossy(pdf);
    let p: i64 = text.rsplit_once("/P ").unwrap().1.split(['/', ' ', '>']).next().unwrap().parse().unwrap();
    (1..=12).filter(|bit| p >> (bit - 1) & 1 == 1).collect()
}

#[test]
fn a_document_opens_with_its_password_only() {
    let plain = demo();
    let pdf = protect(&plain, Protection { password: "Pump (7)", read_only: false }).unwrap();
    assert!(opened(&pdf, "").is_err() && opened(&pdf, "pump (7)").is_err());
    let (doc, plain) = (opened(&pdf, "Pump (7)").unwrap(), Document::load_mem(plain.as_bytes()).unwrap());
    assert_eq!(doc.get_pages(), plain.get_pages());
    let mut streams = 0;
    for (id, object) in &plain.objects {
        match (object, &doc.objects[id]) {
            (Object::Stream(a), Object::Stream(b)) => {
                assert!(a.content == b.content, "{id:?}");
                streams += 1;
            }
            // The catalog says which extension of the format the file needs.
            (Object::Dictionary(d), _) if d.has_type(b"Catalog") => {}
            (a, b) => assert_eq!(format!("{a:?}"), format!("{b:?}"), "{id:?}"),
        }
    }
    assert!(streams > 2);
}

#[test]
fn a_document_for_reading_only_opens_without_a_password() {
    let plain = demo();
    let read_only = protect(&plain, Protection { read_only: true, password: "" }).unwrap();
    assert!(opened(&read_only, "").is_ok());
    // 4: change, 6: comment, 9: fill in fields, 11: insert pages.
    assert_eq!(bits(&read_only), [3, 5, 7, 8, 10, 12]);
    let locked = protect(&plain, Protection { read_only: false, password: "a" }).unwrap();
    assert_eq!(bits(&locked), [3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
}

#[test]
fn no_text_of_the_document_stays_readable() {
    let plain = demo();
    let name = demo_project().info.name;
    assert!(plain.contains(&format!("/Title ({name})")));
    let pdf = protect(&plain, Protection { read_only: true, password: "a" }).unwrap();
    assert!(!String::from_utf8_lossy(&pdf).contains(&name));
    assert_ne!(pdf, protect(&plain, Protection { read_only: true, password: "a" }).unwrap(), "a key of its own each time");
    assert!(crate::pdf_comments::read(&pdf).is_err(), "said instead of reading nothing");
}

#[test]
fn a_password_readers_might_encode_otherwise_is_refused() {
    for password in ["Schlüssel", "a\nb", &"a".repeat(128)] {
        assert!(protect("", Protection { read_only: false, password }).is_err());
    }
    assert!(Protection { read_only: false, password: &"a".repeat(127) }.check().is_ok());
}
