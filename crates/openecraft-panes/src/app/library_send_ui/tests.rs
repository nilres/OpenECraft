use super::super::library_sync_ui::LibrarySyncUi;
use super::*;
use openecraft_core::model::symlib::UserSymbol;
use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder};
use std::path::Path;

fn manifest(dir: &Path) -> PathBuf {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap()
}

fn open(manifest: &Path) -> Session {
    let mut s = Session::new(Project::default(), None);
    let loaded = ProjectFolder::open(manifest).unwrap().load().unwrap();
    s.replace(loaded.project, Some(manifest.display().to_string()), None);
    s
}

fn edit(s: &mut Session, f: impl FnOnce(&mut Project)) {
    super::super::edit_copy(s, "edit_symbols", |p| {
        f(p);
        Ok(())
    })
    .unwrap();
}

#[test]
fn send_back_writes_only_the_chosen_items_and_undo_does_not_reach_the_folder() {
    let dir = std::env::temp_dir().join(format!("openecraft-library-send-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["master", "plant"] {
        ProjectFolder::create(&dir.join(d), &demo_project()).unwrap();
    }
    let master = manifest(&dir.join("master"));
    let mut s = open(&manifest(&dir.join("plant")));
    let mut st = LibrarySyncUi::default();
    // The item comes into the target by a send, with its history.
    edit(&mut s, |p| p.symbols.push(UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() }));
    st.show(SyncDialog::read(openecraft_core::fsys::native(), &mut s, master.parent().unwrap(), GENERAL).unwrap());
    st.open_send(&mut s);
    st.send.as_mut().unwrap().choose("symbol:user:x", true);
    assert_eq!(st.send(&mut s).unwrap().sent.len(), 1);
    edit(&mut s, |p| p.symbols.iter_mut().find(|s| s.key == "user:x").unwrap().name = "X 2".into());
    edit(&mut s, |p| p.symbols.push(UserSymbol { key: "user:new".into(), name: "New".into(), ..Default::default() }));

    st.open_send(&mut s);
    let d = st.send.as_mut().unwrap();
    let chosen: Vec<(String, Case, bool)> = d.plan.rows.iter().map(|r| (r.name(), r.case, d.is_chosen(r))).collect();
    assert!(chosen.contains(&("symbol:user:x".into(), Case::Newer, true)) && chosen.contains(&("symbol:user:new".into(), Case::New, false)), "{chosen:?}");
    d.show("symbol:user:x");
    let fields = d.shown.clone().unwrap().1.unwrap();
    assert!(fields.iter().any(|f| f.before == Some("X".into()) && f.after == Some("X 2".into())), "the target's value before: {fields:?}");
    d.choose("symbol:nothing", true);
    assert_eq!(d.count(), 1);

    // The project changed since: nothing is sent, the plan is made again.
    edit(&mut s, |p| p.symbols.iter_mut().find(|s| s.key == "user:x").unwrap().name = "X 3".into());
    assert!(st.send(&mut s).is_none() && st.error.is_some() && st.send.is_some());
    let sent = st.send(&mut s).unwrap();
    assert_eq!(sent.sent.iter().map(String::as_str).collect::<Vec<_>>(), ["symbol:user:x"]);
    assert!(st.send.is_none() && st.dialog.is_some(), "back in the sync");
    let name = |key: &str| ProjectFolder::open(&master).unwrap().load().unwrap().project.symbols.iter().find(|s| s.key == key).map(|s| s.name.clone());
    assert_eq!((name("user:x").as_deref(), name("user:new")), (Some("X 3"), None));

    s.undo();
    s.fold_now();
    assert_eq!(name("user:x").as_deref(), Some("X 3"));
    // Back to a state the target had before: not chosen, with a warning once the user chooses it.
    s.fold_now();
    st.open_send(&mut s);
    let d = st.send.as_mut().unwrap();
    let at = d.plan.rows.iter().position(|r| r.name() == "symbol:user:x").unwrap();
    assert!(!d.is_chosen(&d.plan.rows[at]) && d.warnings().is_empty(), "{:?}", d.plan.rows[at]);
    (d.plan.rows[at].case, d.plan.rows[at].row.uncertain) = (Case::Earlier, Some("2026-12-27 ann".into()));
    d.choose("symbol:user:x", true);
    assert_eq!((d.count(), d.warnings().len()), (1, 1));
    drop(s);
    let _ = std::fs::remove_dir_all(dir);
}
