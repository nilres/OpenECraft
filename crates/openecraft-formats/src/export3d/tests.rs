use openecraft_core::panel::EnclosureExt;
use super::*;
use openecraft_core::panel::{self, ItemKind};
use openecraft_core::sample::demo_project;
use std::collections::HashSet;

#[test]
fn base64_and_step_reals() {
    assert_eq!(openecraft_core::document::base64_encode(b"Man"), "TWFu");
    assert_eq!(openecraft_core::document::base64_encode(b"Ma"), "TWE=");
    assert_eq!(openecraft_core::document::base64_encode(b"M"), "TQ==");
    assert_eq!(real(12.0), "12.");
    assert_eq!(real(-0.5), "-0.5");
    assert_eq!(real(1e-9), "0.");
}

#[test]
fn gltf_is_consistent() {
    let prj = demo_project();
    let text = gltf(&prj);
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["asset"]["version"], "2.0");
    let buffer = &v["buffers"][0];
    let len = buffer["byteLength"].as_u64().unwrap() as usize;
    let uri = buffer["uri"].as_str().unwrap();
    let data = uri.strip_prefix("data:application/octet-stream;base64,").unwrap();
    assert_eq!(data.len(), len.div_ceil(3) * 4);
    let views = v["bufferViews"].as_array().unwrap();
    let total: u64 = views.iter().map(|b| b["byteLength"].as_u64().unwrap()).sum();
    assert_eq!(total as usize, len);
    for a in v["accessors"].as_array().unwrap() {
        let view = &views[a["bufferView"].as_u64().unwrap() as usize];
        assert_eq!(a["count"].as_u64().unwrap() * 12, view["byteLength"].as_u64().unwrap());
    }
    // A root node per enclosure, a mesh node per solid.
    let solids: usize = scene(&prj).iter().map(|e| e.solids.len()).sum();
    assert_eq!(v["meshes"].as_array().unwrap().len(), solids);
    assert_eq!(v["scenes"][0]["nodes"].as_array().unwrap().len(), prj.layout.enclosures.len());
    assert!(v["materials"].as_array().unwrap().iter().any(|m| m["alphaMode"] == "BLEND"));
}

