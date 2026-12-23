use super::*;
use crate::testing::{place, relative_bytes, run, session, Repo};
use openecraft_core::storage::merge::merge_files;

/// Merges the branch `theirs` into `ours` as git does with the merge driver, without a commit.
fn merge(repo: &Repo, ours: &str, theirs: &str) {
    repo.git(&["checkout", "-q", ours]);
    let dir = repo.dir.join("P");
    let [base, mine, other] = [&repo.git(&["merge-base", ours, theirs]), ours, theirs].map(|rev| files_at(&dir, rev, "P.oecproj", &[journal_history::DIR]).unwrap().unwrap());
    repo.git(&["merge", "-q", "--no-commit", "--no-ff", "-s", "ours", theirs]);
    let (merged, conflicts) = merge_files(&base, &mine, &other);
    assert_eq!(conflicts, Vec::<String>::new());
    for (name, content) in merged {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    repo.git(&["add", "-A"]);
}

fn tags(s: &Session) -> Vec<String> {
    let mut tags: Vec<String> = s.project().unwrap().pages.iter().flat_map(|pg| &pg.symbols).map(|s| s.tag[s.tag.rfind('-').unwrap()..].to_string()).collect();
    tags.sort();
    tags
}

const JOINED: [&str; 6] = ["-K1", "-K2", "-K3", "-K4", "-K5", "-K5"];
const APART: [&str; 6] = ["-K1", "-K2", "-K3", "-K4", "-K5", "-K6"];

#[test]
fn a_contactor_of_both_branches_becomes_two_in_one_undo_step() {
    let Some(repo) = Repo::new("merge-renumber") else { return };
    repo.branch("a", 1, |s| place(s, 0, 300.0, None));
    repo.branch("b", 2, |s| place(s, 1, 300.0, None));
    let mut s = session();
    let open = |s: &mut Session| s.open(&repo.manifest.display().to_string()).map(|_| ()).unwrap();
    open(&mut s);
    let e = run(&mut s, "merge_renumber", json!({})).unwrap_err();
    assert!(e.contains("no merge"), "{e}");
    merge(&repo, "a", "b");
    open(&mut s);
    assert_eq!(tags(&s), JOINED, "read as one device");
    // The dry run, while the merge is under way, writes nothing.
    let before = relative_bytes(&repo.dir.join("P"));
    let dry = run(&mut s, "merge_renumber", json!({ "dry_run": true })).unwrap();
    assert_eq!((dry["changed"].as_array().unwrap().len(), &dry["left"], &dry["dry_run"]), (1, &json!([]), &json!(true)), "{dry}");
    assert!(dry["changed"][0]["from"].as_str().unwrap().ends_with("-K5") && dry["changed"][0]["to"].as_str().unwrap().ends_with("-K6"), "{dry}");
    assert_eq!(tags(&s), JOINED);
    assert!(relative_bytes(&repo.dir.join("P")) == before && !s.can_undo());
    // The same after the commit and another one.
    repo.git(&["commit", "-q", "-m", "merge"]);
    repo.git(&["commit", "-q", "--allow-empty", "-m", "later"]);
    let out = run(&mut s, "merge_renumber", json!({})).unwrap();
    assert_eq!((&out["changed"], &out["ours"], &out["theirs"]), (&dry["changed"], &json!(repo.git(&["rev-parse", "a~2"])), &json!(repo.git(&["rev-parse", "b"]))), "{out}");
    assert_eq!(tags(&s), APART);
    // The device of our side keeps its tag, and the next one goes on after both.
    assert!(s.project().unwrap().pages[0].symbols.iter().any(|x| x.tag.ends_with("-K5")));
    assert!(s.project().unwrap().pages[1].symbols[0].tag.ends_with("-K6"));
    // One step takes all of it back.
    assert_eq!(s.steps().iter().filter(|(_, name)| name == "merge_renumber").count(), 1);
    assert!(s.undo().unwrap());
    assert_eq!(tags(&s), JOINED);
    assert!(!s.can_undo());
    assert!(s.redo().unwrap());
    assert_eq!(tags(&s), APART);
    s.write_back().unwrap();
    // Written, there is nothing left to do.
    open(&mut s);
    assert_eq!(tags(&s), APART);
    let again = run(&mut s, "merge_renumber", json!({ "merge": "HEAD~1" })).unwrap();
    assert_eq!((&again["changed"], &again["left"]), (&json!([]), &json!([])), "{again}");
    assert!(run(&mut s, "merge_renumber", json!({ "merge": "start" })).unwrap_err().contains("no merge of two commits"));
}

#[test]
fn a_typed_tag_page_numbers_and_joined_devices_are_left_with_the_reason() {
    let Some(repo) = Repo::new("merge-renumber-typed") else { return };
    let add_page = |s: &mut Session| _ = run(s, "add_page", json!({ "name": "9" })).unwrap();
    repo.branch("a", 1, |s| {
        place(s, 0, 300.0, None);
        add_page(s);
    });
    repo.branch("typed", 2, |s| {
        place(s, 1, 300.0, Some("-K5"));
        add_page(s);
    });
    merge(&repo, "a", "typed");
    repo.git(&["commit", "-q", "-m", "merge"]);
    let left = || {
        let mut out = Value::Null;
        repo.work(|s| {
            out = run(s, "merge_renumber", json!({})).unwrap();
            assert_eq!(tags(s), JOINED);
            assert!(!s.can_undo());
        });
        assert_eq!(out["changed"], json!([]), "{out}");
        let left: Vec<(String, String)> = out["left"].as_array().unwrap().iter().map(|f| ["kind", "reason"].map(|key| f[key].as_str().unwrap().to_string()).into()).collect();
        left
    };
    let found = left();
    assert_eq!(found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["tag", "page_number"]);
    assert!(found[0].1.contains("typed"), "{found:?}");
    // The other way round our side typed it: the automatic one of the incoming side gives way.
    repo.git(&["checkout", "-q", "-b", "a2", "a~1"]);
    merge(&repo, "typed", "a2");
    repo.work(|s| {
        assert_eq!(run(s, "merge_renumber", json!({ "dry_run": true })).unwrap()["changed"].as_array().unwrap().len(), 1);
    });
    repo.git(&["commit", "-q", "-m", "merge"]);
    // A save of the merged project joins the devices for good.
    repo.work(|s| place(s, 1, 400.0, Some("-X1")));
    repo.work(|s| {
        let out = run(s, "merge_renumber", json!({})).unwrap();
        assert_eq!((&out["changed"], &out["left"][0]["kind"]), (&json!([]), &json!("tag")), "{out}");
        assert!(out["left"][0]["reason"].as_str().unwrap().contains("joined"), "{out}");
    });
}
