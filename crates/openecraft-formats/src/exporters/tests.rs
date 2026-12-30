use super::*;
use openecraft_core::analysis::Analysis;
use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use serde_json::{json, Map, Value};

fn args(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

#[test]
fn every_built_in_export_runs_on_the_demo_project() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let mut names = std::collections::HashSet::new();
    for e in builtin() {
        assert!(names.insert(e.name.clone()), "duplicate export {}", e.name);
        assert!(!e.extension.is_empty() && !e.title.is_empty());
        let mut a = if e.params.iter().any(|p| p.name == "page") { args(json!({ "page": "1" })) } else { Map::new() };
        if e.params.iter().any(|p| p.name == "harness") {
            a.insert("harness".into(), json!("-WH1"));
        }
        openecraft_core::params::check(&e.params, &a).unwrap();
        let out = (e.run)(&prj, &an, &Args(&a)).unwrap_or_else(|err| panic!("{}: {err}", e.name));
        match out.content {
            Export::Binary(b) => assert!(e.binary && !b.is_empty(), "{}", e.name),
            Export::Text(t) => assert!(!e.binary && !t.is_empty(), "{}", e.name),
        }
    }
    assert!(names.contains("svg") && names.contains("jt") && names.len() >= 17);
}

#[test]
fn exports_check_their_parameters() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let svg = builtin().into_iter().find(|e| e.name == "svg").unwrap();
    assert!((svg.run)(&prj, &an, &Args(&Map::new())).is_err(), "svg needs a page");
    assert!((svg.run)(&prj, &an, &Args(&args(json!({ "page": "99" })))).unwrap_err().contains("99"));
    let step = builtin().into_iter().find(|e| e.name == "step").unwrap();
    let out = (step.run)(&prj, &an, &Args(&args(json!({ "file": "cabinet.stp" })))).unwrap().text().unwrap();
    assert!(out.contains("FILE_NAME('cabinet.stp'"));
    let mut empty = Project::default();
    empty.layout.enclosures.clear();
    let gltf = builtin().into_iter().find(|e| e.name == "gltf").unwrap();
    assert!((gltf.run)(&empty, &Analysis::build(&empty), &Args(&Map::new())).is_err(), "no layout");
}

#[test]
fn exports_say_what_they_lack_and_name_their_language() {
    let mut prj = openecraft_core::sample::example("lamp_circuit").unwrap();
    prj.harnesses.clear();
    let an = Analysis::build(&prj);
    let all = builtin();
    let run = |name: &str| (all.iter().find(|e| e.name == name).unwrap().run)(&prj, &an, &Args(&serde_json::Map::new()));
    for name in ["kbl", "kbl_zip", "harness_json", "harness_gltf", "harness_jt"] {
        assert_eq!(run(name).err().as_deref(), Some("The project has no harnesses"), "{name}");
    }
    // The wire machines also take the wires of the panel layout: neither is there.
    for name in ["harness_processing", "wire_komax", "wire_schleuniger", "wire_rittal"] {
        assert!(run(name).err().is_some_and(|e| e.starts_with("No single wire is routed in the panel layout")), "{name}");
    }
    let html = run("html").unwrap().text().unwrap();
    assert!(html.starts_with("<!DOCTYPE html><html lang=\"en\">"), "{}", &html[..60]);
    // The wire list opens in spreadsheets with its units intact.
    assert!(run("wire_list").unwrap().text().unwrap().starts_with('\u{feff}'));
}

#[test]
fn the_pinouts_of_one_or_all_plugs_are_exported() {
    let prj = openecraft_core::sample::example("connector_handling").unwrap();
    let an = Analysis::build(&prj);
    let all = builtin();
    let e = all.iter().find(|e| e.name == "pinouts").unwrap();
    let run = |args: serde_json::Value| (e.run)(&prj, &an, &Args(args.as_object().unwrap()));
    let every = run(serde_json::json!({})).unwrap().text().unwrap();
    assert!(every.contains("-X11") && every.contains("-X21"));
    let one = run(serde_json::json!({ "plug": "-X15" })).unwrap().text().unwrap();
    assert!(one.contains("dsub 9") && !one.contains("-X11"));
    assert_eq!(run(serde_json::json!({ "plug": "-X99" })).err().as_deref(), Some("No plug -X99"));
}

#[test]
fn the_whole_list_keeps_the_order_of_file_export() {
    let names: Vec<String> = builtin().into_iter().map(|e| e.name).collect();
    let at = |n: &str| names.iter().position(|x| x == n).unwrap_or_else(|| panic!("{n}"));
    assert_eq!(names.len(), openecraft_core::exporters::builtin().len() + PLACES.len());
    assert_eq!(&names[..16], ["svg", "png", "jpg", "bmp", "gif", "tiff", "png_zip", "svg_zip", "html", "pdf", "pdf_zip", "pdf_documents", "dxf", "dxf_zip", "dwg", "dwg_zip"]);
    assert_eq!(at("harness_jt"), at("harness_gltf") + 1);
    assert_eq!(at("lighting_report_pdf"), at("lighting_report") + 1);
    assert_eq!((at("lighting_stf"), at("lighting_ifc")), (at("lighting_report") + 2, at("lighting_report") + 3));
    assert_eq!(at("harness_solidcraft"), at("harness_jt") + 1);
    assert_eq!(&names[at("marking_xlsx") + 1..at("marking_xlsx") + 7], ["gltf", "step", "iges", "ifc", "jt", "parasolid"]);
    assert_eq!(&names[at("parasolid") + 1..at("parasolid") + 3], ["solidcraft", "layout_3d_zip"]);
}