/// Every `#n` used in the data section of a STEP physical file (STEP, IFC) is defined once.
fn assert_references_defined(text: &str) {
    assert!(text.starts_with("ISO-10303-21;\nHEADER;") && text.ends_with("END-ISO-10303-21;\n"));
    let mut defined = HashSet::new();
    let mut used = HashSet::new();
    for line in text.lines().filter(|l| l.starts_with('#')) {
        let (id, body) = line.split_once('=').unwrap();
        assert!(defined.insert(id.to_string()), "{id} twice");
        let mut rest = body;
        while let Some(i) = rest.find('#') {
            let digits: String = rest[i + 1..].chars().take_while(|c| c.is_ascii_digit()).collect();
            used.insert(format!("#{digits}"));
            rest = &rest[i + 1 + digits.len()..];
        }
        assert!(line.ends_with(';'));
    }
    let missing: Vec<_> = used.difference(&defined).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

fn solid_count(prj: &Project) -> usize {
    scene(prj).iter().map(|e| e.solids.iter().filter(|s| !s.triangles.is_empty()).count()).sum()
}

#[test]
fn step_references_only_defined_entities() {
    let prj = demo_project();
    let text = step(&prj, "panel.stp");
    assert!(text.contains("FILE_SCHEMA(('AUTOMOTIVE_DESIGN"));
    assert_references_defined(&text);
    let solids: usize = scene(&prj).iter().map(|e| e.solids.iter().filter(|s| !s.triangles.is_empty()).count()).sum();
    assert_eq!(text.matches("=FACETED_BREP(").count(), solids);
    assert_eq!(text.matches("=STYLED_ITEM(").count(), solids);
    assert!(text.contains("FACETED_BREP('-K1'"));
}

#[test]
fn ifc_has_a_board_per_enclosure_and_an_element_per_solid() {
    let prj = demo_project();
    let text = ifc(&prj, "panel.ifc");
    assert!(text.contains("FILE_SCHEMA(('IFC4'))"));
    assert_references_defined(&text);
    assert_eq!(text.matches("=IFCELECTRICDISTRIBUTIONBOARD(").count(), prj.layout.enclosures.len());
    assert_eq!(text.matches("=IFCBUILDINGELEMENTPROXY(").count(), solid_count(&prj));
    assert_eq!(text.matches("=IFCTRIANGULATEDFACESET(").count(), solid_count(&prj));
    assert!(text.contains("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)"));
    // GlobalIds: 22 characters, unique, the same for every export.
    let ids: Vec<&str> = text.lines().filter(|l| l.contains("=IFC")).filter_map(|l| l.split('\'').nth(1)).filter(|s| s.len() == 22).collect();
    assert!(ids.len() > solid_count(&prj));
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
    assert_eq!(ifc(&prj, "panel.ifc"), text);
    // The IFC import reads it back: z up, all enclosures side by side.
    let mesh = openecraft_core::parts::parse_ifc(text.as_bytes()).unwrap();
    let height = prj.layout.enclosures.iter().map(|e| e.height + standing_out(e)).fold(0.0, f32::max);
    assert!((mesh.size()[2] - height).abs() < 0.01, "{:?}", mesh.size());
}

#[test]
fn ifc_strings_and_guids() {
    assert_eq!(ifc::guid(0), "0000000000000000000000");
    assert_eq!(ifc::guid(u128::MAX), "3$$$$$$$$$$$$$$$$$$$$$");
    assert_eq!(ifc::text("It's -K1"), "'It''s -K1'");
    assert_eq!(ifc::text("Größe"), "'Gr\\X2\\00F6\\X0\\\\X2\\00DF\\X0\\e'");
    assert_eq!(ifc::text("𠮷"), "'\\X4\\00020BB7\\X0\\'");
}

/// Directory entry: type, form, parameter pointer.
type DirectoryEntry = (u32, u32, usize);
/// Parameter record: DE pointer, text.
type ParameterRecord = (usize, String);

/// Directory entries and parameter records of an IGES file, after checking the
/// fixed-column layout.
fn iges_sections(text: &str) -> (Vec<DirectoryEntry>, Vec<ParameterRecord>) {
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.iter().all(|l| l.len() == 80), "80 columns");
    let count = |c: char| lines.iter().filter(|l| l.as_bytes()[72] == c as u8).count();
    let terminate = lines.last().unwrap();
    assert_eq!(&terminate[72..73], "T");
    let field = |s: &str| s[1..8].trim().parse::<usize>().unwrap();
    assert_eq!([field(&terminate[0..8]), field(&terminate[8..16]), field(&terminate[16..24]), field(&terminate[24..32])], [count('S'), count('G'), count('D'), count('P')]);
    let d: Vec<&str> = lines.iter().filter(|l| &l[72..73] == "D").copied().collect();
    let num = |s: &str| s.trim().parse::<usize>().unwrap();
    let entries = d.chunks(2).map(|e| (num(&e[0][0..8]) as u32, num(&e[1][32..40]) as u32, num(&e[0][8..16]))).collect();
    let params = lines.iter().filter(|l| &l[72..73] == "P").map(|l| (num(&l[64..72]), l[..64].trim_end().to_string())).collect();
    (entries, params)
}

#[test]
fn iges_solids_reference_existing_entities() {
    let prj = demo_project();
    let text = iges(&prj, "panel.igs");
    let (entries, params) = iges_sections(&text);
    // Closed meshes as solids, the others (the walls: overlapping boxes) as open shells.
    let solids = entries.iter().filter(|e| e.0 == 186).count();
    assert_eq!(solids + entries.iter().filter(|e| (e.0, e.1) == (514, 2)).count(), solid_count(&prj));
    assert!(solids > prj.layout.enclosures.len());
    assert_eq!(entries.iter().filter(|e| (e.0, e.1) == (402, 7)).count(), prj.layout.enclosures.len());
    // The parameters of each entity start at its pointer, with its type, and end with `;`.
    for (i, &(kind, _, first)) in entries.iter().enumerate() {
        let de = 2 * i + 1;
        assert_eq!(params[first - 1].0, de);
        assert!(params[first - 1].1.starts_with(&format!("{kind},")), "{kind}: {}", params[first - 1].1);
        let all: String = params.iter().filter(|p| p.0 == de).map(|p| p.1.as_str()).collect();
        assert!(all.ends_with(';'));
    }
    // An MSBO points to a closed shell, a face to a plane and a loop.
    let kind_at = |de: usize| entries[(de - 1) / 2].0;
    let fields = |de: usize| -> Vec<String> {
        let all: String = params.iter().filter(|p| p.0 == de).map(|p| p.1.as_str()).collect();
        all.trim_end_matches(';').split(',').map(str::to_string).collect()
    };
    let msbo = 2 * entries.iter().position(|e| e.0 == 186).unwrap() + 1;
    let shell: usize = fields(msbo)[1].parse().unwrap();
    assert_eq!((kind_at(shell), entries[(shell - 1) / 2].1), (514, 1));
    let face: usize = fields(shell)[2].parse().unwrap();
    let f = fields(face);
    assert_eq!((kind_at(f[1].parse().unwrap()), kind_at(f[4].parse().unwrap())), (190, 508));
    assert!(text.contains("2HMM"));
}

