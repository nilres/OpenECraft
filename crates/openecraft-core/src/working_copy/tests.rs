use super::*;
use crate::history::History;
use crate::model::{Page, PageKind, TextItem};
use crate::objectid::{counter_of, make};
use crate::sample::demo_project;
use crate::storage::{join, split, Files};
use crate::storage::merge::merge_files;
use std::collections::BTreeSet;

/// The ID of the project folder the tests work on.
const KEY: &str = "0f4c2a9e";

fn computer(n: u64) -> Computer {
    Computer::new(|| n)
}

/// The project of `files` as a working copy on `computer`, which picks its client
/// number with `random` if it has none yet.
fn checkout(files: &Files, computer: &Computer, random: u64) -> Project {
    let mut prj = join(files).unwrap().0;
    prj.work_as(computer, KEY, random);
    prj
}

/// Adds a page with `texts` texts; returns the ids of the page and the texts.
fn add(prj: &mut Project, name: &str, texts: usize) -> Vec<u64> {
    let id = prj.new_id();
    let mut page = Page::new(id, name, name, PageKind::Schematic);
    let mut ids = vec![id];
    for _ in 0..texts {
        let text = prj.new_id();
        page.texts.push(TextItem { id: text, ..Default::default() });
        ids.push(text);
    }
    prj.pages.push(page);
    ids
}

fn unique(prj: &Project) -> bool {
    let ids = prj.object_ids();
    ids.iter().collect::<BTreeSet<_>>().len() == ids.len()
}

#[test]
fn a_working_copy_takes_a_number_of_its_own_and_counts_from_zero() {
    let mut prj = demo_project();
    let c = computer(1);
    assert!(prj.work_as(&c, KEY, 41), "registered");
    assert_eq!(prj.client, 42);
    assert_eq!(prj.clients.of_computer(&c.id).map(|c| c.number), Some(42));
    assert_eq!((prj.new_id(), prj.new_id()), (make(42, 0), make(42, 1)));
    // Opened again on the same computer: the same number, registered once.
    assert!(!prj.work_as(&c, KEY, 999));
    assert_eq!((prj.client, prj.clients.0.len()), (42, 2));
    // Client 0, the project from before, is registered like any other.
    let files = split(&prj).unwrap();
    assert_eq!(files.keys().filter(|f| f.starts_with("data/clients/")).collect::<Vec<_>>(), ["data/clients/0.json", "data/clients/42.json"]);
    assert!(String::from_utf8_lossy(&files["data/clients/42.json"]).contains(&c.id));
}

#[test]
fn a_number_is_picked_at_random_among_the_unused_ones_and_never_0() {
    let mut clients = Clients::default();
    assert_eq!(choose(&clients, "a", 0), Some(1));
    assert_eq!(choose(&clients, "a", u64::from(u16::MAX) - 1), Some(u16::MAX));
    assert_eq!(choose(&clients, "a", u64::from(u16::MAX)), Some(1));
    clients.add(Client { number: 5, computer: "b".into(), ..Default::default() });
    assert_eq!(choose(&clients, "a", 4), Some(6), "a number in use is skipped");
    assert_eq!(choose(&clients, "b", 3), Some(5), "a computer finds its own number");
    let full = Clients((0..=u16::MAX).map(|number| Client { number, ..Default::default() }).collect());
    assert_eq!(choose(&full, "a", 7), None);
    // Computers with different IDs start at different numbers.
    let (a, b) = (computer(1), computer(2));
    assert_ne!(choose(&Clients::default(), &a.id, a.seed()), choose(&Clients::default(), &b.id, b.seed()));
    // Without a number the project stays as it is.
    let mut prj = Project { clients: full, ..Default::default() };
    assert!(!prj.work_as(&computer(1), KEY, 7));
    assert_eq!(prj.client, 0);
}

#[test]
fn two_clones_that_add_objects_apart_merge_without_an_id_used_twice() {
    let base = split(&demo_project()).unwrap();
    let mut a = checkout(&base, &computer(1), 100);
    let mut b = checkout(&base, &computer(2), 200);
    let (ids_a, ids_b) = (add(&mut a, "A", 5), add(&mut b, "B", 5));
    let (merged, conflicts) = merge_files(&base, &split(&a).unwrap(), &split(&b).unwrap());
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let merged = join(&merged).unwrap().0;
    assert!(unique(&merged));
    let all = merged.object_ids();
    assert!(ids_a.iter().chain(&ids_b).all(|id| all.contains(id)));
    assert_eq!(merged.clients.0.iter().map(|c| c.number).collect::<Vec<_>>(), [0, 101, 201]);
}