/// The page with -K1 of the demo project.
fn k1_page(prj: &Project) -> usize {
    prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap()
}

#[test]
fn the_exports_write_sheets_on_request() {
    let demo = demo_project();
    let an = openecraft_analysis::builtin_analysis(&demo);
    let export = |name: &str, sheets: bool| {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        let args = serde_json::json!({ "sheets": sheets });
        (e.run)(&demo, &an, &openecraft_core::params::Args(args.as_object().unwrap())).unwrap().content
    };
    let (openecraft_core::ext::Export::Text(sheets), openecraft_core::ext::Export::Text(side_by_side)) = (export("dxf", true), export("dxf", false)) else { panic!() };
    assert!(sheets.contains("AC1018") && side_by_side.contains("AC1018"));
    assert!(matches!(export("dwg", true), openecraft_core::ext::Export::Binary(b) if b.starts_with(b"AC1018")));
}

#[test]
fn the_exports_explode_symbols_on_request() {
    let demo = demo_project();
    let an = openecraft_analysis::builtin_analysis(&demo);
    let page = demo.pages[k1_page(&demo)].name.clone();
    let dxf = |options: serde_json::Value| {
        let e = builtin().into_iter().find(|e| e.name == "dxf").unwrap();
        let mut args = options.as_object().unwrap().clone();
        args.insert("page".into(), page.clone().into());
        let openecraft_core::ext::Export::Text(t) = (e.run)(&demo, &an, &openecraft_core::params::Args(&args)).unwrap().content else { panic!() };
        t
    };
    for sheets in [false, true] {
        assert!(dxf(serde_json::json!({ "sheets": sheets })).contains("\nINSERT\n"));
        assert!(!dxf(serde_json::json!({ "sheets": sheets, "explode": true })).contains("\nINSERT\n"));
    }
}

/// A project with two rooms that have a ceiling light each; +R1 is an office.
fn lit_rooms() -> Project {
    let mut prj = Project::default();
    prj.info.name = "Lit rooms".into();
    for (name, x) in [("+R1", 0.0), ("+R2", 6000.0)] {
        let mut room = openecraft_core::panel::new_room(&mut prj, name, 4000.0, 3000.0, 2800.0);
        room.site = Some(openecraft_core::model::panel::SitePlace { x, z: 0.0, angle: 0.0 });
        prj.layout.enclosures.push(room);
        let ri = prj.layout.enclosures.len() - 1;
        let q = openecraft_core::panel::site_poses(&prj)[ri].apply([2000.0, 0.0, 1500.0]);
        openecraft_core::installation::place(&mut prj, ri, "GEN.LAMP-CEILING-LED", [q[0], q[2]]).unwrap();
    }
    prj.layout.enclosures[0].lighting.usage = "office".into();
    prj
}

#[test]
fn the_lighting_report_is_a_pdf_with_a_page_per_room() {
    let prj = lit_rooms();
    let an = Analysis::build(&prj);
    let e = builtin().into_iter().find(|e| e.name == "lighting_report_pdf").unwrap();
    let pdf = |a: Value| openecraft_i18n::with_lang(openecraft_i18n::Lang::En, || (e.run)(&prj, &an, &Args(&args(a))).map(|x| String::from_utf8_lossy(&x.content.into_bytes()).into_owned()));
    let all = pdf(json!({})).unwrap();
    assert!(all.starts_with("%PDF-1.4"));
    assert_eq!(all.matches("/Type /Page ").count(), 2);
    assert!(all.contains("/MediaBox [0 0 595.28 841.89]") && all.contains("/Title (Lit rooms)"));
    assert!(all.contains("/Title (Lighting of +R1)") && all.contains("/Title (Lighting of +R2)"));
    let one = openecraft_pdf::pdf::decoded::contents(&pdf(json!({ "room": "+R1" })).unwrap());
    assert_eq!(one.matches("/Type /Page ").count(), 1);
    assert!(one.contains("(Average illuminance) Tj") && one.contains("(GEN.LAMP-CEILING-LED) Tj"));
    assert!(pdf(json!({ "room": "+R9" })).unwrap_err().contains("+R9"));
    // A project without lighting: one page that says so.
    let bare = Project::default();
    let none = (e.run)(&bare, &Analysis::build(&bare), &Args(&Map::new())).unwrap();
    assert_eq!(String::from_utf8_lossy(&none.content.into_bytes()).matches("/Type /Page ").count(), 1);
}

#[test]
fn rooms_and_luminaires_are_handed_over_as_ifc() {
    let prj = (openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "office_lighting").unwrap().build)();
    let an = Analysis::build(&prj);
    let e = builtin().into_iter().find(|e| e.name == "lighting_ifc").unwrap();
    assert_eq!(e.extension, "ifc");
    let run = |a: serde_json::Value| String::from_utf8((e.run)(&prj, &an, &Args(a.as_object().unwrap())).unwrap().content.into_bytes()).unwrap();
    let ifc = run(serde_json::json!({}));
    assert!(ifc.contains("FILE_NAME('rooms.ifc',") && ifc.contains("FILE_SCHEMA(('IFC2X3'));"));
    assert_eq!([ifc.matches("=IFCSPACE(").count(), ifc.matches("=IFCFLOWTERMINAL(").count(), ifc.matches("=IFCLIGHTFIXTURETYPE(").count()], [3, 20, 2]);
    assert!(run(serde_json::json!({ "file": "office.ifc" })).contains("FILE_NAME('office.ifc',"));
}

