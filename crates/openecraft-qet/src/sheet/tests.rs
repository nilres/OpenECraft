use crate::*;
use openecraft_core::netlist::Netlist;
use openecraft_import::model::{Function, Graphic};
use openecraft_import::output;

/// A line with a connection point at its upper and its lower end.
fn drawn(name: &str, link: &str, kind: &str, points: [&str; 2]) -> String {
    format!(
        r#"<element name="{name}.elmt"><definition type="element" link_type="{link}" hotspot_x="10" hotspot_y="20">
        <names><name lang="en">{name}</name></names><kindInformations>{kind}</kindInformations>
        <description><line x1="0" y1="-20" x2="0" y2="20" style="line-style:normal;line-weight:normal;filling:none;color:black"/>
        <terminal uuid="{{{name}-a}}" name="{}" x="0" y="-20" orientation="n"/><terminal uuid="{{{name}-b}}" name="{}" x="0" y="20" orientation="s"/></description></definition></element>"#,
        points[0], points[1]
    )
}

fn placed(uuid: &str, name: &str, at: (i32, i32), infos: &[(&str, &str)], more: &str) -> String {
    let infos: String = infos.iter().map(|(k, v)| format!(r#"<elementInformation name="{k}" show="1">{v}</elementInformation>"#)).collect();
    format!(r#"<element uuid="{uuid}" type="embed://import/{name}.elmt" x="{}" y="{}" orientation="0"><elementInformations>{infos}</elementInformations>{more}</element>"#, at.0, at.1)
}

fn conductor(from: (&str, &str), to: (&str, &str), more: &str) -> String {
    format!(r#"<conductor element1="{}" terminal1="{{{}}}" element2="{}" terminal2="{{{}}}" {more}/>"#, from.0, from.1, to.0, to.1)
}

fn project(definitions: &[String], folios: &[(String, String)], more: &str) -> Vec<u8> {
    let folios: String = folios
        .iter()
        .enumerate()
        .map(|(i, (elements, conductors))| format!(r#"<diagram title="Sheet {}" cols="17" colsize="60" rows="8" rowsize="80" displaycols="true"><elements>{elements}</elements><conductors>{conductors}</conductors></diagram>"#, i + 1))
        .collect();
    format!(r#"<project title="Demo" version="0.100">{folios}<collection><category name="import">{}</category></collection>{more}</project>"#, definitions.concat()).into_bytes()
}

/// Each net as the names `element:point` of the elements it joins.
fn nets(src: &Source) -> Vec<Vec<String>> {
    let (project, _) = output::project(src).unwrap();
    let mut out: Vec<Vec<String>> = Netlist::build(&project, true)
        .nets
        .iter()
        .map(|net| {
            let mut points: Vec<String> = net.pins.iter().map(|p| format!("{}:{}", src.pages[p.page].placements[p.sym].id, p.pin)).collect();
            points.sort();
            points
        })
        .filter(|net| net.len() > 1)
        .collect();
    out.sort();
    out
}

fn lost<'a>(src: &'a Source, text: &str) -> Option<&'a Loss> {
    src.losses.iter().find(|l| l.text.starts_with(text))
}

#[test]
fn conductors_join_and_name_their_points() {
    let relay = drawn("relay", "master", r#"<kindInformation name="type">coil</kindInformation>"#, ["A1", "A2"]);
    let elements = placed("k1", "relay", (100, 100), &[("label", "K1"), ("manufacturer", "Acme"), ("manufacturer_reference", "R-24"), ("description", "Relay")], "") + &placed("k2", "relay", (300, 300), &[("label", "K2")], "");
    let wire = conductor(("k1", "relay-b"), ("k2", "relay-a"), r#"num="7" conductor_color="BU" conductor_section="1.5""#);
    let src = read(&project(&[relay], &[(elements, wire)], ""), "x").unwrap();
    assert_eq!(nets(&src), [["k1:1", "k2:0"]]);
    assert_eq!(src.name, "Demo");
    let k1 = &src.pages[0].placements[0];
    assert_eq!((k1.tag.as_str(), &k1.pin_names[..]), ("-K1", &["A1".to_owned(), "A2".to_owned()][..]));
    assert_eq!(src.definitions[&k1.definition].function, Function::Coil);
    let wire = &src.pages[0].wires[0];
    assert_eq!((wire.number.as_str(), wire.color.as_str(), wire.cross_section.as_str()), ("7", "BU", "1.5 mm²"));
    assert_eq!(src.devices["-K1"].parts[0].0, "ACM.R-24");
    assert_eq!(src.parts["ACM.R-24"]["order_number"], "R-24");
}

#[test]
fn a_contact_is_of_the_device_of_its_master() {
    let relay = drawn("relay", "master", r#"<kindInformation name="type">coil</kindInformation>"#, ["A1", "A2"]);
    let contact = drawn("contact", "slave", r#"<kindInformation name="type">simple</kindInformation><kindInformation name="state">NC</kindInformation>"#, ["11", "12"]);
    let elements = placed("k1", "relay", (100, 100), &[("label", "K1")], "") + &placed("c1", "contact", (300, 100), &[], r#"<links_uuids><link_uuid uuid="k1"/></links_uuids>"#);
    let src = read(&project(&[relay, contact], &[(elements, String::new())], ""), "x").unwrap();
    let c1 = &src.pages[0].placements[1];
    assert_eq!(c1.tag, "-K1");
    assert_eq!(src.definitions[&c1.definition].function, Function::Contact(openecraft_core::symbols::ContactKind::Nc));
}

#[test]
fn folio_reports_carry_a_net_to_the_other_folio() {
    let lamp = drawn("lamp", "simple", "", ["1", "2"]);
    let report = |link: &str| {
        format!(r#"<element name="{link}.elmt"><definition type="element" link_type="{link}"><names><name lang="en">{link}</name></names><description><line x1="0" y1="0" x2="10" y2="0"/><terminal uuid="{{{link}-a}}" name="" x="0" y="0" orientation="w"/></description></definition></element>"#)
    };
    let link = |to: &str| format!(r#"<links_uuids><link_uuid uuid="{to}"/></links_uuids>"#);
    let first = (placed("h1", "lamp", (100, 100), &[("label", "H1")], "") + &placed("r1", "next_report", (300, 120), &[], &link("r2")), conductor(("h1", "lamp-b"), ("r1", "next_report-a"), ""));
    let second = (placed("h2", "lamp", (100, 100), &[("label", "H2")], "") + &placed("r2", "previous_report", (300, 80), &[], &link("r1")), conductor(("h2", "lamp-a"), ("r2", "previous_report-a"), ""));
    let src = read(&project(&[lamp, report("next_report"), report("previous_report")], &[first, second], ""), "x").unwrap();
    assert_eq!(nets(&src), [["h1:1", "h2:0", "r1:0", "r2:0"]]);
    assert_eq!(src.pages.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["Sheet 1", "Sheet 2"]);
}

#[test]
fn terminals_without_a_strip_get_that_of_their_label() {
    let terminal = drawn("terminal", "terminal", "", ["", ""]);
    let elements = placed("t1", "terminal", (100, 100), &[("label", "X1:1")], "") + &placed("t2", "terminal", (300, 100), &[("label", "X1:2")], "");
    let src = read(&project(&[terminal], &[(elements, String::new())], ""), "x").unwrap();
    let shown: Vec<_> = src.pages[0].placements.iter().map(|q| (q.tag.as_str(), q.label.as_str())).collect();
    assert_eq!(shown, [("-X1", "1"), ("-X1", "2")]);
    assert!(lost(&src, "terminal without a strip: that of its label taken").is_some());
}

#[test]
fn what_is_not_there_is_told() {
    let lamp = drawn("lamp", "simple", "", ["1", "2"]);
    let elements = placed("h1", "lamp", (100, 100), &[("label", "H1")], "") + &placed("h2", "gone", (300, 100), &[("label", "H2")], r#"<terminals><terminal x="0" y="-20" name="1" id="0" orientation="0"/></terminals>"#);
    let src = read(&project(&[lamp], &[(elements, conductor(("h1", "lamp-a"), ("h9", "lamp-a"), ""))], ""), "x").unwrap();
    assert!(lost(&src, "element whose definition is not in the project").is_some(), "{:?}", src.losses);
    assert!(lost(&src, "conductor to an element that is not there").is_some(), "{:?}", src.losses);
    assert!(src.definitions[&src.pages[0].placements[1].definition].replacement);
    assert!(read(b"<project/>", "x").is_err());
    assert!(read(b"<other/>", "x").is_err());
    assert!(read(b"no xml", "x").is_err());
}

fn single(name: &str, infos: &[(&str, &str)], points: [&str; 2]) -> (String, Vec<u8>) {
    let whole = drawn(name, "simple", "", points);
    let start = whole.find("<definition").unwrap();
    let infos: String = infos.iter().map(|(k, v)| format!(r#"<elementInformation name="{k}">{v}</elementInformation>"#)).collect();
    let text = r#"<dynamic_text x="5" y="0" text_from="UserText" font="Sans,9"><text>24 V</text></dynamic_text><dynamic_text x="5" y="9" text_from="ElementInfo" font="Sans,9"><text>K?</text><info_name>label</info_name></dynamic_text></description>"#;
    let definition = whole[start..].trim_end_matches("</element>").replace("</description>", text).replace("<description>", &format!("<elementInformations>{infos}</elementInformations><description>"));
    (format!("parts/{name}.elmt"), definition.into_bytes())
}

#[test]
fn elements_become_symbols_and_parts() {
    let maker = [("manufacturer", "Acme"), ("manufacturer_reference", "S-1")];
    let files = [single("switch", &maker, ["1", "2"]), single("switch_side", &maker, ["2", "1"]), single("lamp", &[], ["", ""]), ("parts/broken.elmt".into(), b"<definition".to_vec()), ("parts/readme.txt".into(), Vec::new())];
    let src = read_elements(&files, "x").unwrap();
    assert_eq!((src.pages.len(), src.definitions.len()), (0, 3));
    let switch = src.definitions.values().find(|d| d.name == "switch").unwrap();
    assert_eq!(switch.pins.iter().map(|p| (p.name.as_str(), p.at)).collect::<Vec<_>>(), [("1", (0.0, -5.0)), ("2", (0.0, 5.0))]);
    let texts: Vec<_> = switch.graphics.iter().filter_map(|g| if let Graphic::Text { text, .. } = g { Some(text.as_str()) } else { None }).collect();
    assert_eq!(texts, ["24 V"]);
    let part = &src.parts["ACM.S-1"];
    assert_eq!((&part["functions"][0]["pins"], &part["symbol"]), (&"1 2".into(), &switch.key.as_str().into()));
    assert_eq!(lost(&src, "element file that cannot be read").map(|l| l.place.as_str()), Some("parts/broken.elmt"));
    let (project, _) = output::project(&src).unwrap();
    assert_eq!(project.symbols.len(), 3);
    // One file alone is read as well.
    assert_eq!(read(&files[0].1, "x").unwrap().definitions.len(), 1);
}

#[test]
fn several_symbols_with_other_points_say_nothing_of_the_part() {
    let maker = [("manufacturer", "Acme"), ("manufacturer_reference", "S-1")];
    let src = read_elements(&[single("left", &maker, ["1", "2"]), single("right", &maker, ["3", "4"])], "x").unwrap();
    assert!(src.parts["ACM.S-1"].get("functions").is_none());
    assert!(lost(&src, "part with several symbols").is_some());
}

#[test]
fn a_table_runs_on_whatever_its_groups() {
    let table = r#"<diagram title="Folios"><tables><graphics_table uuid="{t}" name="Folios"><model><project_data_base_model><identifier>summary</identifier></project_data_base_model></model></graphics_table></tables></diagram>"#;
    let src = read(format!(r#"<project title="Demo" version="0.100">{table}</project>"#).as_bytes(), "x").unwrap();
    let (project, _) = output::project(&src).unwrap();
    // A page for every group of a table of contents would be a page for every page, its own included, without an end.
    assert_eq!(project.report_blocks.iter().map(|b| (b.kind.as_str(), b.per_group, b.auto)).collect::<Vec<_>>(), [("table_of_contents", false, true)]);
    assert_eq!(project.pages[0].report.as_ref().map(|r| r.block_id), Some(project.report_blocks[0].id));
}
