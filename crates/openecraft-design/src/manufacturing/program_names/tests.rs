use super::*;
use crate::panel::{Enclosure, Face};

fn project() -> Project {
    let mut prj = Project::default();
    prj.info.name = "Pump station".into();
    prj.info.revision = "B".into();
    prj.layout.enclosures = vec!["+CAB1", "+CAB2"].into_iter().map(|n| Enclosure { name: n.into(), ..Default::default() }).collect::<Vec<_>>().into();
    prj
}

fn machine(format: &str) -> Machine {
    Machine { program_name: format.into(), ..machines::builtin().remove(0) }
}

fn sheet(face: Face) -> Option<Sheet> {
    Some(face.into())
}

#[test]
fn a_name_follows_the_format_of_the_machine() {
    let prj = project();
    let named = |format: &str, enc: usize, face: Face| name(&prj, enc, sheet(face), &machine(format));
    assert_eq!(named("", 0, Face::Plate), "CAB1_plate");
    assert_eq!(named("{project}-{revision}-{enclosure}-{sheet}", 1, Face::Door), "Pump_station-B-CAB2-door");
    let door = sheets(&prj.layout.enclosures[0]).iter().position(|s| s.face == Face::Door).unwrap() + 1;
    assert_eq!(named("{enclosure_number:2}{number:2}", 1, Face::Door), format!("02{door:02}"));
    assert_eq!(named("{enclosure_number}{number}", 0, Face::Door), format!("1{door}"));
    // The copper bars come after the sheets.
    let bars = sheets(&prj.layout.enclosures[0]).len() + 1;
    assert_eq!(name(&prj, 0, None, &machine("")), "CAB1_bars");
    assert_eq!(name(&prj, 0, None, &machine("P{enclosure_number}{number:3}")), format!("P1{bars:03}"));
}

#[test]
fn a_format_that_gives_one_name_twice_or_no_file_name_is_refused() {
    for good in ["", "  ", "{enclosure}_{sheet}", "{enclosure_number}{number:4}", "{project} {enclosure} {number}"] {
        assert_eq!(check(&machine(good)), Ok(()), "{good}");
    }
    for bad in ["program", "{enclosure}", "{sheet}", "{enclosure}{sheet", "{enclosure}sheet}", "{enclosure}{sheet}{date}", "{enclosure:3}{sheet}", "{enclosure}{number:x}", "{enclosure}{number:99}", "{enclosure}/{sheet}", "{enclosure}{sheet}?", "{}{enclosure}{sheet}"] {
        assert!(check(&machine(bad)).is_err(), "{bad}");
        assert_eq!(name(&project(), 0, sheet(Face::Plate), &machine(bad)), "CAB1_plate", "{bad}");
    }
}

#[test]
fn the_formats_of_two_machines_never_give_one_name() {
    let mut prj = project();
    let all = sheets(&prj.layout.enclosures[0]);
    let door = all.iter().position(|s| s.face == Face::Door).unwrap() + 1;
    let (last, n) = (all.last().unwrap(), all.len());
    // The text of one format is the number of the other.
    let long = Machine { id: "long".into(), ..machine(&format!("{{enclosure_number}}{}{{number}}", door)) };
    let short = Machine { id: "short".into(), ..machine(&format!("{{enclosure_number}}{{number}}{n}")) };
    prj.layout.manufacturing.machines = vec![long.clone(), short.clone()];
    prj.layout.manufacturing.sheet_machine = "short".into();
    prj.layout.manufacturing.face_machines.insert(last.face.key().to_string(), "long".into());
    let first = name(&prj, 0, sheet(Face::Door), &short);
    assert_eq!(first, format!("1{door}{n}"));
    assert_eq!(name(&prj, 0, Some(*last), &long), format!("{first}_{}", last.face.key()));
}