#[test]
fn the_wire_machine_exports_write_names_and_markings_in_the_characters_of_a_profile() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let c = an.connections.iter().find(|c| c.harness == "-WH1").unwrap();
    openecraft_core::model::connection::set_number(&mut prj, &c.wires, "Ölpumpe 1", true);
    let an = Analysis::build(&prj);
    for name in ["wire_komax", "wire_schleuniger", "wire_rittal"] {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        let accepts = e.accepts.clone().unwrap_or_else(|| panic!("{name} declares no characters"));
        assert!(!accepts.accepts_name("Ölpumpe 1"), "{name}");
        let plain = (e.run)(&prj, &an, &Args(&Map::new())).unwrap();
        assert!(plain.changed.is_empty() && plain.clone().text().unwrap().contains("Ölpumpe 1"), "{name}: without a profile as in the project");
        let a = args(json!({ openecraft_core::interchange::CHARSET: accepts }));
        let out = (e.run)(&prj, &an, &Args(&a)).unwrap();
        assert_eq!(out.changed, [openecraft_core::charset::Changed { from: "Ölpumpe 1".into(), to: "Oelpumpe 1".into() }], "{name}");
        let text = out.text().unwrap();
        assert!(text.contains("Oelpumpe 1") && !text.contains("Ölpumpe"), "{name}: {text}");
    }
}

#[test]
fn pages_are_exported_as_pictures() {
    let prj = demo_project();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let run = |name: &str, a: Value| {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        let a = args(a);
        openecraft_core::params::check(&e.params, &a)?;
        (e.run)(&prj, &an, &Args(&a)).map(|x| match x.content {
            Export::Binary(b) => b,
            Export::Text(_) => panic!("{name} is no text"),
        })
    };
    // Width and height stand behind the signature and the head of the first chunk.
    let width = |png: &[u8]| u32::from_be_bytes(png[16..20].try_into().unwrap());
    let one = run("png", json!({ "page": "1", "width": 640 })).unwrap();
    assert!(one.starts_with(b"\x89PNG") && width(&one) == 640);
    assert!(run("png", json!({})).is_err(), "png needs a page");
    assert!(run("png", json!({ "page": "1", "width": 5 })).is_err());
    let files = openecraft_core::zip::read_zip(&run("png_zip", json!({ "pages": "1-2", "width": 640 })).unwrap()).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].1, one);
    for (kind, start) in [("png", &b"\x89PNG"[..]), ("jpg", b"\xff\xd8\xff"), ("bmp", b"BM"), ("gif", b"GIF89a"), ("tiff", b"II")] {
        let one = run(kind, json!({ "page": "1", "width": 640, "depth": 8 })).unwrap();
        assert!(one.starts_with(start), "{kind}");
        let files = openecraft_core::zip::read_zip(&run("png_zip", json!({ "pages": "1", "type": kind, "width": 640, "depth": 8 })).unwrap()).unwrap();
        assert!(files.len() == 1 && files[0].0.ends_with(&format!(".{kind}")) && files[0].1 == one, "{kind}");
    }
    assert!(run("png_zip", json!({ "type": "webp" })).is_err());
    let small = run("jpg", json!({ "page": "1", "width": 640, "quality": 20 })).unwrap();
    assert!(small.len() < run("jpg", json!({ "page": "1", "width": 640 })).unwrap().len());
}

#[test]
fn chosen_pages_are_exported_as_a_drawing_each() {
    let mut prj = demo_project();
    prj.structures.page_tree = vec!["=".into(), "+".into()];
    for (i, page) in prj.pages.iter_mut().enumerate() {
        page.designation.clear();
        (page.function, page.location, page.name) = ("A1".into(), format!("CAB{}", i % 2), (i + 1).to_string());
    }
    let an = openecraft_analysis::builtin_analysis(&prj);
    let run = |name: &str, a: Value| {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        let a = args(a);
        openecraft_core::params::check(&e.params, &a).unwrap();
        (e.run)(&prj, &an, &Args(&a)).unwrap().content.into_bytes()
    };
    // What a program sees of a drawing: its import as a page.
    let shapes = |drawing: &[u8]| {
        let mut read = Project::default();
        openecraft_core::ops::add_page(&mut read, openecraft_core::model::PageKind::Schematic, 0);
        let imported = openecraft_dwg::dwg::import_drawing(&mut read, drawing, "", 0, Default::default()).unwrap();
        imported.shapes + imported.texts
    };
    for (kind, folders, explode) in [("dxf", true, false), ("dwg", true, true), ("dxf", false, true), ("dwg", false, false)] {
        let files = openecraft_core::zip::read_zip(&run(&format!("{kind}_zip"), json!({ "pages": "1-3", "folders": folders, "explode": explode }))).unwrap();
        let expected = if folders { ["=A1/+CAB0/1", "=A1/+CAB1/2", "=A1/+CAB0/3"] } else { ["=A1+CAB0_1", "=A1+CAB1_2", "=A1+CAB0_3"] };
        assert_eq!(files.iter().map(|f| f.0.clone()).collect::<Vec<_>>(), expected.map(|n| format!("{n}.{kind}")));
        for (i, (name, drawing)) in files.iter().enumerate() {
            assert!(*drawing == run(kind, json!({ "page": (i + 1).to_string(), "explode": explode })), "{name} is not the export of its page");
            assert!(shapes(drawing) > 20, "{name}");
        }
    }
}

