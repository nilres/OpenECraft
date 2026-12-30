use super::*;
use crate::reports::{bom_groups, table, Analysis};
use openecraft_core::model::plc_hw::AddressArea;
use openecraft_core::sample::{demo_project, EXAMPLES};

fn report(prj: &Project, kind: ReportKind) -> Table {
    table(prj, &Analysis::build(prj), kind)
}

fn cell<'a>(t: &'a Table, row: usize, header: &str) -> &'a str {
    &t.rows[row][t.column(header).unwrap()]
}

#[test]
fn the_parts_list_has_the_lines_the_bill_of_materials_sums() {
    let mut most = 0;
    for prj in EXAMPLES.iter().map(|e| (e.build)()).chain([demo_project()]) {
        let an = Analysis::build(&prj);
        let t = table(&prj, &an, ReportKind::DevicePartsList);
        let mut sums: BTreeMap<String, f32> = BTreeMap::new();
        for u in used_parts(&prj, &an.index, &an.wiring, &an.ends, &an.connections).into_iter().filter(|u| u.within.is_empty()) {
            *sums.entry(u.part).or_default() += u.quantity;
        }
        let groups = bom_groups(&prj, &an.index, &an.wiring, &an.ends, &an.connections);
        assert_eq!(sums.keys().collect::<Vec<_>>(), groups.keys().collect::<Vec<_>>());
        assert!(groups.iter().all(|(part, g)| (g.qty - sums[part]).abs() < 0.01));
        assert!(t.rows.len() >= groups.len() && t.targets.len() == t.rows.len());
        most = most.max(t.rows.len() - groups.len());
    }
    assert!(most > 10, "nothing is summed");
}

#[test]
fn the_parts_list_shows_the_components_of_an_assembly_below_it() {
    use openecraft_core::parts::{Component, PartRef};
    let mut prj = demo_project();
    prj.parts.push(Part { number: "SET".into(), supplier: "Shop".into(), components: vec![Component { number: "SCREW".into(), quantity: 4.0, ..Default::default() }], ..Default::default() });
    let tag = prj.devices.keys().next().unwrap().clone();
    prj.devices.get_mut(&tag).unwrap().parts = vec![PartRef { number: "SET".into(), count: 2, ..Default::default() }];
    let t = report(&prj, ReportKind::DevicePartsList);
    assert_eq!(t.header_texts(), ["Device tag", "Qty", "Unit", "Part number", "Type number", "Manufacturer", "Order number", "Supplier", "Description", "Assembly"]);
    let i = t.rows.iter().position(|r| r[3] == "SET").unwrap();
    assert_eq!((cell(&t, i, "Device tag"), cell(&t, i, "Qty"), cell(&t, i, "Supplier"), cell(&t, i, "Assembly")), (tag.as_str(), "2", "Shop", ""));
    assert_eq!((cell(&t, i + 1, "Part number"), cell(&t, i + 1, "Qty"), cell(&t, i + 1, "Assembly")), ("SCREW", "8", "SET"));
    assert_eq!(cell(&t, i + 1, "Description"), "(part not in project – synchronize parts)");
}

#[test]
fn companies_come_by_role_and_parts_without_one_last() {
    use openecraft_core::parts::PartRef;
    let mut prj = Project { pages: demo_project().pages, ..Default::default() };
    let part = |number: &str, manufacturer: &str, supplier: &str| Part { number: number.into(), manufacturer: manufacturer.into(), supplier: supplier.into(), ..Default::default() };
    prj.parts = vec![part("A", "Acme", "Shop"), part("B", "Acme", ""), part("C", "", "Shop"), part("D", "Unused", "Unused")];
    let tag = Analysis::build(&prj).index.sorted_tags()[0].clone();
    prj.devices.entry(tag).or_default().parts = ["A", "B", "C"].map(|n| PartRef { number: n.into(), count: 1, ..Default::default() }).to_vec();
    let t = report(&prj, ReportKind::PartCompanies);
    assert_eq!(t.header_texts(), ["Role", "Company", "Parts", "Part numbers"]);
    // Without the marker material, which every project has.
    let rows: Vec<_> = t.rows.iter().filter(|r| !r[1].starts_with("Generic")).cloned().collect();
    assert_eq!(rows, [["Manufacturer", "Acme", "2", "A, B"], ["Manufacturer", "", "1", "C"], ["Supplier", "Shop", "2", "A, C"], ["Supplier", "", "1", "B"]]);
}

