use super::*;
use crate::document::Document;
use crate::model::{Page, PageKind};
use crate::sample::demo_project;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-rescue-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The demo with an embedded file and a revision, which a project folder keeps in files of their own.
fn project() -> Project {
    let mut prj = demo_project();
    let id = prj.new_id();
    let mut doc = Page::new(id, "8", "Data sheet", PageKind::Document);
    *doc.graphics_mut().document_mut() = Some(Document::new("sheet.pdf", b"%PDF-1.4 test"));
    prj.pages.push(doc);
    prj.normalize();
    prj.sync_device_ids();
    prj.cables[0].length = 77.125;
    crate::revision::add_checkpoint(&mut prj, "R1", "2026-12-28", "Ann", "").unwrap();
    prj.cables[0].length = 78.125;
    prj
}

/// Every file below `dir` that holds the length, with `null` in its place.
fn damage(dir: &Path) {
    for entry in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
        if entry.is_dir() {
            damage(&entry);
        } else if let Ok(text) = std::fs::read_to_string(&entry) {
            if entry.extension().is_some_and(|e| e == "json" || e == "oec") && text.contains("78.125") {
                std::fs::write(&entry, text.replace("78.125", "null")).unwrap();
            }
        }
    }
}

/// The copy of a project that cannot be opened has everything the original has: drawings, embedded files, revisions.
#[test]
fn a_project_that_cannot_be_opened_is_copied_whole() {
    let prj = project();
    for name in ["Plant/Plant.oecproj", "Plant.oec"] {
        let dir = temp_dir(&name.replace('/', "-"));
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        projects::write_new(&path, &prj, &Default::default(), &[]).unwrap();
        let path = if path.is_file() { path } else { std::fs::read_dir(dir.join("Plant")).unwrap().flatten().map(|e| e.path()).find(|p| crate::store::layout::is_manifest(p)).unwrap() };
        // As it opens and is copied before it is damaged.
        let sound = dir.join("Sound.oec");
        projects::write_new(&sound, &projects::peek_path(&path).unwrap().0, &Default::default(), &[]).unwrap();
        let original = projects::peek_path(&sound).unwrap().0.to_json();
        std::fs::remove_file(sound).unwrap();
        damage(&dir);
        let e = projects::peek_path(&path).err().unwrap();
        assert!(e.contains("cables[0].length") && e.contains(&prj.cables[0].tag), "{e}");
        let rescue = Rescue::of_path(&path).unwrap().unwrap();
        assert_eq!(rescue.asked().iter().map(|m| m.path.as_str()).collect::<Vec<_>>(), ["cables[0].length"], "{name}");
        for to in ["Copy.oec", "Copy.oecz"] {
            let to = dir.join(to);
            assert!(rescue.write(&BTreeMap::new(), "Ann", "2026-12-28", &to).unwrap_err().contains("cables[0].length") && !to.exists());
            let lines = rescue.write(&[("cables[0].length".to_string(), Some(78.125))].into(), "Ann", "2026-12-28", &to).unwrap();
            assert_eq!(lines.len(), 1);
            let (mut copy, ..) = projects::peek_path(&to).unwrap();
            assert!(copy.info.properties.remove(crate::model::unreadable::copy::NOTE).unwrap().contains("entered by Ann"));
            let copied = copy.to_json();
            assert!(copied.contains("sheet.pdf") && copy.revisions.len() == 1 && copy.revisions[0].pages.0.len() == prj.revisions[0].pages.0.len());
            for (at, (a, b)) in original.lines().zip(copied.lines()).enumerate() {
                assert_eq!(a, b, "{name} line {at}");
            }
            assert_eq!(original.len(), copied.len());
            assert!(rescue.write(&[("cables[0].length".to_string(), Some(78.125))].into(), "Ann", "", &to).is_err(), "never over a file");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn a_sound_project_and_one_damaged_otherwise_are_no_rescue() {
    let dir = temp_dir("otherwise");
    let path = dir.join("Plant.oec");
    std::fs::write(&path, demo_project().to_json()).unwrap();
    assert!(Rescue::of_path(&path).unwrap().is_none() && Rescue::of_project(&demo_project()).unwrap().is_none());
    std::fs::write(&path, "{ \"pages\": 7 }").unwrap();
    assert!(Rescue::of_path(&path).is_err() && Rescue::of_path(&dir.join("gone.oec")).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

/// A program completes no sign-off with a copy: over a released revision it makes none, a person does; and what it enters for
/// the safety checks is recorded as its change.
#[test]
fn a_copy_of_a_program_leaves_sign_offs_to_a_person() {
    let mut prj = demo_project();
    prj.electrical.supply.voltage = f32::INFINITY;
    let values: Values = [("electrical.supply.voltage".to_string(), Some(400.0))].into();
    let rescue = |prj: &Project| Rescue::of_project(prj).unwrap().unwrap();
    let (copy, _) = rescue(&prj).by_program("MCP".into()).copy(&values, "MCP", "2026-12-28").unwrap();
    let changes = &copy.check_settings.agent_changes;
    assert!(changes.iter().any(|c| c.safety && c.by == "MCP" && c.name.contains("supply.voltage") && c.after == "400.0"), "{changes:?}");
    assert!(rescue(&prj).copy(&values, "Ann", "").unwrap().0.check_settings.agent_changes.is_empty(), "a person");
    // The revision holds a copy of the number.
    prj.electrical.supply.voltage = 400.0;
    prj.pages[0].scale = f32::NAN;
    crate::revision::create(&mut prj, "A", "2026-12-28", "Ann", "", false);
    prj.revisions[0].state = crate::model::revision::State::Released;
    let missing = rescue(&prj);
    assert!(missing.missing().iter().any(|m| m.path.starts_with("revisions[0]")), "{:?}", missing.missing());
    let values: Values = [("pages[0].scale".to_string(), Some(1.0))].into();
    let e = missing.by_program("MCP".into()).copy(&values, "MCP", "").unwrap_err();
    assert!(e.contains("released revision") && e.contains("Rescue copy") && crate::error_kind::kind_of(&e) == ErrorKind::Refused, "{e}");
    assert!(rescue(&prj).copy(&values, "Ann", "").is_ok(), "a person");
}

/// Both a revision and its page got the number, so nothing differs: the revision says that it is not what was released, and
/// its page counts as changed. One under review is a draft again.
#[test]
fn a_revision_with_a_number_put_in_is_no_longer_what_was_released() {
    use crate::model::revision::State;
    let mut prj = demo_project();
    prj.pages[0].scale = f32::NAN;
    let id = prj.pages[0].id;
    crate::revision::create(&mut prj, "A", "2026-12-28", "Bob", "", false);
    for (state, title) in [(State::Released, "released"), (State::InReview, "draft")] {
        prj.revisions[0].state = state;
        let (copy, _) = Rescue::of_project(&prj).unwrap().unwrap().copy(&[("pages[0].scale".to_string(), Some(1.0))].into(), "Ann", "").unwrap();
        let text = crate::revision::status_text(&copy, 0);
        assert!(text.contains(title) && text.contains("numbers replaced") && copy.revisions[0].repaired.lines[0].contains("entered by Ann"), "{text}");
        let changed = crate::revision::pending_since(&copy, 0);
        assert!(changed.len() == 1 && changed[0].page_id == id && changed[0].changes[0].details_text().contains("rescue copy"), "{changed:?}");
        let again = Project::read_json(&copy.checked_json().unwrap()).unwrap();
        assert_eq!(again.revisions[0].repaired, copy.revisions[0].repaired);
    }
}

/// Changes that wait in the journal of a folder come along, and one that does not fit is named.
#[test]
fn the_changes_in_the_journal_come_along() {
    use crate::engine::{ClientId, Op, Origin, PropRef, Txn, TypedOp, Value};
    use crate::store::journal::{FolderSink, Journal};
    let dir = temp_dir("journal");
    let manifest = dir.join("Plant/Plant.oecproj");
    let mut prj = project();
    prj.pages[3].locked = true;
    projects::write_new(&manifest, &prj, &Default::default(), &[]).unwrap();
    let stored = projects::peek_path(&manifest).unwrap().0;
    let page = |at: usize, before: &str, after: &str| Op::Typed(TypedOp::SetProp { object: stored.pages[at].id, page: stored.pages[at].id, prop: PropRef::PageName, before: Value::Text(before.into()), after: Value::Text(after.into()) });
    let mut journal = Journal::inline(FolderSink::new(crate::fsys::native(), &dir.join("Plant")), 1, "s", crate::store::journal::folded_seq(&crate::fsys::Native, &dir.join("Plant")).unwrap());
    for op in [page(1, &stored.pages[1].name, "Journaled"), page(2, "Other than there", "Lost"), page(3, &stored.pages[3].name, "Of a released page")] {
        journal.record(&Txn::new(ClientId(1), Origin::Editor, "rename_page", 1, vec![op])).unwrap();
    }
    drop(journal);
    let waits = page(4, "Before", "Undecided");
    let Op::Typed(waits) = waits else { unreachable!() };
    let step = crate::engine::replay::LeftOut { command: "rename_page".into(), author: String::new(), reason: "It waits for you".into(), ops: vec![waits.clone()] };
    undecided::add(&crate::fsys::Native, &dir.join("Plant"), &[crate::engine::replay::Conflict::left_out(1, 0, waits, step)]).unwrap();
    damage(&dir);
    let rescue = Rescue::of_path(&manifest).unwrap().unwrap();
    let (copy, lines) = rescue.copy(&[("cables[0].length".to_string(), Some(78.125))].into(), "Ann", "").unwrap();
    assert_eq!((copy.pages[1].name.as_str(), &copy.pages[2].name), ("Journaled", &stored.pages[2].name));
    assert_eq!([3, 4].map(|i| &copy.pages[i].name), [3, 4].map(|i| &stored.pages[i].name), "released, and not decided");
    assert!(["are released", "It waits for you"].iter().all(|why| lines.iter().any(|l| l.contains("the step rename_page") && l.contains(why))), "{lines:?}");
    let note = &copy.info.properties[NOTE];
    assert!(lines.iter().any(|l| l.starts_with("1 changes of the operation journal")) && lines.iter().any(|l| l.contains("Not in the copy")) && lines.iter().all(|l| note.contains(l.as_str())), "{lines:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A step on the damaged part itself comes along as opening the folder takes it, and one that does not fit names the part and
/// what it changed.
#[test]
fn the_steps_of_the_damaged_part_come_along() {
    use crate::engine::{ClientId, Op, Origin, Txn, TypedOp};
    use crate::store::journal::{FolderSink, Journal};
    let dir = temp_dir("journal-part");
    let manifest = dir.join("Plant/Plant.oecproj");
    projects::write_new(&manifest, &project(), &Default::default(), &[]).unwrap();
    let mut damaged = projects::peek_path(&manifest).unwrap().0;
    let line = crate::parts::Prim2d::Line { a: [0.0; 2], b: [1.0, f32::INFINITY] };
    damaged.parts[0].model_2d = Some(crate::parts::Shared::new(crate::parts::Model2d { prims: vec![line], ..Default::default() }));
    let step = |from: &crate::model::Part, set: &dyn Fn(&mut crate::model::Part)| {
        let mut to = from.clone();
        set(&mut to);
        (to.clone(), Op::Typed(TypedOp::PartRow { at: 0, before: Some(Box::new(from.clone())), after: Some(Box::new(to)) }))
    };
    let (wider, width) = step(&damaged.parts[0], &|p| p.width = 61.0);
    let (_, depth) = step(&wider, &|p| p.depth = 62.0);
    let other = crate::model::Part { description: "Never there".into(), ..damaged.parts[0].clone() };
    let (_, lost) = step(&other, &|p| p.height = 63.0);
    let folder = dir.join("Plant");
    let mut journal = Journal::inline(FolderSink::new(crate::fsys::native(), &folder), 1, "s", crate::store::journal::folded_seq(&crate::fsys::Native, &folder).unwrap());
    // As an undo: a step that brings such a number is refused, here it stood in the file before.
    for op in [width, depth, lost] {
        journal.record(&Txn::new(ClientId(1), Origin::Editor, "undo", 1, vec![op])).unwrap();
    }
    drop(journal);
    let rescue = Rescue { folder: Some(manifest), ..Rescue::of_project(&damaged).unwrap().unwrap() };
    let (copy, lines) = rescue.copy(&Values::new(), "Ann", "").unwrap();
    assert_eq!((copy.parts[0].width, copy.parts[0].depth), (61.0, 62.0), "{lines:?}");
    assert!(crate::finite::first_not_finite(&copy).is_none());
    let left: Vec<&String> = lines.iter().filter(|l| l.starts_with("Not in the copy")).collect();
    assert!(left.len() == 1 && left[0].contains(&copy.parts[0].number) && left[0].contains("height"), "{left:?}");
    let _ = std::fs::remove_dir_all(dir);
}
