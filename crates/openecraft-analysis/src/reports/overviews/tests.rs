use super::*;
use crate::reports::{table, Analysis};
use openecraft_core::parts::Part;
use openecraft_core::sample::demo_project;

fn report(prj: &Project, kind: ReportKind) -> Table {
    table(prj, &Analysis::build(prj), kind)
}

fn cell<'a>(t: &'a Table, row: usize, header: &str) -> &'a str {
    &t.rows[row][t.column(header).unwrap()]
}

#[test]
fn an_empty_project_gives_headers_only() {
    for kind in [ReportKind::AssemblyOverview, ReportKind::PlcCardOverview] {
        let t = report(&Project::default(), kind);
        assert!(!t.headers.is_empty() && t.rows.is_empty(), "{kind:?}: {:?}", t.rows);
    }
}

#[test]
fn the_assembly_overview_lists_the_components_at_any_depth() {
    use openecraft_core::parts::Component;
    let mut prj = demo_project();
    let part = |number: &str, components: &[(&str, f32)]| Part { number: number.into(), description: format!("About {number}"), components: components.iter().map(|(n, q)| Component { number: (*n).into(), quantity: *q }).collect(), ..Default::default() };
    prj.parts.extend([part("SET", &[("INNER", 2.0), ("SCREW", 4.0)]), part("INNER", &[("SCREW", 3.0)]), part("SCREW", &[])]);
    for tag in ["-M1", "-K1"] {
        prj.devices.get_mut(tag).unwrap().parts.push(openecraft_core::model::PartRef { number: "SET".into(), ..Default::default() });
    }
    let t = report(&prj, ReportKind::AssemblyOverview);
    assert_eq!(t.header_texts(), ["Assembly part", "Nesting level", "Part number", "Qty per assembly", "Total quantity", "Description", "Manufacturer", "Order number", "Devices"]);
    let shown: Vec<Vec<&str>> = t.rows.iter().filter(|r| r[0] == "SET").map(|r| [1, 2, 3, 4, 8].map(|c| r[c].as_str()).to_vec()).collect();
    assert_eq!(shown, [["0", "SET", "", "2", "-K1, -M1"], ["1", "INNER", "2", "4", ""], ["2", "SCREW", "6", "12", ""], ["1", "SCREW", "4", "8", ""]]);
    assert!(t.targets.iter().all(Option::is_some));
    // A part without components is no assembly.
    assert!(!t.rows.iter().any(|r| r[0] == "SCREW" || r[0] == "INNER"));
}

#[test]
fn the_plc_card_overview_has_every_card_with_its_use_and_addresses() {
    use openecraft_core::model::plc_hw::{Scheme, Station};
    let mut prj = demo_project();
    let t = report(&prj, ReportKind::PlcCardOverview);
    let tags: Vec<&str> = t.rows.iter().map(|r| r[0].as_str()).collect();
    assert_eq!(tags, plc::cards(&prj));
    let used = plc_hw::used(&prj, "-A1");
    let of = |t: &Table, header: &str| cell(t, t.rows.iter().position(|r| r[0] == "-A1").unwrap(), header).to_string();
    assert!(used.0 > 0 && of(&t, "Inputs used") == used.0.to_string() && !of(&t, "Part number").is_empty() && !of(&t, "Page").is_empty());

    let station = prj.new_id();
    prj.plc.stations.push(Station { id: station, name: "PLC1".into(), ..Default::default() });
    let card = PlcCard { start_byte: 4, station, slot: "2".into(), cpu: true, description: "Inputs of the hall".into(), areas: AddressArea::parse_list("I4:16, I8:8, Q3:8").unwrap(), ..Default::default() };
    prj.plc_cards.insert("-A1".into(), card);
    let t = report(&prj, ReportKind::PlcCardOverview);
    assert_eq!(t.rows[0][0], "-A1", "cards of no station last");
    assert_eq!(["Station", "Slot number", "Role", "Description", "Input bytes", "Output bytes"].map(|h| of(&t, h)), ["PLC1", "2", "CPU", "Inputs of the hall", "4-5, 8", "3"]);
    prj.plc.stations[0].scheme = Scheme::Rockwell;
    assert_eq!(of(&report(&prj, ReportKind::PlcCardOverview), "Input bytes"), "");
}

/// The points of all cards are counted in one pass over the pages, with the result of counting them card by card.
#[test]
fn the_modules_of_all_cards_are_those_of_each_card() {
    for prj in std::iter::once(demo_project()).chain(openecraft_core::sample::EXAMPLES.iter().map(|e| (e.build)())) {
        let cards = plc::cards(&prj);
        let each: Vec<_> = cards.iter().map(|c| plc_hw::card_module(&prj, c)).collect();
        assert_eq!(plc_hw::card_modules(&prj, &cards), each);
    }
}