#[test]
fn pages_are_exported_and_imported_as_visio() {
    let prj = demo_project();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let exp = builtin().into_iter().find(|e| e.name == "vsdx").unwrap();
    let run = |a: Value| {
        let a = args(a);
        openecraft_core::params::check(&exp.params, &a).unwrap();
        match (exp.run)(&prj, &an, &Args(&a)).unwrap().content {
            Export::Binary(b) => b,
            Export::Text(_) => panic!("vsdx is binary"),
        }
    };
    let grouped = run(json!({ "pages": "1-2" }));
    let flat = run(json!({ "pages": "1-2", "explode": true }));
    let page2_of = |zip_bytes: &[u8]| {
        let files = openecraft_core::zip::read_zip(zip_bytes).unwrap();
        String::from_utf8(files.into_iter().find(|(n, _)| n == "visio/pages/page2.xml").unwrap().1).unwrap()
    };
    assert!(page2_of(&grouped).contains("Type=\"Group\""));
    assert!(!page2_of(&flat).contains("Type=\"Group\""));

    let imp = crate::importers::builtin().into_iter().find(|i| i.name == "visio").unwrap();
    assert!(imp.reads("plan.vsdx") && imp.reads("old.VDX") && !imp.reads("plan.dxf"));
    let imported = (imp.run)(&grouped, &Args(&args(json!({ "fit": true })))).unwrap();
    assert_eq!(imported.project.pages.len(), 2);
    assert!(!imported.project.pages[1].graphics().shapes().is_empty());
}

#[test]
fn a_pdf_is_scaled_to_a_paper_format_on_request() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let e = builtin().into_iter().find(|e| e.name == "pdf").unwrap();
    let run = |a: Value| {
        let a = args(a);
        openecraft_core::params::check(&e.params, &a)?;
        (e.run)(&prj, &an, &Args(&a)).map(|x| x.text().unwrap())
    };
    let boxes = |pdf: &str, size: &str| pdf.matches(&format!("/MediaBox [0 0 {size}]")).count();
    assert_eq!(boxes(&run(json!({ "paper": "A4" })).unwrap(), "841.89 595.28"), prj.pages.len());
    assert_eq!(boxes(&run(json!({ "paper": "A4", "margin": 0 })).unwrap(), "841.89 595.28"), prj.pages.len());
    assert_eq!(boxes(&run(json!({})).unwrap(), "1190.55 841.89"), prj.pages.len());
    assert_eq!(run(json!({ "margin": 5 })).unwrap_err(), "The margin needs a paper format");
    assert_eq!(run(json!({ "paper": "A4", "margin": 100 })).unwrap_err(), "A margin of 100 mm leaves no room on A4");
    assert!(run(json!({ "paper": "Custom" })).is_err());
    // Every format the parameter offers is one.
    for paper in e.params.iter().find(|p| p.name == "paper").unwrap().values.as_ref().unwrap().list() {
        assert!(run(json!({ "paper": paper, "pages": "1" })).is_ok(), "{paper}");
    }
}

#[test]
fn a_pdf_takes_the_zoom_of_links_and_the_order_of_bookmarks() {
    let prj = demo_project();
    // With the reports: their rows link to places on the pages.
    let an = openecraft_analysis::builtin_analysis(&prj);
    let e = builtin().into_iter().find(|e| e.name == "pdf").unwrap();
    let run = |a: Value| {
        let a = args(a);
        openecraft_core::params::check(&e.params, &a)?;
        (e.run)(&prj, &an, &Args(&a)).map(|x| x.text().unwrap())
    };
    assert!(run(json!({ "zoom": "150" })).unwrap().contains(" 1.5000] >>"));
    let top = |pdf: &str| pdf.matches("/Parent 4 0 R").count();
    assert!(top(&run(json!({ "bookmarks": "page_type" })).unwrap()) < top(&run(json!({})).unwrap()));
    assert!(run(json!({ "zoom": "huge" })).is_err());
    assert!(run(json!({ "bookmarks": "colour" })).is_err());
    assert!(run(json!({ "bookmark_text": "Sheet {sheet}" })).unwrap().contains("/Title (Sheet 2)"));
    assert!(run(json!({ "bookmark_text": "{nothing}" })).unwrap_err().contains("{nothing}"));
    // The filter chooses among the pages of the devices; alone it makes none.
    let count = |a: Value| run(a).unwrap().matches("/Type /Page ").count();
    let (all, chosen) = (count(json!({ "device_pages": true })), count(json!({ "device_pages": true, "device_filter": "-K1, -M*" })));
    assert!(prj.pages.len() < chosen && chosen < all);
    assert_eq!(count(json!({ "device_filter": "-K1" })), prj.pages.len());
    assert!(run(json!({ "device_pages": true, "device_filter": "-NONE*" })).unwrap_err().contains("-NONE*"));
    // Each of the other options of the pages of the devices reaches them, and only with them.
    let page = |more: Value| {
        let mut a = json!({ "device_pages": true, "device_filter": "-K1" });
        a.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        run(a)
    };
    let plain = page(json!({})).unwrap();
    for more in [json!({ "device_areas": "placements" }), json!({ "device_properties": "device.width" }), json!({ "part_properties": "part.number" })] {
        assert_ne!(page(more.clone()).unwrap(), plain, "{more}");
        assert_eq!(run(more).unwrap(), run(json!({})).unwrap());
    }
    assert!(page(json!({ "part_properties": "part.nothing" })).unwrap_err().contains("part.nothing"));
    let links = |a: Value| run(a).unwrap().matches("/Subtype /Link").count();
    assert!(links(json!({ "jump_chain": true })) > links(json!({})));
}