#[test]
fn iges_packs_parameters_and_dates() {
    assert_eq!(iges::pack(&["110".into(), "1.".into()], 64), ["110,1.;"]);
    let long: Vec<String> = (0..30).map(|i| format!("{i}.5")).collect();
    let lines = iges::pack(&long, 64);
    assert!(lines.len() > 1 && lines.iter().all(|l| l.len() <= 64));
    assert_eq!(lines.concat().split(',').count(), 30);
    let tetrahedron = [[1, 3, 2], [1, 2, 4], [2, 3, 4], [3, 1, 4]];
    assert!(iges::closed(&tetrahedron));
    assert!(!iges::closed(&tetrahedron[..3]));
    assert!(!iges::closed(&[[1, 2, 3], [1, 2, 4], [2, 3, 4], [3, 1, 4]]), "inconsistent orientation");
    assert_eq!(iges::timestamp("2026-10-23"), "20261023.000000");
    assert_eq!(iges::timestamp("23.10.26"), "20000101.000000");
}

#[test]
fn jt_holds_every_solid() {
    let prj = demo_project();
    let mesh = openecraft_jt::parse_jt(&jt(&prj)).unwrap();
    let triangles: usize = scene(&prj).iter().flat_map(|e| &e.solids).map(|s| s.triangles.len()).sum();
    assert!(mesh.triangles.len() > triangles / 2, "{} of {triangles}", mesh.triangles.len());
    // z up: the enclosure height (with the gland standing out of its bottom) is the
    // extent in z.
    let height = prj.layout.enclosures.iter().map(|e| e.height + standing_out(e)).fold(0.0, f32::max);
    assert!((mesh.size()[2] - height).abs() < 0.01, "{:?}", mesh.size());
}

#[test]
fn solidcraft_has_a_component_per_enclosure_and_a_body_per_solid() {
    let prj = demo_project();
    let scenes = scene(&prj);
    let design = openecraft_core::solidcraft::read(&solidcraft(&prj)).unwrap();
    let solids: Vec<&Solid> = scenes.iter().flat_map(|e| &e.solids).filter(|s| !s.triangles.is_empty()).collect();
    assert!(design.bodies.len() >= solids.len(), "{} bodies for {} solids", design.bodies.len(), solids.len());
    let triangles = |b: &openecraft_core::solidcraft::Body| match &b.shape {
        openecraft_core::solidcraft::Shape::Mesh { triangles, .. } => triangles.len(),
        openecraft_core::solidcraft::Shape::Brep(_) => 0,
    };
    assert_eq!(design.bodies.iter().map(triangles).sum::<usize>(), solids.iter().map(|s| s.triangles.len()).sum::<usize>());
    // z up, as JT: the extent in z is the enclosure height with the gland standing out
    // of its bottom.
    let z: Vec<f64> = design.bodies.iter().flat_map(|b| match &b.shape {
        openecraft_core::solidcraft::Shape::Mesh { positions, .. } => positions.iter().map(|p| p[2]).collect::<Vec<_>>(),
        openecraft_core::solidcraft::Shape::Brep(_) => Vec::new(),
    }).collect();
    let extent = z.iter().copied().fold(f64::MIN, f64::max) - z.iter().copied().fold(f64::MAX, f64::min);
    let height = prj.layout.enclosures.iter().map(|e| e.height + standing_out(e)).fold(0.0, f32::max);
    assert!((extent - f64::from(height)).abs() < 0.01, "{extent} instead of {height}");
    let files: std::collections::HashMap<String, Vec<u8>> = openecraft_core::zip::read_zip(&solidcraft(&prj)).unwrap().into_iter().collect();
    let doc: serde_json::Value = serde_json::from_slice(&files["document.json"]).unwrap();
    assert_eq!(doc["name"], prj.info.name.as_str());
    assert_eq!(doc["components"].as_array().unwrap().len(), scenes.len());
    assert_eq!(doc["components"][0]["name"], scenes[0].name.as_str());
    // The door is see-through.
    let door = scenes[0].solids.iter().find(|s| s.transparent).unwrap();
    assert_eq!(doc["appearances"]["bodies"][&door.name]["opacity"], 0.4);
}

