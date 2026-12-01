use super::*;
use crate::model::{PageKind, Project};

fn page(function: &str, location: &str) -> Page {
    let mut p = Page::new(1, "3", "", PageKind::Schematic);
    p.function = function.into();
    p.location = location.into();
    p
}

#[test]
fn tags_are_split_into_aspects() {
    let dt = Dt::parse("=A1+CAB1-K1");
    assert_eq!((dt.function.as_str(), dt.location.as_str(), dt.name.as_str()), ("A1", "CAB1", "-K1"));
    assert_eq!(dt.tag(), "=A1+CAB1-K1");
    // Either order, missing aspects, plain names
    assert_eq!(Dt::parse("+CAB1=A1-K1").tag(), "=A1+CAB1-K1");
    assert_eq!(Dt::parse("+CAB1-X1"), Dt { location: "CAB1".into(), name: "-X1".into(), ..Default::default() });
    assert_eq!(Dt::parse("-K1"), Dt { name: "-K1".into(), ..Default::default() });
    assert_eq!(Dt::parse("K1").name, "K1");
    assert_eq!(Dt::parse("=A1.2").function, "A1.2");
    assert_eq!(Dt::parse("=A1").structure(), "=A1");
}

#[test]
fn page_structure_completes_and_shortens_tags() {
    let pg = page("A1", "CAB1");
    assert_eq!(page_full_name(&pg), "=A1+CAB1/3");
    assert_eq!(page_full_name(&page("", "")), "3");
    assert_eq!(complete(&pg, "-K1"), "=A1+CAB1-K1");
    assert_eq!(complete(&pg, "+FIELD-S1"), "=A1+FIELD-S1");
    assert_eq!(complete(&pg, "=B2+X-K1"), "=B2+X-K1");
    assert_eq!(relative(&pg, "=A1+CAB1-K1"), "-K1");
    assert_eq!(relative(&pg, "=A1+FIELD-S1"), "+FIELD-S1");
    assert_eq!(relative(&pg, "=B2+CAB1-K1"), "=B2-K1");
    // Without page structure nothing changes.
    let plain = page("", "");
    assert_eq!(complete(&plain, "-K1"), "-K1");
    assert_eq!(relative(&plain, "=A1-K1"), "=A1-K1");
}

#[test]
fn aspects_are_cleaned() {
    assert_eq!(clean_aspect(" =A1 "), "A1");
    assert_eq!(clean_aspect("+CAB 1"), "CAB1");
    assert_eq!(Dt { location: "CAB1".into(), ..Default::default() }.structure(), "+CAB1");
}

#[test]
fn installation_site_and_product_are_aspects() {
    let dt = Dt::parse("=A1++HALL1+CAB1-U1-K1");
    assert_eq!(
        (dt.function.as_str(), dt.installation.as_str(), dt.location.as_str(), dt.product.as_str(), dt.name.as_str()),
        ("A1", "HALL1", "CAB1", "U1", "-K1")
    );
    assert_eq!(dt.tag(), "=A1++HALL1+CAB1-U1-K1");
    assert_eq!(Dt::parse("+CAB1++HALL1-K1").tag(), "++HALL1+CAB1-K1");
    assert_eq!(Dt::parse("-U1-A2-K1").product, "U1-A2");
    assert_eq!(Dt::parse("++HALL1").structure(), "++HALL1");
    assert_eq!(Dt::parse_structure("=A1-U1-A2").product, "U1-A2");
    assert_eq!(Dt::parse_structure("+CAB1-U1").tag(), "+CAB1-U1");

    let mut pg = page("A1", "CAB1");
    pg.installation = "HALL1".into();
    pg.product = "U1".into();
    assert_eq!(page_full_name(&pg), "=A1++HALL1+CAB1-U1/3");
    assert_eq!(complete(&pg, "-K1"), "=A1++HALL1+CAB1-U1-K1");
    assert_eq!(complete(&pg, "-U2-K1"), "=A1++HALL1+CAB1-U2-K1");
    assert_eq!(relative(&pg, "=A1++HALL1+CAB1-U1-K1"), "-K1");
    assert_eq!(relative(&pg, "=A1++HALL2+CAB1-U1-K1"), "++HALL2-K1");
    assert_eq!(clean_aspect("-U1"), "U1");
    assert_eq!(Aspect::from_key("++"), Some(Aspect::Installation));
    assert_eq!(Aspect::from_key("Product"), Some(Aspect::Product));
}