#[test]
fn the_plug_overview_counts_the_pins_of_the_plug_diagram() {
    let mut plugs = 0;
    for prj in EXAMPLES.iter().map(|e| (e.build)()) {
        let an = Analysis::build(&prj);
        let t = table(&prj, &an, ReportKind::PlugOverview);
        assert_eq!(t.header_texts(), ["Plug", "Description", "Pins", "Connected", "Unused", "Counterpart", "Parts", "Pages"]);
        let diagram = table(&prj, &an, ReportKind::PlugDiagram);
        for (i, r) in t.rows.iter().enumerate() {
            let pins: Vec<_> = diagram.rows.iter().filter(|d| d[0] == r[0]).collect();
            assert_eq!(cell(&t, i, "Pins"), pins.len().to_string());
            assert_eq!(cell(&t, i, "Connected"), pins.iter().filter(|d| !d[2].is_empty() || !d[3].is_empty()).count().to_string());
            assert!(!cell(&t, i, "Pages").is_empty());
        }
        plugs += t.rows.len();
    }
    assert!(plugs > 0);
}

#[test]
fn the_symbol_overview_counts_every_symbol() {
    let prj = demo_project();
    let t = report(&prj, ReportKind::SymbolOverview);
    assert_eq!(t.header_texts(), ["Symbol", "Key", "Category", "Library", "Count", "Pages"]);
    let count: usize = (0..t.rows.len()).map(|i| cell(&t, i, "Count").parse::<usize>().unwrap()).sum();
    assert_eq!(count, prj.pages.iter().map(|p| p.symbols.len()).sum::<usize>());
    let (page, id) = t.targets[0].unwrap();
    assert!(prj.pages[page].symbols.iter().any(|s| s.id == id && s.sym == t.rows[0][1]));
}

#[test]
fn the_forms_documentation_names_the_pages_of_each_form() {
    let mut prj = demo_project();
    prj.forms.title_blocks.push(forms::Form { name: "Ours".into(), ..Default::default() });
    let kind = ReportId::from(ReportKind::DeviceList);
    prj.forms.schemes.push(forms::ReportScheme { name: "Workshop".into(), kind, form: forms::ReportForm { title: "For the workshop".into(), ..Default::default() } });
    prj.forms.report_defs.push(forms::ReportDef { name: "mine".into(), title: "Mine".into(), ..Default::default() });
    let mut page = Page::new(prj.new_id(), "R1", "", PageKind::Report(kind));
    page.title_block = "Ours".into();
    page.report = Some(report_blocks::ReportPart { scheme: "Workshop".into(), ..Default::default() });
    prj.pages.push(page);
    let t = report(&prj, ReportKind::FormsOverview);
    assert_eq!(t.header_texts(), ["Type", "Name", "Report", "Title", "Drawn", "Pages"]);
    let row = |name: &str| t.rows.iter().find(|r| r[1] == name).unwrap_or_else(|| panic!("{name}: {:?}", t.rows));
    assert_eq!(row("Ours"), &["Title block", "Ours", "", "", "Yes", "R1"]);
    assert_eq!(row("Workshop"), &["Report scheme", "Workshop", "Device list", "For the workshop", "No", "R1"]);
    assert_eq!(row("mine"), &["Report definition", "mine", "", "Mine", "No", ""]);
}

#[test]
fn the_plot_frame_documentation_lists_the_frames_of_the_pages_and_the_project() {
    let mut prj = demo_project();
    prj.forms.frames.push(frame::PlotFrame { name: "Ours".into(), columns: 7, rows: 3, ..frame::builtin()[0].clone() });
    prj.pages[0].frame = "Ours".into();
    let t = report(&prj, ReportKind::FrameOverview);
    assert_eq!(t.header_texts(), ["Plot frame", "Format", "Columns", "Rows", "Column numbering", "Title block", "Pages"]);
    let i = t.rows.iter().position(|r| r[0] == "Ours").unwrap();
    assert_eq!((cell(&t, i, "Columns"), cell(&t, i, "Rows"), cell(&t, i, "Pages")), ("7", "3", prj.pages[0].name.as_str()));
    let pages: usize = (0..t.rows.len()).map(|i| cell(&t, i, "Pages").split(", ").filter(|p| !p.is_empty()).count()).sum();
    assert_eq!(pages, prj.pages.len());
}

#[test]
fn the_options_overview_keeps_the_options_switched_off() {
    let mut prj = demo_project();
    options::define(&mut prj, "Heater", "Heating of the cabinet", "").unwrap();
    let (page, symbol) = (prj.pages[0].id, prj.pages[1].symbols[0].id);
    options::assign(&mut prj, "Heater", &[page, symbol]).unwrap();
    let t = report(&prj, ReportKind::OptionsOverview);
    assert_eq!(t.header_texts(), ["Option", "Description", "Condition", "Active", "Pages", "Elements"]);
    assert_eq!(t.rows, [["Heater", "Heating of the cabinet", "", "Yes", "1", "1"]]);
    options::set_active(&mut prj, "Heater", false).unwrap();
    let t = report(&prj, ReportKind::OptionsOverview);
    assert_eq!(t.rows, [["Heater", "Heating of the cabinet", "", "No", "1", "1"]]);
}

