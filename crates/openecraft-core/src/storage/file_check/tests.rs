use super::*;
use crate::sample::{demo_project, example, EXAMPLES};
use crate::storage::{canonical, join, split};
use serde_json::{json, Value};

fn run(files: &Files) -> Vec<Finding> {
    check(files, || join(files).map(|(prj, _)| prj))
}

/// The findings of one kind, as `file:line`.
fn of(found: &[Finding], problem: Problem) -> Vec<String> {
    found.iter().filter(|f| f.problem == problem).map(|f| format!("{}:{}", f.file, f.line)).collect()
}

fn sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort();
    list
}

/// The demo with its first pages in a section and in `=PLANT+CAB1`.
fn demo() -> Files {
    let mut prj = demo_project();
    let id = prj.new_id();
    prj.sections.push(crate::model::Section { id, number: "1".into(), description: "Power".into(), ..Default::default() });
    for pg in prj.pages.iter_mut().take(3) {
        pg.section = id;
        pg.function = "PLANT".into();
        pg.location = "CAB1".into();
    }
    prj.sync_device_ids();
    split(&prj).unwrap()
}

fn read(files: &Files, path: &str) -> Value {
    serde_json::from_slice(&files[path]).unwrap()
}

fn write(files: &mut Files, path: &str, value: &Value) {
    files.insert(path.to_string(), canonical(value).unwrap());
}

/// The line (from 1) of the first line of `path` that holds `text`.
fn line_of(files: &Files, path: &str, text: &str) -> usize {
    String::from_utf8_lossy(&files[path]).lines().position(|l| l.contains(text)).unwrap_or_else(|| panic!("{text} not in {path}")) + 1
}

fn file_with(files: &Files, prefix: &str) -> String {
    files.keys().find(|name| name.starts_with(prefix) && !name.ends_with("order.json")).unwrap_or_else(|| panic!("no file {prefix}")).clone()
}

fn first_page(files: &Files) -> String {
    files.keys().find(|name| page_stem(name).is_some()).unwrap().clone()
}

/// The page files with symbols and wires.
fn drawn_pages(files: &Files) -> Vec<String> {
    let drawn = |name: &&String| page_stem(name).is_some() && ["symbols", "wires"].iter().all(|key| read(files, name)[key].as_array().is_some_and(|list| !list.is_empty()));
    files.keys().filter(drawn).cloned().collect()
}

#[test]
fn the_demo_and_the_examples_have_no_findings() {
    let mut projects = vec![("demo".to_string(), demo_project())];
    projects.extend(EXAMPLES.iter().map(|e| (e.key.to_string(), example(e.key).unwrap())));
    for (key, prj) in projects {
        let files = split(&prj).unwrap();
        assert_eq!(run(&files), vec![], "{key}");
    }
    assert_eq!(run(&demo()), vec![]);
}

#[test]
fn files_that_do_not_parse_are_named_with_their_line() {
    let mut files = demo();
    let page = first_page(&files);
    files.insert(page.clone(), b"{\n  \"id\": 2,\n  \"name\" \"x\"\n}\n".to_vec());
    files.insert("data/forms.json".into(), b"{\n<<<<<<< ours\n  \"a\": 1\n=======\n  \"a\": 2\n>>>>>>> theirs\n}\n".to_vec());
    let mut opened = false;
    let found = check(&files, || {
        opened = true;
        join(&files).map(|(prj, _)| prj)
    });
    assert_eq!(of(&found, Problem::Parse), vec!["data/forms.json:2".to_string(), format!("{page}:3")]);
    assert!(!opened, "a project with a file that does not parse is not opened");
    // The library is parsed too.
    let mut files = demo();
    files.insert("library/general/symbol.order.json".into(), b"[\n  \"a\",\n".to_vec());
    assert_eq!(of(&run(&files), Problem::Parse), vec!["library/general/symbol.order.json:3"]);
}

#[test]
fn a_project_that_does_not_open_is_named_at_its_index() {
    let files = demo();
    let found = check(&files, || Err("broken".into()));
    assert_eq!(of(&found, Problem::Parse), vec![format!("{INDEX}:1")]);
    assert!(found[0].message.contains("broken"));
}