fn project() -> Project {
    let mut prj = Project::default();
    prj.pages[0].function = "A1".into();
    prj.pages[0].location = "CAB1".into();
    let id = prj.new_id();
    prj.pages[0].symbols.push(crate::model::SymbolInst { id, sym: "coil".into(), tag: "=A1+CAB1-K1".into(), ..Default::default() });
    let id = prj.new_id();
    prj.pages[0].symbols.push(crate::model::SymbolInst { id, sym: "coil".into(), tag: "=A2+CAB1-K1".into(), ..Default::default() });
    let id = prj.new_id();
    prj.cables.push(crate::model::Cable { id, tag: "=A1+CAB1-W1".into(), ..Default::default() });
    let id = prj.new_id();
    prj.pages[0].wires.push(crate::model::Wire { id, cable: "=A1+CAB1-W1".into(), core: "BN".into(), ..Default::default() });
    prj
}

#[test]
fn overview_counts_defined_and_used_identifiers() {
    let mut prj = project();
    prj.structures.define(Aspect::Location, "+FIELD", "Field");
    let rows = overview(&prj);
    let row = |a: Aspect, id: &str| rows.iter().find(|r| r.aspect == a && r.id == id).cloned().unwrap();
    assert_eq!((row(Aspect::Function, "A1").pages, row(Aspect::Function, "A1").devices), (1, 2));
    assert_eq!(row(Aspect::Location, "CAB1").devices, 3);
    assert!(row(Aspect::Location, "FIELD").defined && !row(Aspect::Location, "CAB1").defined);
    assert_eq!(rows[0].aspect, Aspect::Function);

    // Undefined identifiers are only reported once the management is in use.
    assert_eq!(problems(&prj).len(), 3);
    assert!(problems(&prj)[0].contains("=A1"));
    assert_eq!(define_used(&mut prj), 3);
    assert!(problems(&prj).is_empty());
    assert_eq!(remove_unused(&mut prj), 1);
    assert!(prj.structures.entry(Aspect::Location, "FIELD").is_none());
    prj.structures.entries.clear();
    assert!(problems(&prj).is_empty());
}

#[test]
fn identifiers_are_renamed_in_the_whole_project() {
    let mut prj = project();
    prj.structures.define(Aspect::Function, "A1", "Pumps");
    prj.structures.set_work_area(WorkArea { name: "Pumps".into(), filter: Dt { function: "A1".into(), ..Default::default() } });
    assert_eq!(rename(&mut prj, Aspect::Function, "=A1", "P1"), Ok(3));
    assert_eq!(prj.pages[0].function, "P1");
    assert_eq!(prj.all_tags(), vec!["=A2+CAB1-K1".to_string(), "=P1+CAB1-K1".to_string()]);
    assert_eq!(prj.cables[0].tag, "=P1+CAB1-W1");
    assert_eq!(prj.pages[0].wires[0].cable, "=P1+CAB1-W1");
    assert_eq!(prj.structures.entry(Aspect::Function, "P1").unwrap().description, "Pumps");
    assert_eq!(prj.structures.work_areas[0].filter.function, "P1");
    // A tag that exists already stops the rename before anything changes.
    let before = prj.clone();
    assert!(rename(&mut prj, Aspect::Function, "A2", "P1").unwrap_err().contains("=P1+CAB1-K1"));
    assert_eq!(prj, before);
    assert!(rename(&mut prj, Aspect::Function, "A2", "").is_err());
}