#[test]
fn parasolid_has_a_body_per_closed_part() {
    let prj = demo_project();
    let text = parasolid(&prj);
    assert!(text.starts_with("**ABCDEFGHIJKLMNOPQRSTUVWXYZ") && text.contains("SCH=SCH_1300000_13006;"));
    assert!(text.lines().all(|l| l.len() <= 80));
    // The stream (newlines are not significant) starts with the root list of bodies.
    let stream: String = text.lines().skip_while(|l| !l.starts_with("T51")).collect();
    let tokens: Vec<&str> = stream.split_once("SCH_1300000_13006").unwrap().1.split(' ').collect();
    assert_eq!((tokens[0], tokens[1]), ("0", "74"));
    let bodies: usize = tokens[2].parse().unwrap();
    // Every box of a wall, plate, rail or device is a solid of its own.
    let solids = scene(&prj).iter().flat_map(|e| &e.solids).count();
    assert!(bodies >= solids, "{bodies} bodies for {solids} solids");
}

#[test]
fn empty_layouts_export_empty_files() {
    let prj = Project::default();
    let v: serde_json::Value = serde_json::from_str(&gltf(&prj)).unwrap();
    assert_eq!(v["meshes"].as_array().unwrap().len(), 0);
    assert!(step(&prj, "x.stp").contains("FACETED_BREP_SHAPE_REPRESENTATION"));
    assert!(!ifc(&prj, "x.ifc").contains("IFCRELCONTAINEDINSPATIALSTRUCTURE"));
    assert_eq!(iges_sections(&iges(&prj, "x.igs")).0.len(), 0);
    assert!(openecraft_jt::parse_jt(&jt(&prj)).is_err());
    assert!(openecraft_core::solidcraft::read(&solidcraft(&prj)).unwrap_err().contains("no bodies"));
    assert!(parasolid(&prj).trim_end().ends_with("1 0"));
}

#[test]
fn the_ifc_site_has_the_name_and_place_of_the_plot() {
    let mut prj = demo_project();
    assert!(ifc(&prj, "x.ifc").contains(",'Site',$,$,#"), "no plot: a site without a place");
    prj.layout.plot.name = "Flur 3, 112/4".into();
    prj.layout.plot.reference = Some(openecraft_core::panel::GeoReference { height: 54.25, latitude: Some(52.520_008), longitude: Some(-13.404_954), ..Default::default() });
    let text = ifc(&prj, "x.ifc");
    assert!(text.contains(",'Flur 3, 112/4',$,$,#"), "{text}");
    assert!(text.contains(".ELEMENT.,(52,31,12,28800),(-13,-24,-17,-834400),54250.0,$,$)"), "{text}");
    assert_references_defined(&text);
}

/// How far the cable glands in the bottom of an enclosure stand out of it.
fn standing_out(e: &openecraft_core::panel::Enclosure) -> f32 {
    e.items.iter().filter(|i| i.kind == ItemKind::Accessory && i.face == openecraft_core::panel::Face::Bottom).map(|i| (-i.z - e.wall()).max(0.0)).fold(0.0, f32::max)
}

