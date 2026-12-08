use super::*;

fn paths(list: &[Recent]) -> Vec<&str> {
    list.iter().map(|r| r.path.as_str()).collect()
}

#[test]
fn a_list_of_an_older_version_is_read() {
    let list: Vec<Recent> = serde_json::from_str(r#"["a.oec", {"path": "b.oecproj", "date": "2026-12-01", "pinned": true}]"#).unwrap();
    let list = read(list);
    assert_eq!(paths(&list), vec!["b.oecproj", "a.oec"]);
    assert_eq!((list[0].date.as_str(), list[0].pinned, list[1].date.as_str(), list[1].pinned), ("2026-12-01", true, "", false));
    let back: Vec<Recent> = serde_json::from_str(&serde_json::to_string(&list).unwrap()).unwrap();
    assert_eq!(back, list);
}

#[test]
fn pinned_projects_stay_at_the_top_and_are_never_pushed_out() {
    let mut list = Vec::new();
    remember(&mut list, "a.oec", "2026-12-01");
    remember(&mut list, "b.oec", "2026-12-02");
    pin(&mut list, "a.oec", true);
    assert_eq!(paths(&list), vec!["a.oec", "b.oec"]);
    for i in 0..20 {
        remember(&mut list, &format!("p{i}.oec"), "2026-12-03");
    }
    assert_eq!(list.len(), KEPT + 1);
    assert_eq!(list[0].path, "a.oec");
    assert!(!paths(&list).contains(&"b.oec"));
    // Opening a pinned one dates it and leaves it in its place.
    remember(&mut list, "a.oec", "2026-12-08");
    assert_eq!((list[0].path.as_str(), list[0].date.as_str()), ("a.oec", "2026-12-08"));
    remember(&mut list, "p3.oec", "2026-12-08");
    assert_eq!(paths(&list)[..2], ["a.oec", "p3.oec"]);
    pin(&mut list, "p19.oec", true);
    assert_eq!(paths(&list)[..2], ["a.oec", "p19.oec"]);
    pin(&mut list, "a.oec", false);
    assert_eq!(paths(&list)[..2], ["p19.oec", "a.oec"]);
    forget(&mut list, "a.oec");
    assert!(!paths(&list).contains(&"a.oec"));
}

#[test]
fn the_mode_tells_how_a_project_is_stored() {
    assert_eq!(mode("C:/p/Plant/Plant.oecproj"), "Project folder");
    assert_eq!(mode("plant.OECP"), "Split project");
    assert_eq!(mode("plant.oecz"), "Archive");
    assert_eq!(mode("plant.oec"), "Project file");
    assert_eq!(Recent { path: "x.oecz".into(), ..Default::default() }.mode(), "Archive");
}

#[test]
fn the_templates_used_lately_come_first() {
    let mut recent = Vec::new();
    for name in ["Machine", "Empty", "Machine", "Motor", "A", "B", "C", "D"] {
        remember_template(&mut recent, name);
    }
    assert_eq!(recent, vec!["D", "C", "B", "A", "Motor"]);
    let lib = vec!["Empty", "Machine", "Motor", "B", "Z"];
    assert_eq!(recent_first(lib, |n| n.to_string(), &recent), vec!["B", "Motor", "Empty", "Machine", "Z"]);
}

#[test]
fn an_older_version_keeps_its_list_of_paths() {
    let list = read(serde_json::from_str(r#"[{"path": "b.oecproj", "date": "2026-12-01", "pinned": true}, {"path": "a.oec", "date": "2026-12-02"}]"#).unwrap());
    // What an older version reads: plain paths.
    let old = serde_json::to_string(&plain_paths(&list)).unwrap();
    assert_eq!(serde_json::from_str::<Vec<String>>(&old).unwrap(), vec!["b.oecproj", "a.oec"]);
    // The days and pins come back from the new key; what the older version opened since is added.
    let older: Vec<Recent> = serde_json::from_str(r#"["c.oec", "a.oec"]"#).unwrap();
    let back = load(Some(list.clone()), Some(older.clone()));
    assert_eq!(paths(&back), vec!["b.oecproj", "a.oec", "c.oec"]);
    assert!(back[0].pinned && back[1].date == "2026-12-02");
    // A list of an older version alone.
    assert_eq!(paths(&load(None, Some(older))), vec!["c.oec", "a.oec"]);
}