#[test]
fn work_areas_filter_pages_and_devices() {
    assert!(matches("", "A1"));
    assert!(matches("A1", "A1") && matches("=A1", "A1.2") && matches("U1", "U1-A3"));
    assert!(!matches("A1", "A10") && !matches("A1", ""));
    assert!(matches("A*", "A10") && matches("*1", "CAB1") && matches("C*B*", "CAB1") && !matches("C*X", "CAB1"));
    let area = WorkArea { name: "Cabinet".into(), filter: Dt { location: "CAB1".into(), ..Default::default() } };
    assert!(area.shows_device("=A1+CAB1-K1") && !area.shows_device("=A1+FIELD-S1") && !area.shows_device("-K1"));
    let mut pg = page("A1", "FIELD");
    assert!(!area.shows_page(&pg));
    pg.kind = PageKind::Report(crate::model::ReportKind::DeviceList.into());
    assert!(area.shows_page(&pg));
}

#[test]
fn templates_set_aspects_and_add_identifiers() {
    let mut s = Structures::default();
    assert_eq!(s.page_aspects(), vec![Aspect::Function, Aspect::Location]);
    let t = template("Machine (example identifiers)").unwrap();
    assert_eq!(apply_template(&mut s, t), 7);
    assert_eq!(apply_template(&mut s, t), 0);
    assert_eq!(s.entry(Aspect::Location, "CAB1").unwrap().description, "Control cabinet");
    apply_template(&mut s, template("All aspects (with product)").unwrap());
    assert_eq!(s.page_aspects(), Aspect::ALL.to_vec());
    // User templates are files of the structure management.
    s.set_work_area(WorkArea { name: "Drives".into(), filter: Dt { function: "DRIVE".into(), ..Default::default() } });
    let file = Structures::from_json(&s.to_json()).unwrap();
    let mut other = Structures::default();
    other.define(Aspect::Location, "CAB1", "Main cabinet");
    assert_eq!(other.merge(&file), 6);
    assert_eq!(other.entry(Aspect::Location, "CAB1").unwrap().description, "Main cabinet");
    assert_eq!(other.work_areas.len(), 1);
    assert!(Structures::from_json("42").is_err());
}

#[test]
fn identifiers_keep_no_blanks_or_separators() {
    assert_eq!(check_identifier(Aspect::Location, " +CAB1 ").unwrap(), "CAB1");
    assert_eq!(check_identifier(Aspect::Function, "PUMP.2").unwrap(), "PUMP.2");
    assert_eq!(check_identifier(Aspect::Product, "U1-A2").unwrap(), "U1-A2");
    for bad in ["has space", "CAB1-X", "A=B", "A/B"] {
        assert!(check_identifier(Aspect::Location, bad).is_err(), "{bad}");
    }
    assert_eq!(check_identifier(Aspect::Location, "").unwrap(), "");
}

#[test]
fn a_page_name_several_pages_share_is_refused_unless_it_is_a_full_name() {
    let mut prj = Project { pages: Vec::new(), ..Default::default() };
    for (id, function, name) in [(1, "A1", "1"), (2, "A2", "1"), (3, "A2", "2")] {
        let mut pg = Page::new(id, name, "", PageKind::Schematic);
        pg.function = function.into();
        prj.pages.push(pg);
    }
    let err = find_page(&prj, "1").unwrap_err();
    assert!(err.contains("=A1/1") && err.contains("=A2/1"), "{err}");
    assert_eq!(find_page(&prj, "=A2/1").unwrap(), Some(1));
    assert_eq!(find_page(&prj, " 2 ").unwrap(), Some(2), "a name only one page has");
    assert_eq!(find_page(&prj, "9").unwrap(), None);
    // A page without structure is named by its full name.
    prj.pages[0].function.clear();
    assert_eq!(find_page(&prj, "1").unwrap(), Some(0));
    // A full name several pages have (two projects without structure merged) is refused.
    prj.pages[1].function.clear();
    let err = find_page(&prj, "1").unwrap_err();
    assert!(err.contains("rename"), "{err}");
}