#[test]
fn a_part_models_colours_are_exported_to_gltf() {
    use openecraft_core::parts::vec3::box_triangles;
    // A project part painted grey with a green block in front.
    let (grey, green) = ([128, 128, 128], [0, 160, 60]);
    let mut prj = demo_project();
    let it = prj.layout.enclosures[0].items.iter().find(|i| i.kind == ItemKind::Device && !i.part.is_empty() && !i.tag.is_empty() && panel::device_mesh(&prj, i).is_some()).unwrap().clone();
    let mut part = panel::part_by_number(&prj, &it.part).map(std::borrow::Cow::into_owned).unwrap_or_default();
    part.number = it.part.clone();
    let mut mesh = openecraft_core::parts::Mesh3d::default();
    for (color, tris) in [(grey, box_triangles([0.0, 0.0, 0.0], [10.0, 10.0, 8.0])), (green, box_triangles([2.0, 2.0, 8.0], [8.0, 8.0, 10.0]))] {
        for tri in tris {
            let base = mesh.vertices.len() as u32;
            mesh.vertices.extend(tri);
            mesh.triangles.push([base, base + 1, base + 2]);
            mesh.colors.push(color);
        }
    }
    part.model_3d = Some(mesh.into());
    prj.parts.retain(|p| p.number != it.part);
    prj.parts.push(part);
    let solids = &scene(&prj)[0].solids;
    let solid = solids.iter().find(|s| s.name == it.tag).unwrap();
    assert_eq!(solid.colors.len(), solid.triangles.len());
    assert!(solid.colors.contains(&grey) && solid.colors.contains(&green));
    let v: serde_json::Value = serde_json::from_str(&gltf(&prj)).unwrap();
    let mesh = v["meshes"].as_array().unwrap().iter().find(|m| m["name"] == it.tag.as_str()).unwrap();
    let primitives = mesh["primitives"].as_array().unwrap();
    // The model's colours first, then those of what the device adds (terminals, …).
    assert_eq!(primitives.len(), solid.by_color().len());
    let factor = |p: &serde_json::Value| v["materials"][p["material"].as_u64().unwrap() as usize]["pbrMetallicRoughness"]["baseColorFactor"].clone();
    let rgb = |c: [u8; 3]| c.map(|x| format!("{:.4}", x as f32 / 255.0).parse::<f64>().unwrap());
    let colours: Vec<[f64; 3]> = primitives.iter().map(|p| std::array::from_fn(|k| factor(p)[k].as_f64().unwrap())).collect();
    assert_eq!(colours[..2], [rgb(grey), rgb(green)]);
    // Solids in one colour keep a single primitive.
    assert!(v["meshes"].as_array().unwrap().iter().filter(|m| m["name"] == "+A1 mounting plate").all(|m| m["primitives"].as_array().unwrap().len() == 1));
}

#[test]
fn the_harness_bundle_is_exported_in_3d() {
    let mut prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    openecraft_core::harness::topology::store(&mut prj, &an, "-WH1").unwrap();
    let g = harness_gltf(&prj, &an, None).unwrap();
    assert!(g.contains("\"version\":\"2.0\"") && g.contains("\"-WH1\""));
    assert!(serde_json::from_str::<serde_json::Value>(&g).is_ok());
    assert!(!harness_jt(&prj, &an, Some("-WH1")).unwrap().is_empty());
    assert!(!openecraft_core::solidcraft::read(&harness_solidcraft(&prj, &an, Some("-WH1")).unwrap()).unwrap().bodies.is_empty());
}

#[test]
fn placed_copper_bars_are_solids_of_the_exports() {
    let mut prj = demo_project();
    let e = prj.layout.enclosures[0].name.clone();
    let bar = |id, name: &str, place| openecraft_core::manufacturing::CopperBar {
        id,
        enclosure: e.clone(),
        name: name.into(),
        width: 30.0,
        thickness: 10.0,
        count: 3,
        segments: vec![200.0, 150.0],
        bends: vec![openecraft_core::manufacturing::Bend { angle: 90.0, ..Default::default() }],
        place,
        ..Default::default()
    };
    let place = openecraft_core::manufacturing::BarPlace { at: [50.0, 60.0, 5.0], pitch: [0.0, 50.0, 0.0], ..Default::default() };
    prj.layout.manufacturing.bars = vec![bar(1, "L1", Some(place)), bar(2, "L2", None)];
    let solids = openecraft_core::export3d::enclosure_item_solids(&prj, &prj.layout.enclosures[0]);
    let copper: Vec<&Solid> = solids.iter().filter(|(_, s)| s.name.starts_with("Copper bar")).map(|(_, s)| s).collect();
    assert_eq!(copper.len(), 1, "only the placed bar");
    assert_eq!((copper[0].name.as_str(), copper[0].color), ("Copper bar L1", panel::busbars::COPPER));
    // Three bars of two stretches and six steps of the bend: four sides each, two ends.
    assert_eq!(copper[0].triangles.len(), 3 * (8 * 4 + 2) * 2);
    let text = step(&prj, "panel.stp");
    assert!(text.contains("FACETED_BREP('Copper bar L1'"));
    assert_references_defined(&text);
    assert!(ifc(&prj, "panel.ifc").contains("'Copper bar L1'"));
    assert!(gltf(&prj).contains("\"Copper bar L1\""));
}

