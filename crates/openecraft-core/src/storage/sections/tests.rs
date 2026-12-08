use super::*;
use crate::sample::{bench_project, demo_project, EXAMPLES};
use crate::storage::{join, split, Files};
use std::time::Instant;

/// The graphics files of `files` by the section of their page, and the embedded files.
fn drawn_and_documents(files: &Files) -> (BTreeMap<String, Vec<u8>>, BTreeMap<String, Vec<u8>>) {
    let drawn = files.iter().filter_map(|(name, content)| Some((graphics::page_file(name)?, content.clone()))).collect();
    let documents = files.iter().filter(|(name, _)| name.starts_with(EMBEDDED)).map(|(n, c)| (n.clone(), c.clone())).collect();
    (drawn, documents)
}

/// The project of `files` from its sections in `codec`.
fn round_trip(files: &Files, codec: Codec) -> (Project, Project) {
    let (from_files, _) = join(files).unwrap();
    let mut encoded_from = from_files.clone();
    let encoded = encode(&mut encoded_from, codec).unwrap().unwrap();
    assert!(encoded_from == from_files, "encoding leaves the project as it was");
    let (drawn, documents) = drawn_and_documents(files);
    let documents = documents.into_iter().filter(|(name, _)| encoded.documents.contains(name) || drawn.values().any(|d| named_documents(d).contains(name))).collect();
    let sections: Vec<(&str, &[u8])> = encoded.sections.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    (decode(&sections, codec, &drawn, &documents).unwrap(), from_files)
}

#[test]
fn the_sections_of_every_example_decode_to_its_project_in_both_codecs() {
    let mut with_files = demo_project();
    let id = with_files.new_id();
    let mut doc = Page::new(id, "8", "Data sheet", crate::model::PageKind::Document);
    doc.document = Some(Document::new("sheet.pdf", b"%PDF-1.4 test"));
    with_files.pages.push(doc);
    for prj in [demo_project(), with_files].into_iter().chain(EXAMPLES.iter().map(|e| (e.build)())) {
        let files = split(&prj).unwrap();
        for codec in [Codec::MessagePack, Codec::Json] {
            let (decoded, from_files) = round_trip(&files, codec);
            assert!(decoded == from_files, "{} in {codec:?}", prj.info.name);
        }
    }
}

#[test]
fn a_working_copy_keeps_its_counter_out_of_the_sections() {
    let mut prj = demo_project();
    prj.use_client(5);
    let next = prj.next_id;
    let encoded = encode(&mut prj, Codec::MessagePack).unwrap().unwrap();
    assert_eq!(prj.next_id, next);
    let rest: Project = Codec::MessagePack.decode(&encoded.sections[0].1).unwrap();
    assert_eq!(rest.next_id, Project::default().next_id);
    assert!(rest.pages.is_empty() && encoded.sections.len() == prj.pages.len() + 1);
}

#[test]
fn a_project_whose_pages_share_an_id_has_no_sections() {
    let mut prj = demo_project();
    let twin = prj.pages[0].clone();
    prj.pages.push(twin);
    assert!(encode(&mut prj, Codec::MessagePack).unwrap().is_none());
}

#[test]
fn a_section_that_does_not_decode_or_a_missing_document_is_an_error() {
    let mut prj = demo_project();
    let encoded = encode(&mut prj, Codec::MessagePack).unwrap().unwrap();
    let mut sections: Vec<(&str, &[u8])> = encoded.sections.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    sections[1].1 = &[0xc1];
    assert!(decode(&sections, Codec::MessagePack, &BTreeMap::new(), &BTreeMap::new()).is_err());
    assert!(decode(&sections[1..], Codec::MessagePack, &BTreeMap::new(), &BTreeMap::new()).is_err(), "no rest");
}

#[test]
fn page_files_with_graphics_of_their_own_are_told() {
    let mut files = split(&demo_project()).unwrap();
    assert!(engineering_only(&files));
    let page = files.keys().find(|n| n.starts_with("pages/") && !n.ends_with(graphics::EXT)).unwrap().clone();
    let mut fields: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(&files[&page]).unwrap();
    fields.insert("shapes".into(), serde_json::json!([]));
    files.insert(page, serde_json::to_vec(&fields).unwrap());
    assert!(!engineering_only(&files));
}

/// The measurement of plan 3.27 PR 2 (question 1): the sections of the benchmark plant in
/// named MessagePack against JSON, encoded and decoded on all threads, beside the open from
/// its files (`storage::join`). Release build:
///
///     cargo test --release -p openecraft-core sections::tests::codecs_measured -- --ignored --nocapture
///
/// `OEC_CACHE_PAGES` sets the pages (5,000).
#[test]
#[ignore]
fn codecs_measured() {
    let pages = std::env::var("OEC_CACHE_PAGES").ok().and_then(|n| n.parse().ok()).unwrap_or(5_000);
    let prj = bench_project(pages, 7);
    let files = split(&prj).unwrap();
    let size: usize = files.values().map(Vec::len).sum();
    let at = Instant::now();
    let (from_files, _) = join(&files).unwrap();
    println!("{pages} pages, {} files, {} MB: join of the files {:?} ({} threads)", files.len(), size >> 20, at.elapsed(), threads());
    let (drawn, documents) = drawn_and_documents(&files);
    for codec in [Codec::Json, Codec::MessagePack] {
        let mut prj = from_files.clone();
        let at = Instant::now();
        let encoded = encode(&mut prj, codec).unwrap().unwrap();
        let encoding = at.elapsed();
        let bytes: usize = encoded.sections.iter().map(|(_, b)| b.len()).sum();
        let sections: Vec<(&str, &[u8])> = encoded.sections.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
        let mut times = Vec::new();
        for _ in 0..3 {
            let at = Instant::now();
            let decoded = decode(&sections, codec, &drawn, &documents).unwrap();
            times.push(at.elapsed());
            assert!(decoded == from_files);
        }
        times.sort();
        println!("{codec:?}: {:.1} MB, encoded in {encoding:?}, decoded in {:?} (best of 3, {:?} median)", bytes as f64 / 1_048_576.0, times[0], times[1]);
    }
}