#[test]
fn an_empty_project_gives_headers_only() {
    let prj = Project::default();
    for kind in [ReportKind::DevicePartsList, ReportKind::PartCompanies, ReportKind::PlugOverview, ReportKind::SymbolOverview, ReportKind::OptionsOverview, ReportKind::AssemblyOverview, ReportKind::PlcCardOverview, ReportKind::PlacedMacros] {
        let t = report(&prj, kind);
        assert!(!t.headers.is_empty() && t.rows.is_empty(), "{kind:?}: {:?}", t.rows);
    }
}

#[test]
fn the_assembly_overview_lists_the_components_at_any_depth() {
    use openecraft_core::parts::Component;
    let mut prj = demo_project();
    let part = |number: &str, components: &[(&str, f32)]| Part { number: number.into(), description: format!("About {number}"), components: components.iter().map(|(n, q)| Component { number: (*n).into(), quantity: *q, ..Default::default() }).collect(), ..Default::default() };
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
    assert_eq!(["Station", "Slot", "Role", "Description", "Input bytes", "Output bytes"].map(|h| of(&t, h)), ["PLC1", "2", "CPU", "Inputs of the hall", "4-5, 8", "3"]);
    prj.plc.stations[0].scheme = Scheme::Rockwell;
    assert_eq!(of(&report(&prj, ReportKind::PlcCardOverview), "Input bytes"), "");
}

#[test]
fn the_placed_macros_come_with_their_values_and_their_value_set() {
    let values = |of: &[(&str, &str)]| -> BTreeMap<String, String> { of.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() };
    let mut prj = demo_project();
    let i = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let symbol = prj.pages[i].symbols[0].id;
    let placed = |id: u64, name: &str, variant: &str, v: &[(&str, &str)]| openecraft_core::model::macro_box::MacroBox { id, name: name.into(), variant: variant.into(), values: values(v), items: vec![symbol], ..Default::default() };
    prj.pages[i].macro_boxes = vec![placed(900_001, "Pump", "B", &[("KW", "1.5")]), placed(900_002, "Fan", "", &[("KW", "2"), ("U", "400")]), placed(900_003, "Pump", "", &[("KW", "7")])];
    // A box holds the version and the description of its macro.
    prj.pages[i].macro_boxes[1].data.version = "1.2".into();
    prj.pages[i].macro_boxes[1].description = "Axial fan".into();
    // The project keeps the macros with parameters, no others.
    let sets = vec![openecraft_core::macros::ValueSet { name: "Small".into(), values: values(&[("KW", "1.5")]) }];
    prj.component_classes.push(openecraft_core::macros::Macro { name: "Pump".into(), description: "Pump drive".into(), value_sets: sets, ..Default::default() }.into());
    let t = report(&prj, ReportKind::PlacedMacros);
    let page = prj.pages[i].name.as_str();
    assert_eq!(t.header_texts(), ["Macro", "Description", "Variant", "Version", "Value set", "Values", "Page"]);
    assert_eq!(t.rows, [["Fan", "Axial fan", "", "1.2", "", "KW=2; U=400", page], ["Pump", "Pump drive", "B", "", "Small", "KW=1.5", page], ["Pump", "Pump drive", "", "", "", "KW=7", page]]);
    assert!(t.targets.iter().all(|t| *t == Some((i, symbol))));
}

#[test]
fn the_title_page_has_the_data_of_the_project_and_no_settings() {
    let mut prj = demo_project();
    let set = |prj: &mut Project, key: &str, value: &str| properties::set(prj, &Object::Project, key, value).unwrap();
    set(&mut prj, "project.customer", "ACME");
    set(&mut prj, "project.mains_voltage", "400");
    set(&mut prj, "project.min_text_height", "2.5");
    prj.info.properties.insert("Hall".into(), "7".into());
    let t = report(&prj, ReportKind::TitlePage);
    assert_eq!(t.header_texts(), ["Property", "Value"]);
    let of = |name: &str| t.rows.iter().find(|r| r[0] == name).map(|r| r[1].as_str());
    assert_eq!((of("Project name"), of("Customer"), of("Hall")), (Some(prj.info.name.as_str()), Some("ACME"), Some("7")));
    assert_eq!(of("Number of pages"), Some(prj.pages.len().to_string().as_str()));
    assert!(t.rows.iter().any(|r| r[1] == "400 V"), "with its unit: {:?}", t.rows);
    assert!(t.rows.iter().all(|r| !r[1].trim().is_empty() && !r[1].starts_with("2.5")), "no setting: {:?}", t.rows);
    // What the examples show: data of the project alone.
    let names: BTreeSet<String> = EXAMPLES.iter().map(|e| (e.build)()).flat_map(|p| report(&p, ReportKind::TitlePage).rows).map(|r| r[0].clone()).collect();
    let shown = ["Company", "Created by", "Date", "Number of cables", "Number of devices", "Number of pages", "Project description", "Project name", "Project revision"];
    assert_eq!(names.iter().map(String::as_str).collect::<Vec<_>>(), shown);
}
