use super::*;

fn attribute(property: u32, value: &str) -> String {
    format!(r#"<Attribute Name="in any language"><Value>{value}</Value><RefSemantic CorrespondingAttributePath="EPLANProperty:{property}"/></Attribute>"#)
}

fn element(role: &str, name: &str, id: &str, inside: &[String]) -> String {
    format!(r#"<InternalElement Name="{name}" ID="{id}">{}<RoleRequirements RefBaseRoleClassPath="EPLANRoleClassLib/{role}"/></InternalElement>"#, inside.concat())
}

fn part(number: &str, pieces: &str, inside: &[String]) -> String {
    element("ArticleReference", number, "", &[&[attribute(PART, number), attribute(QUANTITY, pieces)], inside].concat())
}

fn function(tag: &str, definition: &str, pins: &str, points: &[&str]) -> String {
    let points = points.iter().map(|id| element("ConnPoint", "", id, &[]));
    element("Function", "", "", &[attribute(TAG, tag), attribute(FUNCTION_DEFINITION, definition), attribute(PIN_NAMES, pins)].into_iter().chain(points).collect::<Vec<_>>())
}

fn core(id: &str, color: &str, ends: &[(u32, &str)]) -> String {
    let ends = ends.iter().map(|e| attribute(e.0, e.1));
    element("Connection", "", id, &[attribute(TAG, "=A+-W1"), attribute(CORE, color)].into_iter().chain(ends).collect::<Vec<_>>())
}

fn link(a: &str, b: &str) -> String {
    format!(r#"<InternalLink Name="l" RefPartnerSideA="{a}" RefPartnerSideB="{b}"/>"#)
}

fn export(inside: &[String]) -> Result<Source, String> {
    read(format!("<CAEXFile><InstanceHierarchy>{}</InstanceHierarchy></CAEXFile>", inside.concat()).as_bytes(), "Plan")
}

#[test]
fn devices_parts_and_cards() {
    let terminal = || element("DeviceItem", "=A+-X1", "", &[part("T1", "1", &[function("=A+-X1", "Terminal", "1", &[])])]);
    let card = element("DeviceItem", "=A+-K1", "", &[part("P1", "1", &[function("=A+-K1", "PLC box", "", &[])]), part("P2", "2,5", &[]), part("P3", "", &[])]);
    let source = export(&[terminal(), terminal(), card]).unwrap();
    // Each terminal is one piece of the part of its strip.
    assert_eq!(source.devices["=A+-X1"].parts, [("T1".to_string(), json!(2))]);
    assert_eq!(source.devices["=A+-K1"].parts, [("P1".to_string(), json!(1))]);
    assert_eq!(source.losses.iter().find(|l| l.text.contains("whole number")).map(|l| l.count), Some(2));
    assert_eq!(source.parts.keys().collect::<Vec<_>>(), ["P1", "P2", "P3", "T1"]);
    assert_eq!(source.plc_cards.keys().collect::<Vec<_>>(), ["=A+-K1"]);
    assert!(openecraft_import::output::project(&source).is_ok());
}

#[test]
fn cables_and_connections() {
    let cable = element("DeviceItem", "=A+-W1", "", &[part("C1", "1", &[
        core("c1", "1", &[(SOURCE, "=A+-X1:7:2"), (TARGET, "=A+-K1:1")]),
        core("c2", "GN YE", &[]),
        core("c3", "1", &[]),
    ])]);
    let device = element("DeviceItem", "=A+-K1", "", &[part("P1", "1", &[function("=A+-K1", "Coil", "1;2", &["p1", "p2"])])]);
    let source = export(&[cable, device, link("p1:Point", "p2:Point"), link("c2:SideB", "p2:Point"), link("x:Point", "y:Point")]).unwrap();
    let cable = &source.cables["=A+-W1"];
    assert_eq!((cable.part.as_str(), cable.cores.iter().map(|c| c.name.as_str()).collect::<Vec<_>>()), ("C1", vec!["1", "GN_YE", "1#2"]));
    assert!(!source.devices.contains_key("=A+-W1"));
    // The third core is a spare one.
    assert_eq!(source.raw["eplan:connections"], json!([
        { "from": "=A+-K1:1", "to": "=A+-K1:2" },
        { "from": "=A+-X1:7:2", "to": "=A+-K1:1", "cable": "=A+-W1", "core": "1" },
        { "to": "=A+-K1:2", "cable": "=A+-W1", "core": "GN YE" },
    ]));
    assert!(source.losses.iter().any(|l| l.text.contains("ends are not in the export")));
}

#[test]
fn other_files_are_refused() {
    assert!(read(b"<CAEXFile/>", "").is_err());
    assert!(export(&[element("Function", "", "", &[])]).unwrap_err().contains("no devices"));
}
