use super::*;

fn table() -> ByDevice<u32> {
    [("-K2", 2), ("-K1", 1), ("=A1-Q1", 3)].into_iter().map(|(t, v)| (t.to_string(), v)).collect()
}

#[test]
fn rows_come_in_the_order_of_their_tags() {
    let t = table();
    assert_eq!(t.keys().cloned().collect::<Vec<_>>(), ["-K1", "-K2", "=A1-Q1"]);
    assert_eq!(t.values().copied().collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(t.iter().next_back().map(|(k, v)| (k.as_str(), *v)), Some(("=A1-Q1", 3)));
}

#[test]
fn mutable_walks_follow_the_order_of_tags_too() {
    let mut t = table();
    let mut seen = Vec::new();
    for (tag, row) in t.iter_mut() {
        seen.push(tag.clone());
        *row += 10;
    }
    assert_eq!(seen, ["-K1", "-K2", "=A1-Q1"]);
    assert_eq!(t.values().copied().collect::<Vec<_>>(), [11, 12, 13]);
}

#[test]
fn a_rename_keeps_the_id_and_the_row() {
    let mut t = table();
    t.set_id("-K1", 7);
    assert!(t.rename("-K1", "-K9"));
    assert_eq!((t.get("-K9"), t.id_of("-K9"), t.get("-K1")), (Some(&1), Some(7), None));
    assert!(!t.rename("-K2", "-K9"), "the target tag is in use");
    assert!(!t.rename("-K5", "-K6"), "no row to move");
    assert_eq!(t.keys().cloned().collect::<Vec<_>>(), ["-K2", "-K9", "=A1-Q1"]);
}

#[test]
fn ids_take_no_part_in_equality() {
    let (mut a, b) = (table(), table());
    a.set_id("-K1", 41);
    a.set_id("-K2", 42);
    assert_eq!(a, b);
    a.insert("-K3".into(), 4);
    assert_ne!(a, b);
}

#[test]
fn a_taken_id_moves_the_row_that_had_it_aside() {
    let mut t = table();
    t.set_id("-K1", 5);
    t.set_id("-K2", 5);
    assert_eq!((t.id_of("-K2"), t.get("-K1"), t.get("-K2")), (Some(5), Some(&1), Some(&2)));
    assert!(is_pending(t.id_of("-K1").unwrap()));
}

#[test]
fn entries_work_as_those_of_a_map() {
    let mut t = table();
    *t.entry("-K1".into()).or_default() += 5;
    *t.entry("-K7".into()).or_insert(70) += 1;
    match t.entry("-K2".into()) {
        Entry::Occupied(e) => assert_eq!(e.remove(), 2),
        Entry::Vacant(_) => panic!("a row"),
    }
    assert_eq!((t.get("-K1"), t.get("-K7"), t.get("-K2")), (Some(&6), Some(&71), None));
}

#[test]
fn it_is_written_as_a_map_by_tag() {
    let t = table();
    let json = serde_json::to_string(&t).unwrap();
    assert_eq!(json, r#"{"-K1":1,"-K2":2,"=A1-Q1":3}"#);
    assert_eq!(serde_json::from_str::<ByDevice<u32>>(&json).unwrap(), t);
}

#[test]
fn retain_and_extend() {
    let mut t = table();
    t.retain(|tag, _| tag.starts_with('-'));
    t.extend([("-K0".to_string(), 0)]);
    assert_eq!(t.values().copied().collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(t.clone().into_iter().count(), 3);
}

#[test]
fn forgotten_ids_are_those_reading_the_table_gives() {
    let mut t = table();
    t.set_id("-K2", 42);
    t.forget_ids();
    let read: ByDevice<u32> = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
    let ids = |t: &ByDevice<u32>| t.keys().map(|tag| t.id_of(tag)).collect::<Vec<_>>();
    assert_eq!(ids(&t), ids(&read));
    assert!(ids(&t).iter().all(|id| id.is_some_and(is_pending)));
    assert_eq!((t.get("-K2"), t.len()), (Some(&2), 3));
}

/// The tags whose rows `a` and `b` do not share.
fn copied<T>(a: &ByDevice<T>, b: &ByDevice<T>) -> Vec<String> {
    a.keys().chain(b.keys().filter(|t| !a.contains_key(t.as_str()))).filter(|t| !matches!((a.shared(t.as_str()), b.shared(t.as_str())), (Some(x), Some(y)) if Arc::ptr_eq(x, y))).cloned().collect()
}

#[test]
fn a_clone_shares_its_rows_and_an_edit_copies_one() {
    let first: ByDevice<Vec<u32>> = (0..2000).map(|n| (format!("-K{n}"), vec![n])).collect();
    let mut now = first.clone();
    assert!(Arc::ptr_eq(&first.rows, &now.rows) && Arc::ptr_eq(&first.tags, &now.tags));
    now.get_mut("-K7").unwrap().push(1);
    assert_eq!(copied(&first, &now), ["-K7"]);
    assert_eq!((first["-K7"].len(), now["-K7"].len()), (1, 2));
    assert!(Arc::ptr_eq(&first.tags, &now.tags), "an edit of a row copies no tag");
    assert!(first != now);
    now.entry("-K8".into()).and_modify(|row| row.push(2)).or_default().push(3);
    assert_eq!((&first["-K8"], &now["-K8"]), (&vec![8], &vec![8, 2, 3]));
    now.insert("-K9".into(), vec![0]);
    now.remove("-K10");
    assert!(now.rename("-K11", "-F11"));
    now.set_id("-K12", 12);
    assert_eq!(copied(&first, &now), ["-K10", "-K11", "-K7", "-K8", "-K9", "-F11"], "a new id copies no row");
    assert_eq!((first.get("-K10"), first.get("-K11"), first.get("-F11")), (Some(&vec![10]), Some(&vec![11]), None));
    assert_eq!(now["-F11"], [11]);
}

#[test]
fn a_walk_copies_only_the_rows_it_changes() {
    let first = table();
    let tags: Vec<String> = first.keys().cloned().collect();
    let last = tags.last().unwrap();
    let mut now = first.clone();
    now.iter_mut().filter(|(tag, _)| *tag == last).for_each(|(_, row)| *row += 100);
    assert_eq!(copied(&first, &now), [last.as_str()]);
    let mut now = first.clone();
    now.values_mut().filter(|row| **row > 1_000).for_each(|row| *row = 0);
    assert_eq!(copied(&first, &now), Vec::<String>::new());
    now.update(|_, _| {});
    now.retain(|_, _| true);
    assert_eq!(now.remove("-none"), None);
    assert!(!now.rename("-none", "-other"));
    assert!(Arc::ptr_eq(&first.tags, &now.tags));
    now.update(|tag, row| *row += u32::from(tag == last));
    assert_eq!(copied(&first, &now), [last.as_str()]);
    // A table no other shares is changed in place.
    drop(first);
    now.update(|_, row| *row = 5);
    assert!(now.values().all(|row| *row == 5));
}

#[test]
fn a_part_of_a_table_shares_its_rows() {
    let first = table();
    let tag = first.keys().next().unwrap().clone();
    let part = first.only([tag.as_str(), "-none"]);
    assert_eq!(part.keys().collect::<Vec<_>>(), [&tag]);
    assert!(Arc::ptr_eq(part.shared(&tag).unwrap(), first.shared(&tag).unwrap()));
    let mut again = ByDevice::new();
    again.put_all(&first);
    assert_eq!(again, first);
    assert_eq!(copied(&again, &first), Vec::<String>::new());
}