/// The entities of an IFC with a GlobalId: type, GlobalId and the arguments after it.
fn rooted(text: &str) -> Vec<(&str, &str, &str)> {
    text.lines()
        .filter_map(|l| {
            let (kind, args) = l.split_once('=')?.1.split_once("('")?;
            Some((kind, args.get(..22).filter(|_| args[22..].starts_with("',"))?, &args[24..]))
        })
        .collect()
}

fn global_ids(text: &str) -> HashSet<&str> {
    let all = rooted(text);
    let ids: HashSet<&str> = all.iter().map(|(_, id, _)| *id).collect();
    assert_eq!(ids.len(), all.len(), "GlobalIds twice");
    assert!(ids.iter().all(|id| ('0'..='3').contains(&id.chars().next().unwrap())), "more than 128 bits");
    ids
}

/// The GlobalId an object of the project has by its GUID in the other exchange files.
fn global_id(prj: &Project, id: u64) -> String {
    ifc::guid(u128::from_str_radix(&prj.guid(id).replace('-', ""), 16).unwrap())
}

/// The demo project as a file has it: with an ID.
fn demo_with_id() -> Project {
    let mut prj = demo_project();
    prj.info.id = "01a2a1fa-7ef7-72e7-bd7c-6c51e5019d02".into();
    prj
}

#[test]
fn ifc_ids_stay_when_devices_are_added_moved_renamed_and_removed() {
    let mut prj = demo_with_id();
    let first = ifc(&prj, "x.ifc");
    let before = global_ids(&first);
    let k1 = prj.layout.enclosures[0].items.iter().position(|i| i.tag == "-K1").unwrap();
    let named = |text: &str, name: &str| rooted(text).iter().filter(|(_, _, rest)| rest.starts_with(&format!("$,'{name}',"))).map(|(_, id, _)| id.to_string()).collect::<Vec<_>>();
    // An element is the panel item, a board the enclosure.
    let (item, board) = (prj.layout.enclosures[0].items[k1].id, prj.layout.enclosures[0].id);
    assert_eq!(named(&first, "-K1"), [global_id(&prj, item)]);
    assert_eq!(named(&first, &prj.layout.enclosures[0].name), [global_id(&prj, board)]);

    // The same device once more in front of all others: one new element, the rest as before.
    let mut again = prj.layout.enclosures[0].items[k1].clone();
    again.id = prj.new_id();
    prj.layout.enclosures[0].items.insert(0, again.clone());
    let text = ifc(&prj, "x.ifc");
    let after = global_ids(&text);
    let new: Vec<_> = rooted(&text).into_iter().filter(|(kind, id, _)| *kind == "IFCBUILDINGELEMENTPROXY" && !before.contains(id)).map(|(_, id, _)| id).collect();
    assert_eq!(new, [global_id(&prj, again.id)]);
    assert!(before.is_subset(&after));

    // Moved and renamed, and the enclosure and the project with it: the same ids.
    prj.layout.enclosures[0].items[k1 + 1].x += 25.0;
    openecraft_core::ops::rename_device(&mut prj, "-K1", "-K7");
    prj.layout.enclosures[0].name = "+OTHER".into();
    prj.info.name = "Another name".into();
    let text = ifc(&prj, "x.ifc");
    assert_eq!(global_ids(&text), after);
    assert_eq!(named(&text, "-K7"), [global_id(&prj, again.id), global_id(&prj, item)]);

    // Without the item its id is gone, no other.
    prj.layout.enclosures[0].items.remove(0);
    assert_eq!(global_ids(&ifc(&prj, "x.ifc")), before);
}