#[test]
fn a_pdf_is_protected_and_so_is_each_of_an_archive() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let run = |name: &str, a: Value| {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        let a = args(a);
        openecraft_core::params::check(&e.params, &a)?;
        (e.run)(&prj, &an, &Args(&a)).map(|x| x.content.into_bytes())
    };
    let encrypted = |pdf: &[u8]| pdf.starts_with(b"%PDF-") && String::from_utf8_lossy(pdf).contains("/Encrypt ");
    for arguments in [json!({ "pages": "1", "read_only": true }), json!({ "pages": "1", "password": "a" })] {
        assert!(encrypted(&run("pdf", arguments.clone()).unwrap()));
        let files = openecraft_core::zip::read_zip(&run("pdf_zip", arguments).unwrap()).unwrap();
        assert!(files.len() == 1 && files.iter().all(|(_, pdf)| encrypted(pdf)));
    }
    assert!(!encrypted(&run("pdf", json!({ "pages": "1", "read_only": false, "password": "" })).unwrap()));
    for refused in [json!({ "pdfa": true, "read_only": true }), json!({ "password": "ü" })] {
        assert!(run("pdf", refused.clone()).is_err() && run("pdf_zip", refused).is_err());
    }
}

/// F21.7: the password and the read-only mark are of the PDF; the documents beside it are as they were collected.
#[test]
fn a_protected_pdf_lies_beside_its_documents_as_they_are() {
    let mut prj = demo_project();
    prj.pages[0].texts.push(openecraft_core::model::TextItem { id: 90_000, text: "See".into(), link: "document:plan.pdf".into(), ..Default::default() });
    prj.collected_files.push(openecraft_core::document::Document::new("plan.pdf", b"%PDF-1.4 plan"));
    let an = Analysis::build(&prj);
    let e = builtin().into_iter().find(|e| e.name == "pdf_documents").unwrap();
    let run = |a: Value| (e.run)(&prj, &an, &Args(&args(a))).map(|out| openecraft_core::zip::read_zip(&out.into_bytes()).unwrap());
    // In the order for fast web view too, as is the PDF/A document, which takes no protection.
    for (protection, web, encrypted) in [("read_only", false, true), ("password", false, true), ("read_only", true, true), ("password", true, true), ("pdfa", true, false)] {
        let mut arguments = json!({ "pages": "1", "fast_web_view": web });
        arguments[protection] = if protection == "password" { json!("a") } else { json!(true) };
        let files = run(arguments).unwrap();
        let pdf = String::from_utf8_lossy(&files[0].1);
        assert_eq!((files.len(), pdf.contains("/Encrypt "), pdf.contains("/Linearized 1")), (2, encrypted, web), "{protection} {web}");
        assert!(encrypted || pdf.contains("documents/plan.pdf"), "the link leads to the file beside it");
        assert_eq!((files[1].0.as_str(), files[1].1.as_slice()), ("documents/plan.pdf", &b"%PDF-1.4 plan"[..]));
    }
    assert!(run(json!({ "pages": "1", "pdfa": true, "password": "a", "fast_web_view": true })).is_err());
}

#[test]
fn the_dxf_export_takes_the_style_of_the_file() {
    let demo = demo_project();
    let an = openecraft_analysis::builtin_analysis(&demo);
    let page = demo.pages[k1_page(&demo)].name.clone();
    let e = builtin().into_iter().find(|e| e.name == "dxf").unwrap();
    let dxf = |style: &str, sheets: bool| {
        let args = serde_json::json!({ "page": page, "sheets": sheets, style: true });
        let openecraft_core::ext::Export::Text(t) = (e.run)(&demo, &an, &openecraft_core::params::Args(args.as_object().unwrap())).unwrap().content else { panic!() };
        t
    };
    for sheets in [false, true] {
        assert!(dxf("utf8", sheets).contains("AC1021"));
        let today = dxf("explode", sheets);
        assert!(today.contains("AC1018") && today.is_ascii());
        let has = |dxf: &str, code: &str| dxf.lines().step_by(2).any(|l| l.trim() == code);
        assert!(!has(&dxf("index_colors", sheets), "420"));
        // The header names the line weight of new objects by the same code.
        let drawing = dxf("no_line_weights", sheets);
        assert!(!has(&drawing[drawing.find("ENTITIES").unwrap()..drawing.find("OBJECTS").unwrap_or(drawing.len())], "370"));
    }
}

