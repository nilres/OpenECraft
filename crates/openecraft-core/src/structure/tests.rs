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
    for bad in ["has space", "CAB1-X", "A=B", "A/B", "R&D", "A#1"] {
        assert!(check_identifier(Aspect::Location, bad).is_err(), "{bad}");
    }
    assert_eq!(check_identifier(Aspect::Location, "").unwrap(), "");
}

fn document() -> &'static PageAspectKind {
    page_aspect("document").unwrap()
}

/// A project with the pages `=F1+MC&EFS/1`, `=F1+MC&EFS/2` and `&EMA/3`.
fn documented() -> Project {
    let mut prj = Project::default();
    prj.pages.clear();
    for (i, (f, l, kind)) in [("F1", "MC", "EFS"), ("F1", "MC", "EFS"), ("", "", "EMA")].into_iter().enumerate() {
        let mut pg = Page::new(i as u64 + 1, &(i + 1).to_string(), "", PageKind::Schematic);
        (pg.function, pg.location) = (f.into(), l.into());
        pg.designation.insert("document".into(), kind.into());
        prj.pages.push(pg);
    }
    prj
}

#[test]
fn the_document_kind_is_part_of_the_page_designation_only() {
    let prj = documented();
    let pg = &prj.pages[0];
    assert_eq!((page_aspect("&"), page_aspect("Document")), (Some(document()), Some(document())));
    assert_eq!(page_structure(pg), "=F1+MC");
    assert_eq!(page_designation(pg), "=F1+MC&EFS");
    assert_eq!(page_full_name(pg), "=F1+MC&EFS/1");
    assert_eq!(page_full_name(&prj.pages[2]), "&EMA/3");
    // Devices placed on the page inherit the structure, not the document kind.
    assert_eq!(complete(pg, "-K1"), "=F1+MC-K1");
    assert_eq!(relative(pg, "=F1+MC-K1"), "-K1");
    // Pages are found by their full name, then by their number.
    assert_eq!((find_page(&prj, "&EMA/3"), find_page(&prj, "=F1+MC&EFS/2"), find_page(&prj, "2"), find_page(&prj, "&EFS/2")), (Ok(Some(2)), Ok(Some(1)), Ok(Some(1)), Ok(None)));
}

#[test]
fn designations_are_parsed_and_matched() {
    let prj = documented();
    let (dt, codes) = parse_designation("=F1+MC&EFS").unwrap();
    assert_eq!((dt.structure(), codes.get("document").map(String::as_str)), ("=F1+MC".to_string(), Some("EFS")));
    let (dt, codes) = parse_designation("&EMA").unwrap();
    assert!(dt.structure().is_empty());
    assert_eq!(codes["document"], "EMA");
    let pick = |s: &str| {
        let (dt, codes) = parse_designation(s).unwrap();
        (0..prj.pages.len()).filter(|&i| page_matches(&prj.pages[i], &dt, &codes)).collect::<Vec<_>>()
    };
    assert_eq!((pick("&EFS"), pick("=F1"), pick("&EMA"), pick("+MC&EMA")), (vec![0, 1], vec![0, 1], vec![2], vec![]));
    assert!(parse_designation("3").is_none() && parse_designation("&EFS/3").is_none());
}

#[test]
fn codes_keep_no_blanks_or_signs() {
    assert_eq!(check_code(document(), " &EFS ").unwrap(), "EFS");
    assert_eq!(check_code(document(), "").unwrap(), "");
    for bad in ["E FS", "E-F", "E+F", "E&F", "E/F", "E#F"] {
        assert!(check_code(document(), bad).is_err(), "{bad}");
    }
}

#[test]
fn codes_are_defined_in_the_order_of_the_pages() {
    let mut s = Structures::default();
    s.define_code("document", "EFS", "Circuit diagrams", None);
    s.define_code("document", "EMA", "Terminal diagrams", None);
    s.define_code("document", "EAA", "Cover", Some("EFS"));
    let order = |s: &Structures| s.page_aspect("document").unwrap().entries.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
    assert_eq!(order(&s), ["EAA", "EFS", "EMA"]);
    assert!(s.move_code("document", "EMA", Some("EFS")));
    assert_eq!(order(&s), ["EAA", "EMA", "EFS"]);
    assert!(s.move_code("document", "EAA", None));
    assert_eq!(order(&s), ["EMA", "EFS", "EAA"]);
    assert_eq!((s.code_rank("document", "EFS"), s.code_rank("document", "XYZ")), (1, usize::MAX));
    s.define_code("document", "EFS", "Schematics", None);
    assert_eq!(s.code_description("document", "EFS"), "Schematics");
    assert!(s.remove_code("document", "EFS") && !s.remove_code("document", "EFS"));
    assert_eq!(s.aspect_keys(), ["function", "location", "document"]);
    // Page aspects of other versions are kept, in the order of a designation.
    s.page_aspects.insert(0, PageAspect { key: "future".into(), ..Default::default() });
    let file = Structures::from_json(&s.to_json()).unwrap();
    assert_eq!(file.page_aspects.len(), 2);
}