#[test]
fn ifc_ids_are_unique_for_items_of_several_solids_and_in_damaged_files() {
    use openecraft_core::panel::PanelItem;
    let mut prj = demo_with_id();
    let busbar = prj.new_id();
    let e = &mut prj.layout.enclosures[0];
    let board = e.id;
    e.items.push(PanelItem { id: busbar, kind: ItemKind::Busbar, x: 50.0, y: 50.0, w: 400.0, h: 150.0, d: 40.0, ..Default::default() });
    let text = ifc(&prj, "x.ifc");
    global_ids(&text);
    let of = |name: &str| rooted(&text).iter().find(|(_, _, rest)| rest.starts_with(&format!("$,'{name}',"))).map(|(_, id, _)| id.to_string());
    assert_eq!(of("Busbar"), Some(global_id(&prj, busbar)));
    assert!(of("Busbar holder").is_some_and(|id| id != global_id(&prj, busbar)));
    // Two items with one id, one with that of its enclosure and one without.
    for (it, id) in prj.layout.enclosures[0].items.iter_mut().zip([busbar, board, 0]) {
        it.id = id;
    }
    global_ids(&ifc(&prj, "x.ifc"));
}

#[test]
fn ifc_ids_of_another_project_differ_and_a_project_without_an_id_keeps_its_own() {
    let prj = demo_with_id();
    let (a, mut copy) = (ifc(&prj, "x.ifc"), prj.clone());
    copy.renew_id();
    assert!(global_ids(&a).is_disjoint(&global_ids(&ifc(&copy, "x.ifc"))));
    // As written before the ids of the project were used: by the number of the line.
    copy.info.id.clear();
    let text = ifc(&copy, "x.ifc");
    global_ids(&text);
    for line in ["#8=IFCPROJECT('02UZ1pwOrza1p_v$LZgjTO',$,", "#19=IFCELECTRICDISTRIBUTIONBOARD('1r_kbwyrqdVFgQ_N7V2CX6',$,", "#170=IFCBUILDINGELEMENTPROXY('17AMCKTKUt0fjANTjmyZ9h',$,'-K1',"] {
        assert!(text.contains(line), "{line}");
    }
}

/// The properties of the element or board with the GlobalId `id`: name, value and unit as written.
fn properties(text: &str, id: &str) -> Vec<(String, String)> {
    let entities: HashMap<&str, &str> = text.lines().filter_map(|l| l.split_once('=')).collect();
    let (element, _) = entities.iter().find(|(_, e)| e.contains(&format!("('{id}',"))).unwrap();
    let sets: Vec<&str> = entities.values().filter(|e| e.starts_with("IFCRELDEFINESBYPROPERTIES(") && e.contains(&format!(",({element}),"))).filter_map(|e| e.trim_end_matches(");").rsplit(',').next()).collect();
    assert!(sets.len() <= 1, "one set an element: {sets:?}");
    let Some(set) = sets.first() else { return Vec::new() };
    let list = entities[set].split_once(",'OpenECraft_Part',$,(").unwrap().1.trim_end_matches("));");
    list.split(',').map(|p| entities[p].trim_start_matches("IFCPROPERTYSINGLEVALUE('").trim_end_matches(");").split_once("',$,").unwrap()).map(|(name, value)| (name.to_string(), value.to_string())).collect()
}