#[test]
fn malformed_ids_are_named() {
    let mut files = demo();
    // A key of a group file that is no ID, and a record whose ID is not its key.
    let cables = file_with(&files, "data/cables/0.");
    let text = String::from_utf8(files[&cables].clone()).unwrap();
    let key = text.lines().nth(1).unwrap().trim().split('"').nth(1).unwrap().to_string();
    files.insert(cables.clone(), text.replacen(&format!("\"{key}\""), "\"0.x\"", 1).into_bytes());
    let harnesses = file_with(&files, "data/harnesses/0.");
    let mut group = read(&files, &harnesses);
    let (hkey, record) = group.as_object_mut().unwrap().iter_mut().next().unwrap();
    record["id"] = json!(parse_id_key(hkey).unwrap() + 1);
    write(&mut files, &harnesses, &group);
    // An ID written as a fraction and one below zero.
    let page = drawn_pages(&files)[0].clone();
    let mut pg = read(&files, &page);
    pg["symbols"][0]["id"] = json!(2.5);
    pg["wires"][0]["id"] = json!(-4);
    write(&mut files, &page, &pg);
    let found = run(&files);
    let expected = vec![
        format!("{cables}:2"),
        format!("{harnesses}:{}", line_of(&files, &harnesses, "\"id\":")),
        format!("{page}:{}", line_of(&files, &page, "2.5")),
        format!("{page}:{}", line_of(&files, &page, "-4")),
    ];
    assert_eq!(sorted(of(&found, Problem::MalformedId)), sorted(expected), "{found:?}");
}

#[test]
fn an_id_used_twice_is_named_at_each_place() {
    let mut files = demo();
    let pages = drawn_pages(&files);
    let (mut a, b) = (read(&files, &pages[0]), read(&files, &pages[1]));
    let id = b["symbols"][0]["id"].as_u64().unwrap();
    a["symbols"][0]["id"] = json!(id);
    write(&mut files, &pages[0], &a);
    let found = run(&files);
    let line = |page: &str| format!("{page}:{}", line_of(&files, page, &format!("\"id\": {id},")));
    assert_eq!(sorted(of(&found, Problem::DuplicateId)), sorted(vec![line(&pages[0]), line(&pages[1])]), "{found:?}");
    assert!(found.iter().filter(|f| f.problem == Problem::DuplicateId).all(|f| f.message.contains(&id_key(id))));
}

#[test]
fn references_to_missing_objects_are_named() {
    let mut files = demo();
    let page = first_page(&files);
    let mut pg = read(&files, &page);
    pg["section"] = json!(9001);
    pg["function"] = json!({ "id": 9002 });
    write(&mut files, &page, &pg);
    // The index names a page without a file, the order of the cables a cable no group file holds.
    let mut index = read(&files, INDEX);
    index["pages"].as_array_mut().unwrap().push(json!("9003"));
    write(&mut files, INDEX, &index);
    let mut order = read(&files, "data/cables/order.json");
    order.as_array_mut().unwrap().push(json!("0.9004"));
    write(&mut files, "data/cables/order.json", &order);
    // Graphics of a page that has no file.
    files.insert(graphics::path(9005), b"{}\n".to_vec());
    let found = run(&files);
    let expected = vec![
        format!("data/cables/order.json:{}", line_of(&files, "data/cables/order.json", "0.9004")),
        format!("{}:1", graphics::path(9005)),
        format!("{page}:{}", line_of(&files, &page, "9002")),
        format!("{page}:{}", line_of(&files, &page, "9001")),
        format!("{INDEX}:{}", line_of(&files, INDEX, "9003")),
    ];
    assert_eq!(sorted(of(&found, Problem::MissingObject)), sorted(expected), "{found:?}");
}

#[test]
fn references_of_the_panel_layout_are_checked() {
    let mut files = demo();
    let mut layout = read(&files, LAYOUT_FILE);
    let enclosure = &mut layout["enclosures"][0];
    enclosure["bayed_to"] = json!(9101);
    enclosure["items"][0]["mounted_on"] = json!(9102);
    write(&mut files, LAYOUT_FILE, &layout);
    let found = run(&files);
    let expected = vec![format!("{LAYOUT_FILE}:{}", line_of(&files, LAYOUT_FILE, "9101")), format!("{LAYOUT_FILE}:{}", line_of(&files, LAYOUT_FILE, "9102"))];
    assert_eq!(sorted(of(&found, Problem::MissingObject)), sorted(expected), "{found:?}");
}

