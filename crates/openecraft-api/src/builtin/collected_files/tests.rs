use super::*;
use crate::builtin::step_testing::{setup, step};
use openecraft_core::model::TextItem;

#[test]
fn files_are_embedded_and_dropped_in_one_step_each() {
    let (p, mut prj) = setup();
    prj.pages[0].texts.push(TextItem { text: "Manual".into(), link: "docs/manual.pdf".into(), ..Default::default() });
    let run = |prj: &Project, name: &str, args: Value| p.run(&p.command(name).unwrap().clone(), &mut prj.clone(), args.as_object().unwrap());
    let listed = run(&prj, "list_referenced_files", json!({})).unwrap();
    assert_eq!(listed["links"], json!([{ "link": "docs/manual.pdf", "places": [{ "text": { "page": prj.pages[0].name } }] }]));
    let contents = json!({ "contents": [{ "link": "docs/manual.pdf", "name": "manual.pdf", "data": Document::new("", b"%PDF").data.as_str() }] });
    let done = step(&p, &prj, "embed_referenced_files", contents, true, &[]);
    assert_eq!(done.pages[0].texts.last().unwrap().link, "document:manual.pdf");
    let listed = run(&done, "list_referenced_files", json!({})).unwrap();
    assert_eq!((listed["links"].clone(), listed["collected"][0]["bytes"].clone()), (json!([]), json!(4)));
    // A file a link names stays; without the link it goes.
    assert!(run(&done, "remove_collected_file", json!({ "name": "manual.pdf" })).is_err());
    assert!(run(&done, "remove_collected_file", json!({ "name": "other.pdf" })).is_err());
    let mut unlinked = done.clone();
    unlinked.pages[0].texts.pop();
    assert!(step(&p, &unlinked, "remove_collected_file", json!({ "name": "manual.pdf" }), true, &[]).collected_files.is_empty());
}

#[test]
fn contents_that_are_no_files_of_a_link_are_refused() {
    let (p, prj) = setup();
    let command = p.command("embed_referenced_files").unwrap().clone();
    for contents in [json!([{ "link": "a.pdf" }]), json!(["a.pdf"]), json!([{ "link": "nowhere.pdf", "name": "a.pdf", "data": "" }])] {
        let mut after = prj.clone();
        assert!(p.run(&command, &mut after, json!({ "contents": contents }).as_object().unwrap()).is_err(), "{contents}");
        assert_eq!(after, prj);
    }
}
