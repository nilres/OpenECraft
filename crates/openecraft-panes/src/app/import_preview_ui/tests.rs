use super::*;
use openecraft_core::model::Project;

fn device_list() -> Merger {
    openecraft_formats::importers::mergers().into_iter().find(|m| m.name == "device_list").unwrap()
}

fn preview(session: &Session, csv: &str) -> ImportPreviewUi {
    let mut st = ImportPreviewUi::default();
    st.set_file(device_list(), "devices.csv", csv.as_bytes().to_vec());
    st.texts[0] = "erp".into();
    st.refresh(session);
    st
}

const LIST: &str = "tag;id;description\n-K1;4711;Main contactor\n-F1;4712;Breaker\n";

#[test]
fn new_and_changed_rows_are_ticked_and_applied_as_one_step() {
    let mut session = Session::new(Project::default(), None);
    let mut st = preview(&session, LIST);
    assert!(st.open);
    assert_eq!(st.checked, BTreeSet::from(["-F1".to_string(), "-K1".to_string()]));
    st.checked.remove("-F1");
    let rev = session.history.rev;
    let msg = st.apply(&mut session).unwrap();
    assert!(msg.contains("1 of 2"), "{msg}");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(session.history.log().entries().last().unwrap().txn.command, "import_into");
    assert_eq!(session.prj.devices.get("-K1").unwrap().description, "Main contactor");
    assert!(session.prj.devices.get("-F1").is_none(), "an unticked row is not imported");
    session.undo();
    assert!(session.prj.devices.get("-K1").is_none() && session.prj.foreign_keys.is_empty());
}

#[test]
fn the_preview_follows_the_project_and_keeps_the_ticks() {
    let mut session = Session::new(Project::default(), None);
    let mut st = preview(&session, LIST);
    st.checked.remove("-F1");
    edit_copy(&mut session, "set_device", |prj| {
        prj.devices.entry("-K1".into()).or_default().description = "Main contactor".into();
        prj.sync_device_ids();
        Ok(())
    })
    .unwrap();
    assert!(st.apply(&mut session).is_err(), "a preview of an older project is not applied");
    st.refresh(&session);
    let p = st.proposal.as_ref().unwrap().as_ref().unwrap();
    let k1 = p.rows.iter().find(|r| r.key == "-K1").unwrap();
    assert_eq!((k1.action, k1.records_key), (Action::Unchanged, true), "found by its tag, it gets the ID");
    assert_eq!(st.checked, BTreeSet::from(["-K1".to_string()]), "the untick of -F1 stays");
}

#[test]
fn ambiguous_rows_cannot_be_ticked_and_a_bad_file_says_why() {
    let session = Session::new(Project::default(), None);
    let st = preview(&session, "tag;id\n-K1;1\n-K1;2\n");
    let p = st.proposal.as_ref().unwrap().as_ref().unwrap();
    assert_eq!(p.rows[1].action, Action::Ambiguous);
    assert!(!selectable(&p.rows[1]));
    assert_eq!(st.checked.len(), 1);
    let bad = preview(&session, "name;id\nx;1\n");
    assert!(matches!(bad.proposal, Some(Err(_))));
}

#[test]
fn the_file_is_read_again_only_for_other_parameters() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let mut reg = openecraft_api::Registry::default();
    reg.merger("counted_list", "Counted list", &["csv"], device_list().params, move |bytes, a| {
        counted.fetch_add(1, Ordering::SeqCst);
        (device_list().run)(bytes, a)
    });
    let mut session = Session::new(Project::default(), None);
    let mut st = ImportPreviewUi::default();
    st.set_file(reg.mergers.pop().unwrap(), "devices.csv", LIST.as_bytes().to_vec());
    st.texts[0] = "erp".into();
    st.refresh(&session);
    for tag in ["-K1", "-K2"] {
        edit_copy(&mut session, "set_device", |prj| {
            prj.devices.entry(tag.into()).or_default();
            prj.sync_device_ids();
            Ok(())
        })
        .unwrap();
        st.refresh(&session);
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1, "an edit of the project only matches the records again");
    let p = st.proposal.as_ref().unwrap().as_ref().unwrap();
    assert_eq!(p.rows.iter().find(|r| r.key == "-K1").unwrap().matched, Some(interchange::Matched::Key), "matched against the edited project");
    st.dirty = true;
    st.refresh(&session);
    assert_eq!(calls.load(Ordering::SeqCst), 1, "a parameter committed with the same value reads nothing");
    st.texts[0] = "plm".into();
    assert!(st.apply(&mut session).is_err(), "a parameter typed but not read yet");
    st.dirty = true;
    st.refresh(&session);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(st.proposal.as_ref().unwrap().as_ref().unwrap().system, "plm");
}

#[test]
fn discarding_closes_the_preview() {
    let session = Session::new(Project::default(), None);
    let mut st = preview(&session, LIST);
    st.discard();
    assert!(!st.open && st.source.is_none() && st.checked.is_empty());
}