#[test]
fn functional_assignment_and_other_aspects_are_parsed_in_tag_order() {
    let dt = Dt::parse("==PRD=A1++HALL1+CAB1#S1-U1-K1");
    assert_eq!(
        (dt.assignment.as_str(), dt.function.as_str(), dt.installation.as_str(), dt.location.as_str(), dt.other.as_str(), dt.product.as_str(), dt.name.as_str()),
        ("PRD", "A1", "HALL1", "CAB1", "S1", "U1", "-K1")
    );
    assert_eq!(dt.tag(), "==PRD=A1++HALL1+CAB1#S1-U1-K1");
    assert_eq!(Dt::parse("#S1+CAB1==PRD-K1").tag(), "==PRD+CAB1#S1-K1");
    assert_eq!(Dt::parse("==PRD").structure(), "==PRD");
    assert_eq!(Dt::parse("#S1").structure(), "#S1");
    let mut pg = page("A1", "CAB1");
    pg.assignment = "PRD".into();
    assert_eq!(complete(&pg, "-K1"), "==PRD=A1+CAB1-K1");
    assert_eq!(relative(&pg, "==PRD=A1+CAB1#S1-K1"), "#S1-K1");
    assert_eq!(Aspect::from_key("=="), Some(Aspect::Assignment));
    assert_eq!(Aspect::from_key("other"), Some(Aspect::Other));
    assert_eq!(clean_aspect("#S1"), "S1");
    for bad in ["A#B", "A&B"] {
        assert!(check_identifier(Aspect::Function, bad).is_err(), "{bad}");
    }
    let parts = crate::model::TagParts { other: false, ..Default::default() };
    assert_eq!(parts.apply("==PRD=A1#S1-K1"), "==PRD=A1-K1");
}

#[test]
fn pages_get_the_document_kind_of_their_kind() {
    let mut prj = Project { pages: vec![page("A1", "CAB1"), Page::new(2, "1", "", PageKind::Cover), Page::new(3, "9", "", PageKind::Graphic)], next_id: 10, ..Default::default() };
    assert_eq!(set_document_kinds(&mut prj, true), 2);
    assert_eq!(page_full_name(&prj.pages[0]), "=A1+CAB1&EFS/3");
    assert_eq!(page_full_name(&prj.pages[1]), "&EAA/1");
    assert_eq!(page_full_name(&prj.pages[2]), "9", "graphics have none");
    assert_eq!(find_page(&prj, "=A1+CAB1&EFS/3"), Ok(Some(0)));
    // A kind set by hand stays; new pages get theirs while the project uses them.
    prj.pages[0].document_kind = "EFS1".into();
    assert_eq!(set_document_kinds(&mut prj, true), 0);
    let i = crate::ops::add_page(&mut prj, PageKind::Report(crate::model::ReportKind::TerminalDiagram.into()), 3);
    assert_eq!(prj.pages[i].document_kind, "EMA");
    assert_eq!(set_document_kinds(&mut prj, false), 3);
    assert_eq!(page_full_name(&prj.pages[0]), "=A1+CAB1/3");
    assert_eq!(check_document_kind(" &efs "), Ok("EFS".to_string()));
    assert!(check_document_kind("EF S").is_err());
}

#[test]
fn devices_are_grouped_by_the_type_of_their_part() {
    use crate::parts::Part;
    let mut prj = Project::default();
    prj.parts.push(Part { number: "SIE.3RT2015".into(), type_number: "3RT2015-1BB41".into(), ..Default::default() });
    prj.parts.push(Part { number: "GEN.LAMP".into(), ..Default::default() });
    for (tag, part) in [("-Q1", "SIE.3RT2015"), ("-Q2", "SIE.3RT2015"), ("-P1", "GEN.LAMP")] {
        prj.devices.entry(tag.into()).or_default().parts.push(crate::model::PartRef { number: part.into(), ..Default::default() });
    }
    assert_eq!(type_designation(&prj, "-Q1").as_deref(), Some("%3RT2015-1BB41"));
    assert_eq!(type_designation(&prj, "-P1").as_deref(), Some("%GEN.LAMP"), "a part without type number: its number");
    assert_eq!(type_designation(&prj, "-K9"), None);
    let tags: Vec<String> = ["-K9", "-P1", "-Q1", "-Q2"].map(String::from).to_vec();
    let groups: Vec<(String, usize)> = type_groups(&prj, &tags).into_iter().map(|(t, v)| (t, v.len())).collect();
    assert_eq!(groups, [("%3RT2015-1BB41".to_string(), 2), ("%GEN.LAMP".to_string(), 1), (String::new(), 1)]);
}