#[test]
fn a_pdf_holds_the_pages_once_per_language_with_bookmarks_for_each() {
    let mut prj = demo_project();
    prj.languages.source = "en".into();
    prj.languages.targets = vec!["de".into(), "fr".into()];
    prj.pages[0].description = "Pump station".into();
    prj.languages.set("Pump station", "de", "Pumpwerk");
    let an = openecraft_analysis::builtin_analysis(&prj);
    let e = builtin().into_iter().find(|e| e.name == "pdf").unwrap();
    assert!(e.own_languages);
    let run = |a: Value| {
        let a = args(a);
        openecraft_core::params::check(&e.params, &a)?;
        (e.run)(&prj, &an, &Args(&a)).map(|x| x.text().unwrap())
    };
    let pages = |pdf: &str| pdf.matches("/Type /Page ").count();
    let top = |pdf: &str| pdf.matches("/Parent 4 0 R").count();
    let links = |pdf: &str| pdf.matches("/Subtype /Link").count();
    let plain = run(json!({})).unwrap();
    let both = run(json!({ "languages": "de, en; de" })).unwrap();
    assert_eq!((pages(&both), top(&both), links(&both)), (2 * pages(&plain), 2, 2 * links(&plain)));
    let at = |text: &str| both.find(text).unwrap_or_else(|| panic!("no {text}"));
    assert!(at("(Deutsch \\(de\\))") < at("(English \\(en\\))"), "in the order given");
    assert!(both.contains("Pumpwerk)") && both.contains("Pump station)"), "bookmarks of both languages");
    // The links of a language stay among its pages: a page is the object 6 + 3 * its place.
    let first_en = 6 + 3 * pages(&plain);
    let targets: Vec<usize> = both.split("/Subtype /Link").skip(1).filter_map(|s| s.split_once("/Dest [")?.1.split(' ').next()?.parse().ok()).collect();
    let (de, en) = targets.split_at(targets.len() / 2);
    assert!(!de.is_empty() && de.iter().all(|t| *t < first_en) && en.iter().all(|t| *t >= first_en));
    // One language is the export in it.
    let german = with_language(&prj, "de", |prj| {
        let an = openecraft_analysis::builtin_analysis(prj);
        (e.run)(prj, &an, &Args(&args(json!({})))).unwrap().text().unwrap()
    });
    assert_eq!(run(json!({ "languages": "de" })).unwrap(), german);
    let texts = run(json!({ "languages": "de, en", "bookmark_text": "No. {sheet} {page.description}" })).unwrap();
    assert!(texts.contains("/Title (No. 1 Pumpwerk)") && texts.contains("/Title (No. 1 Pump station)"), "the text in both languages");
    assert_eq!(run(json!({ "languages": "" })).unwrap(), plain);
    assert_eq!(run(json!({ "languages": "de, es" })).unwrap_err(), "es is not a language of the project");
    // Together with other options.
    let two = run(json!({ "languages": "de, fr", "pages": "1", "bookmarks": "page_type", "since": "", "pdfa": true })).unwrap();
    assert_eq!((pages(&two), top(&two)), (2, 2));
}

#[test]
fn the_wire_machine_lists_take_the_texts_to_print() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    for name in ["wire_komax", "wire_schleuniger", "wire_rittal"] {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        let run = |a: Value| {
            let a = args(a);
            openecraft_core::params::check(&e.params, &a)?;
            (e.run)(&prj, &an, &Args(&a)).map(|x| x.text().unwrap())
        };
        let plain = run(json!({})).unwrap();
        assert!(!plain.contains("TextFrom") && run(json!({ "text_from": " " })).unwrap() == plain, "{name}");
        let printed = run(json!({ "text_from": "to {to}", "text_middle": "{wire}" })).unwrap();
        assert!(printed.contains("TextFrom") && printed.contains("to -"), "{name}: {printed}");
        assert!(run(json!({ "text_to": "{device}" })).unwrap_err().contains("{device}"), "{name}");
    }
}

#[test]
fn every_archive_of_pages_takes_the_names_of_its_files() {
    let mut prj = demo_project();
    prj.pages.iter_mut().for_each(|page| page.function = "A1".into());
    let an = openecraft_analysis::builtin_analysis(&prj);
    let run = |name: &str, a: Value| {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        let a = args(a);
        openecraft_core::params::check(&e.params, &a).unwrap();
        (e.run)(&prj, &an, &Args(&a)).map(|x| x.content.into_bytes())
    };
    for (name, ext) in [("png_zip", "png"), ("svg_zip", "svg"), ("pdf_zip", "pdf"), ("dxf_zip", "dxf"), ("dwg_zip", "dwg")] {
        let files = openecraft_core::zip::read_zip(&run(name, json!({ "pages": "1-2", "file_name": "{page.function}/Sheet {sheet}" })).unwrap()).unwrap();
        assert_eq!(files.iter().map(|f| f.0.clone()).collect::<Vec<_>>(), [format!("A1/Sheet 1.{ext}"), format!("A1/Sheet 2.{ext}")]);
        assert!(run(name, json!({ "file_name": "{nothing}" })).unwrap_err().contains("{nothing}"));
    }
    // Each document has its page alone and is the one the export of that page gives.
    let files = openecraft_core::zip::read_zip(&run("pdf_zip", json!({ "pages": "1-3", "paper": "A4" })).unwrap()).unwrap();
    for (i, (name, pdf)) in files.iter().enumerate() {
        assert!(*pdf == run("pdf", json!({ "pages": (i + 1).to_string(), "paper": "A4" })).unwrap(), "{name}");
        assert_eq!(String::from_utf8_lossy(pdf).matches("/Type /Page ").count(), 1);
    }
}