#[test]
fn a_reclone_reuses_its_number() {
    let base = split(&demo_project()).unwrap();
    let mut record = computer(1);
    let mut first = checkout(&base, &record, 100);
    add(&mut first, "A", 3);
    assert!(first.keep_counter(&mut record, KEY));
    let pushed = split(&first).unwrap();
    // A new clone on the same computer finds its number in the client files.
    let mut again = checkout(&pushed, &record, 4321);
    assert_eq!(again.client, first.client);
    assert_eq!(again.clients, first.clients);
    let next = again.new_id();
    assert_eq!(counter_of(next), 4, "the page and the three texts were 0 to 3");
    // Another settings folder of the same computer ID: the files hold the counter too.
    assert_eq!(checkout(&pushed, &computer(1), 4321).new_id(), next);
}

#[test]
fn no_id_is_reused_after_a_branch_switch_or_an_undo() {
    let base = split(&demo_project()).unwrap();
    let mut record = computer(1);
    let mut on_a = checkout(&base, &record, 100);
    let used = add(&mut on_a, "A", 4);
    // The record is written before the files that hold the ids.
    on_a.keep_counter(&mut record, KEY);
    // Back on the branch without those objects: none of their ids comes again.
    let mut on_b = checkout(&base, &record, 100);
    let new = add(&mut on_b, "B", 4);
    assert!(new.iter().all(|id| !used.contains(id)));
    assert_eq!(counter_of(new[0]), counter_of(used[4]) + 1);
    // Undo takes an object away, not its id.
    let mut history = History::new(&on_b);
    let undone = add(&mut on_b, "C", 0)[0];
    history.track(&on_b, true);
    history.undo(&mut on_b);
    assert!(!on_b.object_ids().contains(&undone));
    assert_eq!(on_b.new_id(), undone + 1);
}

#[test]
fn a_second_session_goes_on_where_the_first_stopped() {
    let mut record = computer(1);
    let mut first = checkout(&split(&demo_project()).unwrap(), &record, 100);
    let ids = add(&mut first, "A", 2);
    first.keep_counter(&mut record, KEY);
    // The record as the next run reads it from the settings folder.
    let record = Computer::parse(Some(&record.to_json())).unwrap();
    let mut second = checkout(&split(&first).unwrap(), &record, 7);
    assert_eq!(second.new_id(), ids[2] + 1, "no gap: new records sit beside those of the first session");
}

#[test]
fn a_clash_shows_as_a_conflict_of_the_client_file() {
    // Two computers that took the same number before either pushed.
    // shortcut: renumbering the local copy before the merge is roadmap 3.28 PR 2
    let base = split(&demo_project()).unwrap();
    let mut a = checkout(&base, &computer(1), 100);
    let mut b = checkout(&base, &computer(2), 100);
    assert_eq!(a.client, b.client);
    add(&mut a, "A", 1);
    add(&mut b, "B", 1);
    let (_, conflicts) = merge_files(&base, &split(&a).unwrap(), &split(&b).unwrap());
    assert!(conflicts.iter().any(|c| c.starts_with(&format!("data/clients/{}.json", a.client))), "{conflicts:?}");
}

#[test]
fn the_record_keeps_the_larger_counters_of_the_apps_that_share_it() {
    let dir = std::env::temp_dir().join(format!("openecraft-core-{}-computer", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join(FILE);
    let made = Computer::load(&path).unwrap();
    assert_eq!(made.id.len(), 32);
    assert_eq!(Computer::load(&path).unwrap(), made, "made once");
    // The editor and the command line each keep counters.
    let (mut editor, mut cli) = (made.clone(), made.clone());
    assert!(editor.keep("p", 5, 10) && editor.keep("q", 5, 3));
    assert!(cli.keep("p", 5, 20) && !cli.keep("p", 5, 20) && !cli.keep("", 5, 1));
    cli.save(&path).unwrap();
    editor.save(&path).unwrap();
    let both = Computer::load(&path).unwrap();
    assert_eq!((both.next("p", 5), both.next("q", 5), both.next("p", 6)), (20, 3, 0));
    // A damaged record gets a new ID.
    std::fs::write(&path, b"{ nope").unwrap();
    assert_ne!(Computer::load(&path).unwrap().id, made.id);
    let _ = std::fs::remove_dir_all(&dir);
}
