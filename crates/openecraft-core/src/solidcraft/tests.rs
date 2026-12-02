use super::*;
use crate::zip::{read_zip, ZipWriter};

fn tetrahedron() -> Vec<[[f32; 3]; 3]> {
    let p = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0], [0.0, 0.0, 10.0]];
    vec![[p[0], p[2], p[1]], [p[0], p[1], p[3]], [p[0], p[3], p[2]], [p[1], p[2], p[3]]]
}

fn mesh_of(body: &Body) -> (&Vec<[f64; 3]>, &Vec<[u32; 3]>) {
    match &body.shape {
        Shape::Mesh { positions, triangles } => (positions, triangles),
        Shape::Brep(_) => panic!("not a mesh"),
    }
}

#[test]
fn written_designs_read_back() {
    let tris = tetrahedron();
    let groups = [
        Group { name: "=A1", bodies: vec![MeshBody { name: "-K1", color: [200, 30, 40], transparent: false, triangles: &tris }, MeshBody { name: "-K1", color: [0; 3], transparent: true, triangles: &tris }] },
        Group { name: "", bodies: vec![MeshBody { name: "", color: [1, 2, 3], transparent: false, triangles: &[] }] },
    ];
    let bytes = write("Plant", &groups);
    let files: HashMap<String, Vec<u8>> = read_zip(&bytes).unwrap().into_iter().collect();
    assert_eq!(files["container.json"], br#"{"format":"solidcraft-container/1"}"#);
    let doc: Value = serde_json::from_slice(&files["document.json"]).unwrap();
    assert_eq!(doc["format"], FORMAT);
    assert_eq!(doc["name"], "Plant");
    assert_eq!(doc["components"].as_array().unwrap().len(), 2);
    assert_eq!(doc["components"][1]["name"], "Group");
    assert_eq!(doc["features"].as_array().unwrap().len(), 1, "a group without triangles has no mesh feature");
    let feature = &doc["features"][0];
    assert_eq!(feature["type"], "mesh_import");
    assert_eq!(feature["body_names"], json!(["-K1", "-K1 (2)"]));
    assert_eq!(doc["appearances"]["bodies"]["-K1"], json!({ "name": "Custom", "color": [200, 30, 40], "opacity": 1.0 }));
    assert_eq!(doc["appearances"]["bodies"]["-K1 (2)"]["opacity"], 0.4);
    // Ids are unique and below next_id.
    let ids: Vec<u64> = ["components", "occurrences", "features"].iter().flat_map(|k| doc[k].as_array().unwrap().iter().map(|v| v["id"].as_u64().unwrap())).collect();
    assert!(ids.iter().all(|&i| i < doc["next_id"].as_u64().unwrap()));
    assert_eq!(ids.len(), ids.iter().collect::<std::collections::HashSet<_>>().len());
    // A blob is named by its SHA-256; equal meshes share it.
    let blob = feature["meshes"][0]["mesh_blob"].as_str().unwrap();
    assert_eq!(blob, format!("blobs/{}.mesh", sha256(&files[blob])));
    assert_eq!(feature["meshes"][1]["mesh_blob"], blob);

    let design = read(&bytes).unwrap();
    assert_eq!(design.bodies.len(), 2);
    assert_eq!(design.bodies[0].name, "-K1");
    assert_eq!(design.bodies[0].placements, vec![IDENTITY]);
    let (positions, triangles) = mesh_of(&design.bodies[0]);
    assert_eq!(positions.len(), 4, "corners merged");
    assert_eq!(triangles.len(), 4);
    assert_eq!(positions[triangles[3][2] as usize], [0.0, 0.0, 10.0]);
}

fn design_json(features: Value, occurrences: Value) -> Vec<u8> {
    json!({ "format": "solidcraft/76", "name": "x", "units": "mm", "features": features, "occurrences": occurrences }).to_string().into_bytes()
}

fn inline_mesh(component: u64) -> Value {
    json!({ "id": 5, "type": "mesh_import", "body_names": ["m"], "component": component,
            "meshes": [{ "name": "m", "positions": [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], "triangles": [0, 1, 2] }] })
}

#[test]
fn json_designs_place_their_mesh_bodies() {
    // Component 3 placed in component 7 (turned a quarter about z), which is placed twice.
    let quarter = json!([[0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
    let shift = |x: f64| json!([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [x, 0.0, 0.0, 1.0]]);
    let occurrences = json!([
        { "id": 4, "component": 3, "parent": 7, "transform": quarter },
        { "id": 8, "component": 7, "parent": 0, "transform": shift(100.0) },
        { "id": 9, "component": 7, "parent": 0, "transform": shift(200.0) },
        { "id": 10, "component": 7, "parent": 0, "transform": shift(300.0), "suppressed": true },
    ]);
    let design = read(&design_json(json!([inline_mesh(3)]), occurrences)).unwrap();
    let body = &design.bodies[0];
    assert_eq!(body.name, "m");
    let placed: Vec<[f64; 3]> = body.placements.iter().map(|m| transform(m, [1.0, 0.0, 0.0])).collect();
    assert_eq!(placed, vec![[100.0, 1.0, 0.0], [200.0, 1.0, 0.0]]);
    // A component placed nowhere stays where it was modelled.
    assert_eq!(read(&design_json(json!([inline_mesh(42)]), json!([]))).unwrap().bodies[0].placements, vec![IDENTITY]);
}

#[test]
fn designs_of_features_need_their_model() {
    let box_feature = json!({ "id": 1, "type": "box", "body_names": ["Body1"], "length": "20" });
    let err = read(&design_json(json!([box_feature, inline_mesh(0)]), json!([]))).unwrap_err();
    assert!(err.contains("without its model"), "{err}");
    let suppressed = json!({ "id": 1, "type": "box", "body_names": ["Body1"], "suppressed": true });
    assert!(read(&design_json(json!([suppressed, inline_mesh(0)]), json!([]))).is_ok());
    assert!(read(&design_json(json!([]), json!([]))).unwrap_err().contains("no bodies"));
}

#[test]
fn other_files_are_refused() {
    assert!(read(b"").unwrap_err().contains("Not a SolidCraft design"));
    assert!(read(br#"{"format": "something/1"}"#).unwrap_err().contains("Not a SolidCraft design"));
    let mut zip = ZipWriter::new("2026-12-02");
    zip.add("document.json", &design_json(json!([inline_mesh(0)]), json!([])));
    assert!(read(&zip.finish()).unwrap_err().contains("Not a SolidCraft design"), "no container.json");
    let bad_index = json!({ "id": 5, "type": "mesh_import", "meshes": [{ "name": "m", "positions": [0.0, 0.0, 0.0], "triangles": [0, 1, 2] }] });
    assert!(read(&design_json(json!([bad_index]), json!([]))).unwrap_err().contains("damaged"));
    let missing_blob = json!({ "id": 5, "type": "mesh_import", "meshes": [{ "name": "m", "mesh_blob": "blobs/x.mesh" }] });
    assert!(read(&design_json(json!([missing_blob]), json!([]))).unwrap_err().contains("damaged"));
}

#[test]
fn mesh_files_are_checked() {
    let blob = mesh_blob(&tetrahedron());
    assert_eq!(mesh(&blob).unwrap().1.len(), 4);
    assert!(mesh(&blob[..blob.len() - 1]).is_err(), "cut short");
    let mut huge = blob.clone();
    huge[8..16].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(mesh(&huge).is_err());
    let mut out_of_range = blob.clone();
    let n = out_of_range.len();
    out_of_range[n - 4..].copy_from_slice(&99u32.to_le_bytes());
    assert!(mesh(&out_of_range).is_err());
}

/// A value in the tagged encoding of the B-rep records.
fn encode(v: &Value, out: &mut Vec<u8>) {
    match v {
        Value::Null => out.push(0),
        Value::Bool(true) => out.push(1),
        Value::Bool(false) => out.push(2),
        Value::Number(n) if n.is_u64() => {
            out.push(4);
            out.extend(n.as_u64().unwrap().to_le_bytes());
        }
        Value::Number(n) if n.is_i64() => {
            out.push(3);
            out.extend(n.as_i64().unwrap().to_le_bytes());
        }
        Value::Number(n) => {
            out.push(5);
            out.extend(n.as_f64().unwrap().to_le_bytes());
        }
        Value::String(s) => {
            out.push(6);
            out.extend((s.len() as u32).to_le_bytes());
            out.extend(s.as_bytes());
        }
        Value::Array(a) => {
            out.push(7);
            out.extend((a.len() as u32).to_le_bytes());
            a.iter().for_each(|x| encode(x, out));
        }
        Value::Object(m) => {
            out.push(8);
            out.extend((m.len() as u32).to_le_bytes());
            for (k, x) in m {
                out.extend((k.len() as u32).to_le_bytes());
                out.extend(k.as_bytes());
                encode(x, out);
            }
        }
    }
}

/// A unit square face (a sheet) as a B-rep record.
fn square_record() -> Vec<u8> {
    let edge = |a: usize, b: usize, s: [f64; 3], e: [f64; 3]| json!({ "curve": { "kind": "line", "start": s, "end": e }, "interval": [0.0, 1.0], "vertices": [a, b], "tolerance": 1e-5 });
    let p = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    let coedges: Vec<Value> = [3, 2, 1, 0].iter().map(|e| json!({ "edge": e, "forward": false })).collect();
    let solid = json!({
        "vertices": p.iter().map(|p| json!({ "point": p })).collect::<Vec<_>>(),
        "edges": [edge(0, 1, p[0], p[1]), edge(1, 2, p[1], p[2]), edge(2, 3, p[2], p[3]), edge(3, 0, p[3], p[0])],
        "faces": [{ "domain": [[0.0, 1.0], [0.0, 1.0]], "surface": { "kind": "plane", "origin": [0.0, 0.0, 0.0], "u_axis": [1.0, 0.0, 0.0], "v_axis": [0.0, 1.0, 0.0] },
                    "loops": [{ "kind": "edges", "edges": coedges }] }],
        "shells": [{ "kind": "faces", "faces": [{ "face": 0, "forward": false }], "wires": [] }],
        "regions": [], "version": 5, "tolerance": 1e-5,
    });
    let mut out = b"SCBREP05".to_vec();
    encode(&json!({ "metadata": { "version": 1, "big": u64::MAX, "small": -3 }, "runtime": null, "solid": solid }), &mut out);
    out
}

fn cache_mesh() -> Vec<u8> {
    let header = br#"{"color":null,"corner_normals":0,"paint":null,"positions":3,"triangles":1}"#;
    let mut out = MESH_MAGIC.to_vec();
    out.extend((header.len() as u32).to_le_bytes());
    out.extend(header);
    for c in [0.0f64, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0] {
        out.extend(c.to_le_bytes());
    }
    for i in [0u32, 1, 2] {
        out.extend(i.to_le_bytes());
    }
    out
}

fn container(model: Option<Value>, bodies: &[u8], features: Value) -> Vec<u8> {
    let occurrences = json!([{ "id": 4, "component": 3, "parent": 0, "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 5.0, 1.0]] }]);
    let mut zip = ZipWriter::new("1980-01-01");
    zip.add("container.json", br#"{"format":"solidcraft-container/1"}"#);
    zip.add("document.json", &design_json(features, occurrences));
    if let Some(model) = model {
        zip.add("cache/model.json", model.to_string().as_bytes());
        zip.add("cache/bodies.bin", bodies);
    }
    zip.finish()
}

#[test]
fn the_model_cache_gives_the_bodies_of_the_last_state() {
    let (record, mesh) = (square_record(), cache_mesh());
    let mut bin = record.clone();
    bin.extend(&mesh);
    let model = json!({
        "format": "solidcraft-model-cache/10",
        "bodies": [[0], [1]],
        "slices": [[0, record.len()], [record.len(), mesh.len()]],
        "model": {
            "model_bodies": [{ "body": 1, "component": 0, "name": "Old" }, { "body": 0, "component": 0, "name": "Sheet" }, { "body": 1, "component": 3, "name": "Mesh" }],
            "states": [{ "bodies": [[0, 1]] }, { "bodies": [[1, 2]] }],
        },
    });
    let box_feature = json!([{ "id": 1, "type": "box", "body_names": ["Sheet"] }]);
    let design = read(&container(Some(model.clone()), &bin, box_feature.clone())).unwrap();
    let names: Vec<&str> = design.bodies.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Sheet", "Mesh"]);
    let Shape::Brep(brep) = &design.bodies[0].shape else { panic!("B-rep expected") };
    assert_eq!((brep.vertices.len(), brep.edges.len(), brep.faces.len()), (4, 4, 1));
    assert_eq!(brep.edges[1].curve, Curve::Line { start: [1.0, 0.0, 0.0], end: [1.0, 1.0, 0.0] });
    assert_eq!(brep.faces[0].loops[0].edges[0], Coedge { edge: 3, forward: false });
    assert!(!brep.shells[0].faces[0].forward);
    assert_eq!(mesh_of(&design.bodies[1]).0[1], [2.0, 0.0, 0.0]);
    assert_eq!(transform(&design.bodies[1].placements[0], [0.0; 3]), [0.0, 0.0, 5.0]);

    // A damaged model is passed over for the design's own meshes.
    let damaged = container(Some(model), &bin[..bin.len() - 3], json!([inline_mesh(0)]));
    assert_eq!(read(&damaged).unwrap().bodies[0].name, "m");
    assert!(read(&container(None, &[], box_feature)).unwrap_err().contains("without its model"));
}

#[test]
fn damaged_records_are_refused() {
    let record = square_record();
    for cut in [8, 9, 20, record.len() - 1] {
        assert!(shape(&record[..cut]).is_err(), "{cut}");
    }
    let mut unknown = record.clone();
    unknown[8] = 42;
    assert!(shape(&unknown).is_err());
    // A list claiming more entries than there are bytes.
    let mut long = b"SCBREP05".to_vec();
    long.push(7);
    long.extend(u32::MAX.to_le_bytes());
    assert!(shape(&long).is_err());
    let mut deep = b"SCBREP05".to_vec();
    for _ in 0..1000 {
        deep.push(7);
        deep.extend(1u32.to_le_bytes());
    }
    deep.push(0);
    assert!(shape(&deep).is_err());
}