#[test]
fn the_linked_documents_lie_beside_the_pdf_and_its_links_lead_to_them() {
    use openecraft_core::document::Document;
    let mut prj = demo_project();
    prj.info.name = "Plant".into();
    let links = ["document:plan ü.pdf", "Document:list(1).xlsx", "document:../../evil.pdf", "document:a.PDF", "document:A.pdf"];
    for (i, link) in links.iter().enumerate() {
        let text = openecraft_core::model::TextItem { id: 90_000 + i as u64, text: "See".into(), link: link.to_string(), ..Default::default() };
        prj.pages[0].texts.push(text);
    }
    for name in ["plan ü.pdf", "list(1).xlsx", "../../evil.pdf", "a.PDF", "A.pdf", "unused.pdf"] {
        prj.collected_files.push(Document::new(name, name.as_bytes()));
    }
    let run = |prj: &Project, a: Value| {
        let an = Analysis::build(prj);
        let e = builtin().into_iter().find(|e| e.name == "pdf_documents").unwrap();
        let a = args(a);
        openecraft_core::params::check(&e.params, &a)?;
        (e.run)(prj, &an, &Args(&a))
    };
    let out = run(&prj, json!({ "pages": "1" })).unwrap();
    assert!(out.left_out.is_empty());
    let files = openecraft_core::zip::read_zip(&out.into_bytes()).unwrap();
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!((names.len(), names[0], names[1], names[2]), (6, "Plant.pdf", "documents/plan ü.pdf", "documents/list(1).xlsx"));
    assert!(names[1..].iter().all(|n| n.matches('/').count() == 1 && !n.contains("/.")), "none leaves the folder: {names:?}");
    assert_eq!(names.iter().map(|n| n.to_lowercase()).collect::<std::collections::HashSet<_>>().len(), 6, "none takes the place of another: {names:?}");
    assert_eq!(files[1].1, "plan ü.pdf".as_bytes());
    let pdf = String::from_utf8_lossy(&files[0].1).into_owned();
    assert_eq!(pdf.matches("/S /GoToR").count(), 4);
    assert!(pdf.contains("/S /URI /URI (documents/list%281%29.xlsx)") && !pdf.contains("/Launch"));
    // The document alone has no such links: the files are not beside it.
    let alone = builtin().into_iter().find(|e| e.name == "pdf").unwrap();
    let alone = (alone.run)(&prj, &Analysis::build(&prj), &Args(&args(json!({ "pages": "1" })))).unwrap().text().unwrap();
    assert!(!alone.contains("/GoToR") && !alone.contains("documents/"));
    // What the project does not hold is named: refused, or told with the file.
    prj.parts[0].datasheet = "sheets/motor.pdf".into();
    prj.pages[0].texts[0].link = "document:lost.pdf".into();
    let refused = run(&prj, json!({})).unwrap_err();
    assert!(refused.contains("sheets/motor.pdf") && refused.contains("document:lost.pdf"), "{refused}");
    let told = run(&prj, json!({ "pages": "1", "skip_missing": true })).unwrap().left_out;
    assert!(told.len() == 2 && told.iter().any(|t| t.contains("sheets/motor.pdf")), "{told:?}");
    prj.collected_files.clear();
    let none = run(&prj, json!({ "pages": "1", "skip_missing": true })).unwrap();
    assert_eq!(none.left_out.len(), 6, "{:?}", none.left_out);
    assert_eq!(openecraft_core::zip::read_zip(&none.into_bytes()).unwrap().len(), 1);
    // Nothing linked at all: the document alone, and the answer says so.
    prj.parts[0].datasheet.clear();
    prj.pages[0].texts.retain(|t| t.link.is_empty());
    let nothing = run(&prj, json!({ "pages": "1" })).unwrap();
    assert_eq!(nothing.left_out, ["The project has no linked files collected in it"]);
    assert_eq!(openecraft_core::zip::read_zip(&nothing.into_bytes()).unwrap().len(), 1);
}

/// The demo project with two enclosures, `+CAB1` and `+CAB 2`.
fn two_enclosures() -> Project {
    let mut prj = demo_project();
    prj.layout.enclosures.truncate(1);
    prj.layout.enclosures[0].name = "+CAB1".into();
    let e = openecraft_core::panel::new_enclosure(&mut prj, "", "+CAB 2");
    prj.layout.enclosures.push(e);
    prj
}