#[test]
fn ids_of_a_client_without_its_file_are_named() {
    let mut files = demo();
    let path = file_with(&files, "data/cables/0.");
    let group = read(&files, &path);
    let id = objectid::make(3, 5);
    let mut moved = group.as_object().unwrap().values().next().unwrap().clone();
    moved["id"] = json!(id);
    let own = group_path("data/cables", id);
    write(&mut files, &own, &json!({ id_key(id): moved }));
    files.remove(&path);
    write(&mut files, "data/cables/order.json", &json!([id_key(id)]));
    let found = run(&files);
    assert_eq!(of(&found, Problem::ClientWithoutFile), vec![format!("{own}:{}", line_of(&files, &own, "\"id\":"))], "{found:?}");
    // With its file the client is known.
    write(&mut files, "data/clients/3.json", &json!({ "number": 3, "name": "working copy" }));
    assert_eq!(of(&run(&files), Problem::ClientWithoutFile), Vec::<String>::new());
}

#[test]
fn records_in_the_wrong_file_are_named() {
    let mut files = demo();
    // A page file under another page's name.
    let page = first_page(&files);
    let content = files.remove(&page).unwrap();
    files.insert("pages/9201.json".into(), content);
    let mut index = read(&files, INDEX);
    let stem = page_stem(&page).unwrap().to_string();
    for item in index["pages"].as_array_mut().unwrap() {
        if *item == json!(stem) {
            *item = json!("9201");
        }
    }
    write(&mut files, INDEX, &index);
    // A device in the folder of another hash digit.
    let device = file_with(&files, "data/devices/");
    let digit = device.split('/').nth(2).unwrap().to_string();
    let other = device.replacen(&format!("/{digit}/"), if digit == "f" { "/e/" } else { "/f/" }, 1);
    let content = files.remove(&device).unwrap();
    files.insert(other.clone(), content);
    // A cable in the group file of another range.
    let cables = file_with(&files, "data/cables/0.");
    let content = files.remove(&cables).unwrap();
    files.insert("data/cables/0.9984-9999.json".into(), content);
    // A part in the file of another number, a client in the file of another number.
    let part = file_with(&files, "data/parts/");
    let content = files.remove(&part).unwrap();
    files.insert("data/parts/GEN/OTHER.json".into(), content);
    let client = read(&files, "data/clients/0.json");
    files.remove("data/clients/0.json");
    write(&mut files, "data/clients/7.json", &client);
    let found = run(&files);
    let expected = vec![
        format!("pages/9201.json:{}", line_of(&files, "pages/9201.json", "\"id\":")),
        format!("{other}:2"),
        "data/cables/0.9984-9999.json:2".to_string(),
        format!("data/parts/GEN/OTHER.json:{}", line_of(&files, "data/parts/GEN/OTHER.json", "\"number\":")),
        format!("data/clients/7.json:{}", line_of(&files, "data/clients/7.json", "\"number\":")),
    ];
    assert_eq!(sorted(of(&found, Problem::WrongFile)), sorted(expected), "{found:?}");
}

#[test]
fn the_reader_keeps_the_lines_of_keys_and_values() {
    let text = b"{\"a\": 1,\n  \"b\": [\n    {\"id\": 7, \"x\": \"q\\\"}\"},\n    2\n  ],\n  \"c\": {}\n}\n";
    let tree = Reader::read(text).unwrap();
    assert_eq!(node_line(&tree, "b"), 2);
    let list = items(tree.get("b").unwrap());
    assert_eq!((list[0].line, list[1].line), (3, 4));
    assert_eq!(list[0].get("x").and_then(Node::text), Some("q\"}"));
    assert_eq!(numbers(list[0].get("id").unwrap()), vec![(3, 7)]);
    assert_eq!(node_line(&tree, "c"), 6);
}