#[test]
fn identifiers_with_levels_form_a_tree() {
    assert_eq!(levels(Aspect::Function, "A1.P2.M"), ["A1", "A1.P2", "A1.P2.M"]);
    assert_eq!(levels(Aspect::Product, "U1-A2"), ["U1", "U1-A2"]);
    assert_eq!(levels(Aspect::Function, "A-1"), ["A-1"], "only a product splits at -");
    let st: Vec<(String, String)> = steps("=A1.P2+CAB1").into_iter().map(|s| (s.structure, s.label)).collect();
    assert_eq!(st, [("=A1".into(), "=A1".into()), ("=A1.P2".into(), ".P2".into()), ("=A1.P2+CAB1".into(), "+CAB1".into())]);
    let mut prj = Project { pages: vec![page("A1.P2", "CAB1"), page("A1.P10", "CAB1"), page("A1", "")], ..Default::default() };
    prj.structures.define(Aspect::Function, "A1", "Plant");
    assert_eq!(description(&prj, Aspect::Function, "A1.P2"), "Plant", "taken from the level above");
    prj.pages.push(page("B", ""));
    let rows = overview(&prj);
    let tree: Vec<(usize, String, bool)> = tree_rows(&rows).into_iter().map(|(d, _, id, row)| (d, id, row.is_some())).collect();
    assert_eq!(
        tree,
        [(0, "A1".into(), true), (1, "A1.P2".into(), true), (1, "A1.P10".into(), true), (0, "B".into(), true), (0, "CAB1".into(), true)]
    );
    let prj = Project { pages: vec![page("X.Y", "")], ..Default::default() };
    let tree: Vec<(usize, String, bool)> = tree_rows(&overview(&prj)).into_iter().map(|(d, _, id, row)| (d, id, row.is_some())).collect();
    assert_eq!(tree, [(0, "X".into(), false), (1, "X.Y".into(), true)], "a missing level is a row of its own");
}

#[test]
fn the_sector_templates_use_levels() {
    for name in ["Manufacturing line (stations as levels)", "Power supply system (feeders as levels)", "Building (levels and rooms as locations)"] {
        let t = template(name).unwrap_or_else(|| panic!("{name}"));
        assert!(t.entries.iter().any(|(a, id, _)| levels(*a, id).len() > 1), "{name}");
        for (a, id, _) in t.entries {
            assert_eq!(check_identifier(*a, id).as_deref(), Ok(*id));
            for l in levels(*a, id) {
                assert!(t.entries.iter().any(|(b, other, _)| b == a && *other == l), "{name}: {l} is not defined");
            }
        }
    }
}

#[test]
fn renaming_a_level_renames_the_levels_below() {
    let mut prj = Project { pages: vec![page("A1.P2", "CAB1"), page("A10", "CAB1")], ..Default::default() };
    prj.pages[0].symbols.push(crate::model::SymbolInst { id: 5, sym: "coil".into(), tag: "=A1.P2+CAB1-K1".into(), ..Default::default() });
    prj.structures.define(Aspect::Function, "A1", "Plant");
    prj.structures.define(Aspect::Function, "A1.P2", "Pump 2");
    prj.structures.set_work_area(WorkArea { name: "P2".into(), filter: Dt { function: "A1.P2".into(), ..Default::default() } });
    assert_eq!(rename(&mut prj, Aspect::Function, "A1", "B1"), Ok(2));
    assert_eq!((prj.pages[0].function.as_str(), prj.pages[1].function.as_str()), ("B1.P2", "A10"), "A10 is no level of A1");
    assert_eq!(prj.pages[0].symbols[0].tag, "=B1.P2+CAB1-K1");
    assert_eq!(prj.structures.entry(Aspect::Function, "B1.P2").map(|e| e.description.as_str()), Some("Pump 2"));
    assert!(prj.structures.entry(Aspect::Function, "A1").is_none());
    assert_eq!(prj.structures.work_areas[0].filter.function, "B1.P2");
}
