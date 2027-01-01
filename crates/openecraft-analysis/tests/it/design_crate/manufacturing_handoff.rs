use openecraft_core::manufacturing::handoff::*;
// uses of the module
use openecraft_core::model::Project;
use openecraft_core::panel::Face;
use openecraft_core::sample::demo_project;

#[test]
fn release_and_changes_after_the_hand_off() {
    let mut prj = demo_project();
    let list = programs(&prj, 0).unwrap();
    let faces: Vec<Option<Face>> = list.iter().map(|p| p.face).collect();
    // The bottom with the hole of the motor cable's gland.
    assert_eq!(faces, vec![Some(Face::Plate), Some(Face::Door), Some(Face::Bottom)]);
    assert_eq!(list[0].name, "CAB1_plate.nc");
    let (job, files) = release(&mut prj, 0, "2026-10-24").unwrap();
    assert_eq!(job.id, "CAB1-1");
    assert_eq!(job.programs.len(), files.len());
    assert_eq!(prj.layout.manufacturing.jobs.len(), 1);
    assert!(changed(&prj).is_empty());
    // Moving a door device changes the door program.
    let it = prj.layout.enclosures[0].items.iter_mut().find(|i| i.face == Face::Door && i.kind == openecraft_core::panel::ItemKind::Device).unwrap();
    it.x += 10.0;
    assert_eq!(changed(&prj), vec![("CAB1-1".to_string(), "CAB1_door.nc".to_string())]);
    let (job2, _) = release(&mut prj, 0, "2026-10-25").unwrap();
    assert_eq!(job2.id, "CAB1-2");
    assert!(changed(&prj).is_empty());
}

#[test]
fn each_leaf_of_a_double_door_is_a_program_of_its_own() {
    let mut prj = demo_project();
    let e = &mut prj.layout.enclosures[0];
    let mut middles: Vec<f32> = e.items.iter().filter(|i| i.face == Face::Door).map(|i| i.x + i.w / 2.0).collect();
    middles.sort_by(f32::total_cmp);
    let joint = (middles[0] + middles[middles.len() - 1]) / 2.0;
    openecraft_core::panel::doors::split(e, Some(joint));
    let list = programs(&prj, 0).unwrap();
    let names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["CAB1_plate.nc", "CAB1_door_left.nc", "CAB1_door_right.nc", "CAB1_bottom.nc"]);
    assert_eq!(list.iter().map(|p| p.leaf).collect::<Vec<_>>(), [None, Some(0), Some(1), None]);
    assert!(list[1].content.contains("DOOR_LEFT") && list[2].content.contains("DOOR_RIGHT"));
    let (job, _) = release(&mut prj, 0, "2026-11-25").unwrap();
    assert_eq!(job.programs.iter().map(|p| p.face.as_str()).collect::<Vec<_>>(), ["plate", "door_left", "door_right", "bottom"]);
}

#[test]
fn packages_and_bars() {
    let mut prj = demo_project();
    prj.layout.manufacturing.bars.push(openecraft_core::manufacturing::CopperBar { name: "L1".into(), enclosure: "+CAB1".into(), width: 20.0, thickness: 5.0, count: 1, segments: vec![300.0], ..Default::default() });
    let list = programs(&prj, 0).unwrap();
    assert_eq!(list.last().unwrap().name, "CAB1_bars.csv");
    let v = package(&prj, None, &list);
    assert_eq!(v["programs"].as_array().unwrap().len(), 4);
    assert_eq!(v["programs"][3]["face"], "bars");
    assert!(v["programs"][0]["content"].as_str().unwrap().contains("G81"));
    assert_eq!(package_all(&prj).unwrap()["programs"], v["programs"]);
    prj.layout.manufacturing.sheet_machine = "nope".into();
    assert!(programs(&prj, 0).is_err());
    let mut empty = Project::default();
    empty.layout.enclosures.push(Default::default());
    assert!(release(&mut empty, 0, "").is_err());
}

#[test]
fn rooms_are_not_machined() {
    let prj = openecraft_core::sample::example("pump_room").unwrap();
    let r = prj.layout.enclosures.iter().position(|e| e.is_room()).unwrap();
    // Its walls, ceiling and floor carry parts, but no program is made for them.
    assert!(!prj.layout.enclosures[r].items.is_empty());
    assert!(programs(&prj, r).unwrap().is_empty());
}

/// The demo with a copy of its enclosure for every name after the first, which its own gets.
fn named(names: &[&str]) -> Project {
    let mut prj = demo_project();
    let first = prj.layout.enclosures[0].clone();
    prj.layout.enclosures = names.iter().enumerate().map(|(i, name)| openecraft_core::panel::Enclosure { id: 9000 + i as u64, name: (*name).into(), ..first.clone() }).collect::<Vec<_>>().into();
    prj
}

/// The files of the package of all enclosures.
fn files(prj: &Project) -> Vec<String> {
    package_all(prj).unwrap()["programs"].as_array().unwrap().iter().map(|p| p["file"].as_str().unwrap().to_string()).collect()
}