#[test]
fn templates_bring_code_lists() {
    let mut s = Structures::default();
    let t = template("Document kinds IEC 61355-1 (DCC, examples)").unwrap();
    assert_eq!(apply_template(&mut s, t), 5);
    assert_eq!(s.page_aspects(), vec![Aspect::Function, Aspect::Location], "the aspects stay");
    let p = s.page_aspect("document").unwrap();
    assert_eq!((p.scheme.as_str(), p.entries[0].id.as_str(), p.entries[2].description.as_str()), ("IEC 61355-1 (DCC)", "EAA", "Circuit diagrams"));
    // A user template carries the codes, the page tree and the numbering.
    s.page_tree = vec!["location".into(), "document".into()];
    s.page_numbers = PageNumbers::PerDesignation;
    let mut other = Structures::default();
    other.define_code("document", "EFS", "Schematics", None);
    assert_eq!(other.merge(&Structures::from_json(&s.to_json()).unwrap()), 4);
    assert_eq!(other.code_description("document", "EFS"), "Schematics");
    assert_eq!((other.page_tree.len(), other.page_numbers), (2, PageNumbers::PerDesignation));
    assert_eq!(other.page_aspect("document").unwrap().scheme, "IEC 61355-1 (DCC)");
}

#[test]
fn codes_are_listed_renamed_and_tidied() {
    let mut prj = documented();
    prj.structures.define_code("document", "EAA", "Cover", None);
    prj.structures.define_code("document", "EMA", "Terminal diagrams", None);
    let rows: Vec<(String, bool, usize)> = code_overview(&prj).into_iter().map(|u| (u.kind.format(&u.id), u.defined, u.pages)).collect();
    assert_eq!(rows, [("&EAA".to_string(), true, 0), ("&EMA".to_string(), true, 1), ("&EFS".to_string(), false, 2)]);
    assert_eq!(problems(&prj), ["Structure identifier &EFS is not defined in the structure management"]);
    assert_eq!(define_used(&mut prj), 3, "=F1, +MC and &EFS");
    assert_eq!(remove_unused(&mut prj), 1, "&EAA");
    assert!(problems(&prj).is_empty());
    assert_eq!(rename_code(&mut prj, document(), "EFS", "FS").unwrap(), 2);
    assert_eq!(page_full_name(&prj.pages[1]), "=F1+MC&FS/2");
    assert!(prj.structures.code("document", "FS").is_some() && prj.structures.code("document", "EFS").is_none());
    // Onto a defined code: both become one.
    assert_eq!(rename_code(&mut prj, document(), "EMA", "FS").unwrap(), 1);
    assert_eq!(prj.structures.page_aspect("document").unwrap().entries.len(), 1);
    // An identifier with the sign of a page aspect is ambiguous once pages use them.
    prj.pages[2].location = "R&D".into();
    assert!(problems(&prj).iter().any(|p| p.contains("+R&D") && p.contains("ambiguous")), "{:?}", problems(&prj));
}

#[test]
fn page_numbers_count_per_designation_when_chosen() {
    let mut prj = documented();
    prj.pages[2].name = "1".into();
    // Per section a number exists once.
    assert!(name_taken(&prj, None, "1", "&EMA"));
    assert_eq!(crate::sections::next_page_name(&prj, 0), "3");
    prj.structures.page_numbers = PageNumbers::PerDesignation;
    assert!(!name_taken(&prj, None, "2", "&EMA") && name_taken(&prj, None, "2", "=F1+MC&EFS"));
    assert_eq!(crate::sections::next_name_like(&prj, 2), "1");
    assert_eq!(crate::sections::next_name_like(&prj, 0), "3");
    // A page taking a document kind whose number is taken gets the next free one.
    (prj.pages[2].function, prj.pages[2].location) = ("F1".into(), "MC".into());
    set_page_aspect(&mut prj, 2, document(), "EFS");
    assert_eq!(page_full_name(&prj.pages[2]), "=F1+MC&EFS/3");
    set_page_aspect(&mut prj, 1, document(), "EMA");
    assert_eq!(page_full_name(&prj.pages[1]), "=F1+MC&EMA/2");
    set_page_aspect(&mut prj, 1, document(), "");
    assert_eq!(page_full_name(&prj.pages[1]), "=F1+MC/2");
    assert!(prj.pages[1].designation.is_empty());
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
