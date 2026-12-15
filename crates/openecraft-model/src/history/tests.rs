use super::*;
use crate::model::DeviceData;
use std::collections::BTreeSet;

fn tags(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|t| t.to_string()).collect()
}

/// Commits `edit` of the working project `prj` as one step.
fn step(history: &mut History, prj: &mut Project, edit: impl FnOnce(&mut Project)) {
    edit(prj);
    let ops = crate::engine::diff(history.committed(), prj).into_iter().map(Op::Typed).collect();
    assert!(history.track_ops(prj, ops, "edit"), "the edit changes the project");
}

fn device(prj: &mut Project, tag: &str, description: &str) {
    prj.devices.insert(tag.into(), DeviceData { description: description.into(), ..Default::default() });
}

#[test]
fn rows_since_joins_steps_undo_and_batches() {
    let mut prj = Project::default();
    let mut history = History::new(&prj);
    let start = history.rev;
    assert_eq!(history.rows_since(start), TouchedRows::default());
    step(&mut history, &mut prj, |p| device(p, "-K1", "one"));
    let first = history.rev;
    step(&mut history, &mut prj, |p| device(p, "-K2", "two"));
    assert_eq!(history.rows_since(start).keys("devices"), Some(&tags(&["-K1", "-K2"])), "two steps: both rows");
    assert_eq!(history.rows_since(first).keys("devices"), Some(&tags(&["-K2"])));
    let before_undo = history.rev;
    assert!(history.undo(&mut prj).is_none());
    assert_eq!(history.rows_since(before_undo).keys("devices"), Some(&tags(&["-K2"])), "the undo names its row");

    // The steps of a batch are one revision with the rows of both.
    let before_batch = history.rev;
    step(&mut history, &mut prj, |p| device(p, "-K3", "three"));
    step(&mut history, &mut prj, |p| device(p, "-K4", "four"));
    history.join_batch();
    assert_eq!(history.changes.last().map(|(.., rows)| rows.keys("devices").cloned()), Some(Some(tags(&["-K3", "-K4"]))));
    assert_eq!(history.rows_since(before_batch).keys("devices"), Some(&tags(&["-K3", "-K4"])));

    // A project replaced: every row.
    let before_replace = history.rev;
    history.replace(&prj, "open");
    assert_eq!(history.rows_since(before_replace).keys("devices"), None);

    // A revision the history no longer holds: every row.
    let old = history.rev;
    for n in 0..=MAX_CHANGES {
        step(&mut history, &mut prj, |p| p.info.name = n.to_string());
    }
    assert_eq!(history.rows_since(old).keys("devices"), None);
    assert_eq!(history.rows_since(history.rev - 1).keys("devices"), Some(&BTreeSet::new()), "a field beside the rows names none");
}