#[test]
fn enclosures_whose_names_differ_in_other_characters_alone_get_files_of_their_own() {
    let bar = |enclosure: &str| openecraft_core::manufacturing::CopperBar { name: "L1".into(), enclosure: enclosure.into(), width: 20.0, thickness: 5.0, count: 1, segments: vec![300.0], ..Default::default() };
    for names in [&["+CAB_1", "+CAB/1"][..], &["+cab1", "+CAB1"], &["+控制柜", "+配电柜"], &["+CAB 1", "+CAB_1", "+CAB/1"], &["+CAB1", "+CAB1"]] {
        let mut prj = named(names);
        prj.layout.manufacturing.bars = names.iter().map(|n| bar(n)).collect();
        // Windows tells no upper from lower case.
        let distinct = |of: Vec<String>| of.iter().map(|f| f.to_lowercase()).collect::<std::collections::BTreeSet<_>>().len();
        let all = files(&prj);
        assert_eq!((all.len(), distinct(all.clone())), (4 * names.len(), 4 * names.len()), "{all:?}");
        assert!(!all.iter().any(|f| f.starts_with(['_', '-'])), "{all:?}");
        // The order of the enclosures changes no name.
        let mut turned = prj.clone();
        turned.layout.enclosures = prj.layout.enclosures.iter().rev().cloned().collect::<Vec<_>>().into();
        let sorted = |mut v: Vec<String>| { v.sort(); v };
        assert_eq!(sorted(files(&turned)), sorted(all));
        // The name inside a Heidenhain program too.
        let mut own = openecraft_core::manufacturing::machines::get(&prj, "drill_mill_iso").unwrap();
        (own.id, own.dialect) = ("mill".into(), openecraft_core::manufacturing::Dialect::Heidenhain);
        prj.layout.manufacturing.machines.push(own);
        prj.layout.manufacturing.sheet_machine = "mill".into();
        let pgm: Vec<String> = (0..names.len()).flat_map(|i| programs(&prj, i).unwrap()).filter_map(|p| p.content.lines().next().filter(|l| l.contains("BEGIN PGM")).map(String::from)).collect();
        assert_eq!((pgm.len(), distinct(pgm.clone())), (3 * names.len(), 3 * names.len()), "{pgm:?}");
        let ids: Vec<String> = (0..names.len()).map(|i| release(&mut prj, i, "").unwrap().0.id).collect();
        assert_eq!(distinct(ids.clone()), names.len(), "{ids:?}");
        if names[0] != names[1] {
            assert!(changed(&prj).is_empty());
        }
    }
}

#[test]
fn a_file_name_that_is_its_own_stays_as_it_is() {
    let mut prj = named(&["+CAB_1", "+CAB2", "+S 3)", "+CAB/1"]);
    prj.layout.enclosures[3].items.clear();
    // Nothing is made for +CAB/1, so its name is in nobody's way.
    let before = files(&prj);
    assert_eq!(before.iter().filter(|f| f.ends_with("_plate.nc")).collect::<Vec<_>>(), ["CAB_1_plate.nc", "CAB2_plate.nc", "S_3_plate.nc"]);
    let (job, _) = release(&mut prj, 0, "").unwrap();
    assert_eq!(job.id, "CAB_1-1");
    let mill = openecraft_core::manufacturing::machines::Machine { dialect: openecraft_core::manufacturing::Dialect::Heidenhain, ..openecraft_core::manufacturing::machines::get(&prj, "drill_mill_iso").unwrap() };
    let plan = openecraft_core::manufacturing::strategy::plan(&prj, 2, Face::Plate, &mill, &Default::default());
    assert!(openecraft_core::manufacturing::post::program(&plan, &mill).starts_with("0 BEGIN PGM S_3__PLATE MM"), "as before");
    // A cutout in +CAB/1: both names change, those of the others do not, and the job tells it.
    prj.layout.enclosures[3].items = prj.layout.enclosures[0].items.clone();
    let after = files(&prj);
    assert!(!after.iter().any(|f| f.starts_with("CAB_1_")), "{after:?}");
    assert_eq!(after.iter().filter(|f| before.contains(f)).count(), 6, "{after:?}");
    assert!(changed(&prj).contains(&("CAB_1-1".into(), "CAB_1_plate.nc".into())));
    release(&mut prj, 0, "").unwrap();
    assert!(changed(&prj).is_empty());
}

#[test]
fn a_job_gets_no_number_another_one_has() {
    let mut prj = named(&["+CAB1"]);
    assert_eq!(release(&mut prj, 0, "").unwrap().0.id, "CAB1-1");
    // The job goes with the renamed enclosure, a new one takes the name.
    openecraft_core::ops::rename_enclosure(&mut prj, 0, "+CAB9").unwrap();
    let again = openecraft_core::panel::Enclosure { id: 9100, name: "+CAB1".into(), ..prj.layout.enclosures[0].clone() };
    prj.layout.enclosures.push(again);
    assert_eq!(release(&mut prj, 1, "").unwrap().0.id, "CAB1-2");
}