#[test]
fn the_3d_exports_take_the_enclosures_to_export() {
    let prj = two_enclosures();
    let an = Analysis::build(&prj);
    let run = |name: &str, a: Value| {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        openecraft_core::params::check(&e.params, &args(a.clone())).unwrap();
        (e.run)(&prj, &an, &Args(&args(a))).map(|x| x.content.into_bytes())
    };
    for key in Layout3d::KEYS {
        let whole = run(key, json!({})).unwrap();
        assert_eq!(run(key, json!({ "enclosures": " " })).unwrap(), whole, "{key}");
        let (one, other) = (run(key, json!({ "enclosures": "+CAB1" })).unwrap(), run(key, json!({ "enclosures": "+CAB 2" })).unwrap());
        assert!(one != whole && other != whole && one != other, "{key}");
        assert!(one.len() < whole.len() && other.len() < whole.len(), "{key}");
        assert_eq!(run(key, json!({ "enclosures": "+CAB9" })).unwrap_err(), "No enclosure named +CAB9", "{key}");
    }
    let text = |a: Value| String::from_utf8(run("step", a).unwrap()).unwrap();
    let both = text(json!({}));
    let (one, other) = (text(json!({ "enclosures": "+CAB1" })), text(json!({ "enclosures": "+CAB 2" })));
    let solids = |t: &str| t.matches("=FACETED_BREP(").count();
    assert_eq!(solids(&one) + solids(&other), solids(&both), "every solid is in one of the files");
    assert!(one.contains("PRODUCT('+CAB1','+CAB1'") && other.contains("PRODUCT('+CAB 2'"), "each names its product");
    let ifc = String::from_utf8(run("ifc", json!({ "enclosures": "+CAB 2" })).unwrap()).unwrap();
    assert_eq!(ifc.matches("=IFCELECTRICDISTRIBUTIONBOARD(").count(), 1);
    assert!(ifc.contains("'+CAB 2'") && !ifc.contains("'+CAB1'"));
}

/// An object has the same GlobalId in a file of its enclosure alone as in the file of all of them.
#[test]
fn an_ifc_file_of_one_enclosure_names_its_objects_as_the_whole_one() {
    let mut prj = two_enclosures();
    prj.info.id = "6f0f2c0e-3f0b-4b0e-9f0a-2f6d3f1c5a77".into();
    let ids = |only: Option<&[usize]>| -> std::collections::HashSet<String> {
        let t = String::from_utf8(crate::export3d::layout(&prj, Layout3d::Ifc, only, "panel.ifc")).unwrap();
        t.lines().filter(|l| l.contains("=IFCBUILDINGELEMENTPROXY(") || l.contains("=IFCELECTRICDISTRIBUTIONBOARD(")).filter_map(|l| l.split('\'').nth(1)).map(String::from).collect()
    };
    let (all, one, other) = (ids(None), ids(Some(&[0])), ids(Some(&[1])));
    assert!(!one.is_empty() && !other.is_empty() && one.is_disjoint(&other));
    assert_eq!(all, one.union(&other).cloned().collect());
}

#[test]
fn the_panel_layout_is_exported_as_a_file_per_enclosure() {
    let mut prj = two_enclosures();
    // The names of the files differ, also where those of the enclosures do not in a file name.
    let e = openecraft_core::panel::new_enclosure(&mut prj, "", "+cab_2");
    prj.layout.enclosures.push(e);
    let an = Analysis::build(&prj);
    let zip = builtin().into_iter().find(|e| e.name == "layout_3d_zip").unwrap();
    let run = |a: Value| (zip.run)(&prj, &an, &Args(&args(a))).map(|x| x.content.into_bytes());
    let names = |a: Value| openecraft_core::zip::read_zip(&run(a).unwrap()).unwrap().into_iter().map(|f| f.0).collect::<Vec<_>>();
    assert_eq!(names(json!({})), ["CAB1.stp", "CAB_2.stp", "cab_2_2.stp"]);
    assert_eq!(names(json!({ "enclosures": "+CAB 2", "type": "ifc" })), ["CAB_2.ifc"]);
    for (key, format) in Layout3d::KEYS.into_iter().zip(Layout3d::ALL) {
        let files = openecraft_core::zip::read_zip(&run(json!({ "type": key })).unwrap()).unwrap();
        for (i, (name, bytes)) in files.iter().enumerate() {
            assert!(name.ends_with(&format!(".{}", format.extension())), "{name}");
            assert_eq!(*bytes, crate::export3d::layout(&prj, format, Some(&[i]), name), "{name} is what the export of that enclosure writes");
        }
    }
    assert!(run(json!({ "type": "obj" })).unwrap_err().contains("obj"));
    assert!(run(json!({ "enclosures": "+CAB9" })).is_err());
    prj.layout.enclosures.clear();
    assert!((zip.run)(&prj, &an, &Args(&Map::new())).is_err(), "no layout");
}

#[test]
fn a_pdf_for_fast_web_view_keeps_what_it_shows() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let run = |name: &str, a: Value| {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        let a = args(a);
        openecraft_core::params::check(&e.params, &a).unwrap();
        (e.run)(&prj, &an, &Args(&a)).map(|out| out.into_bytes())
    };
    let web = |pdf: &[u8]| String::from_utf8_lossy(&pdf[..200]).contains("/Linearized 1");
    let plain = run("pdf", json!({ "pages": "1-3" })).unwrap();
    let fast = run("pdf", json!({ "pages": "1-3", "fast_web_view": true })).unwrap();
    assert!(web(&fast) && !web(&plain));
    for more in ["read_only", "pdfa"] {
        assert!(web(&run("pdf", json!({ "pages": "1-3", "fast_web_view": true, more: true })).unwrap()), "{more}");
    }
    assert!(run("pdf", json!({ "fast_web_view": true, "pdfa": true, "read_only": true })).is_err());
    let (a, b) = (openecraft_pdf::pdf_comments::read(&plain).unwrap(), openecraft_pdf::pdf_comments::read(&fast).unwrap());
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
}