#[test]
fn ifc_devices_rails_and_enclosures_have_their_part_data() {
    use openecraft_core::panel::PanelItem;
    let mut prj = demo_with_id();
    let part = |number: &str| openecraft_core::parts::Part { number: number.into(), ..Default::default() };
    prj.parts.push(openecraft_core::parts::Part { manufacturer: "Müller & Söhne".into(), type_number: "T'1".into(), description: "Schütz 4 kW".into(), weight: 0.35, ..part("X.FULL") });
    prj.parts.push(openecraft_core::parts::Part { weight: 12.0, ..part("X.HEAVY") });
    let ids: Vec<u64> = (0..6).map(|_| prj.new_id()).collect();
    let item = |k: usize, kind, tag: &str, part: &str| PanelItem { id: ids[k], kind, tag: tag.into(), part: part.into(), x: 50.0, y: 50.0, w: 40.0, h: 60.0, d: 40.0, ..Default::default() };
    let e = &mut prj.layout.enclosures[0];
    e.items = vec![
        item(0, ItemKind::Device, "-K1Ω", "X.FULL"),
        PanelItem { w: 500.0, ..item(1, ItemKind::Rail, "", "X.HEAVY") },
        item(2, ItemKind::Duct, "", ""),
        item(3, ItemKind::Device, "-K2", "NOT.THERE"),
        PanelItem { w: 250.0, ..item(4, ItemKind::Busbar, "", "X.HEAVY") },
        item(5, ItemKind::Device, "-K9", ""),
    ];
    (e.part, e.device_tag) = ("X.HEAVY".into(), "-U1".into());
    let board = e.id;
    let text = ifc(&prj, "x.ifc");
    assert_references_defined(&text);
    global_ids(&text);
    let kg = text.lines().find(|l| l.contains("IFCSIUNIT(*,.MASSUNIT.,.KILO.,.GRAM.)")).unwrap().split('=').next().unwrap();
    let of = |id: u64| properties(&text, &global_id(&prj, id));
    let set = |values: &[(&str, &str)]| values.iter().map(|(n, v)| (n.to_string(), v.replace("kg", kg))).collect::<Vec<_>>();
    assert_eq!(
        of(ids[0]),
        set(&[
            ("DeviceTag", "IFCIDENTIFIER('-K1\\X2\\03A9\\X0\\'),$"),
            ("PartNumber", "IFCIDENTIFIER('X.FULL'),$"),
            ("Manufacturer", "IFCLABEL('M\\X2\\00FC\\X0\\ller & S\\X2\\00F6\\X0\\hne'),$"),
            ("TypeNumber", "IFCLABEL('T''1'),$"),
            ("Description", "IFCTEXT('Sch\\X2\\00FC\\X0\\tz 4 kW'),$"),
            ("Weight", "IFCMASSMEASURE(0.35),kg"),
        ])
    );
    // 12 kg a metre: a rail and a busbar weigh what their cut length does.
    let heavy = |weight: &str| set(&[("PartNumber", "IFCIDENTIFIER('X.HEAVY'),$"), ("Weight", weight)]);
    assert_eq!(of(ids[1]), heavy("IFCMASSMEASURE(6.),kg"));
    assert_eq!(of(ids[2]), [], "a duct without a part");
    assert_eq!(of(ids[3]), set(&[("DeviceTag", "IFCIDENTIFIER('-K2'),$"), ("PartNumber", "IFCIDENTIFIER('NOT.THERE'),$")]));
    assert_eq!(of(ids[5]), set(&[("DeviceTag", "IFCIDENTIFIER('-K9'),$")]));
    assert_eq!(of(board), set(&[("DeviceTag", "IFCIDENTIFIER('-U1'),$"), ("PartNumber", "IFCIDENTIFIER('X.HEAVY'),$"), ("Weight", "IFCMASSMEASURE(12.),kg")]));
    // The bars of the busbar have its data, its holders not: the weight counts once.
    assert_eq!(of(ids[4]), heavy("IFCMASSMEASURE(3.),kg"));
    assert_eq!(text.matches("'Weight',").count(), 4);
}

#[test]
fn ifc_part_data_of_variants_and_of_devices_placed_without_a_part() {
    let mut prj = demo_with_id();
    let base = openecraft_core::parts::Part { number: "X.BASE".into(), manufacturer: "Maker".into(), type_number: "B".into(), weight: 0.5, ..Default::default() };
    let variant = openecraft_core::parts::Part { number: "X.BASE.24V".into(), variant_of: "X.BASE".into(), type_number: "B24".into(), ..Default::default() };
    prj.parts.extend([base, variant]);
    let (id, tag) = { let it = prj.layout.enclosures[0].items.iter_mut().find(|i| i.tag == "-K1").unwrap(); it.part.clear(); (it.id, it.tag.clone()) };
    prj.devices.get_mut(&tag).unwrap().parts[0].number = "X.BASE.24V".into();
    let text = ifc(&prj, "x.ifc");
    let found = properties(&text, &global_id(&prj, id));
    let value = |name: &str| found.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
    assert_eq!([value("PartNumber"), value("Manufacturer"), value("TypeNumber")], [Some("IFCIDENTIFIER('X.BASE.24V'),$"), Some("IFCLABEL('Maker'),$"), Some("IFCLABEL('B24'),$")]);
    assert!(value("Weight").is_some_and(|w| w.starts_with("IFCMASSMEASURE(0.5),#")), "{found:?}");
}
