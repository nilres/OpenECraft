use super::*;

const PARTS: &[u8] = include_bytes!("parts.sc");
const ASSEMBLY: &[u8] = include_bytes!("assembly.sc");
const ROUNDED: &[u8] = include_bytes!("rounded.sc");

fn volume(mesh: &Mesh3d) -> f64 {
    let v = |i: u32| mesh.vertices[i as usize].map(f64::from);
    mesh.triangles.iter().map(|t| dot(v(t[0]), cross(v(t[1]), v(t[2]))) / 6.0).sum()
}

fn size(mesh: &Mesh3d) -> [f32; 3] {
    let (min, max) = mesh.bounds();
    [0, 1, 2].map(|k| max[k] - min[k])
}

fn assert_near(a: f64, b: f64, share: f64, what: &str) {
    assert!((a - b).abs() <= b.abs() * share, "{what}: {a} instead of {b}");
}

fn assert_size(mesh: &Mesh3d, expected: [f32; 3]) {
    let s = size(mesh);
    assert!((0..3).all(|k| (s[k] - expected[k]).abs() < 0.05), "{s:?} instead of {expected:?}");
}

/// A box with a rounded edge and a blind hole, a truncated cone and a sphere, as
/// SolidCraft saved them (volumes as it measures them).
#[test]
fn parts_are_tessellated_closed_and_outward() {
    let mesh = parse_solidcraft(PARTS).unwrap();
    assert_size(&mesh, [96.0, 36.0, 26.0]);
    assert_near(volume(&mesh), 23640.0 + 408.407 + 904.779, 0.01, "volume");
}

/// Twelve rounded edges meeting in ball corners, and a torus.
#[test]
fn blends_and_tori_are_tessellated() {
    let mesh = parse_solidcraft(ROUNDED).unwrap();
    assert_size(&mesh, [72.0, 32.0, 12.0]);
    assert_near(volume(&mesh), 5572.619 + 789.568, 0.01, "volume");
}

/// Two boxes and a mesh body in a component turned and moved by its occurrence.
#[test]
fn components_are_placed() {
    let mesh = parse_solidcraft(ASSEMBLY).unwrap();
    assert_size(&mesh, [82.709, 107.280, 10.0]);
    assert_near(volume(&mesh), 2160.0, 0.001, "volume");
}

#[test]
fn faces_without_a_surface_are_filled_from_their_boundary() {
    let design = sc::read(PARTS).unwrap();
    let Shape::Brep(brep) = &design.bodies[0].shape else { panic!("B-rep expected") };
    let mut brep = (**brep).clone();
    // The top face (a plane with the hole) as if its surface were unknown.
    let top = (0..brep.faces.len()).find(|&f| brep.faces[f].loops.len() == 2).unwrap();
    brep.faces[top].surface = Surface::Other;
    let (_, rest) = convert(&brep);
    let area: f64 = rest.iter().map(|t| dot(cross(sub(t[1], t[0]), sub(t[2], t[0])), cross(sub(t[1], t[0]), sub(t[2], t[0]))).sqrt() / 2.0).sum();
    // 40 x 30 less the rounded strip (3 mm) and the hole (6 mm), within the sampling.
    assert_near(area, 40.0 * 27.0 - std::f64::consts::PI * 9.0, 0.01, "area");
}

#[test]
fn designs_without_a_model_are_refused() {
    let features = br#"{"format": "solidcraft/76", "features": [{"id": 1, "type": "box", "body_names": ["Body1"]}]}"#;
    assert!(parse_solidcraft(features).unwrap_err().contains("without its model"));
    assert!(parse_solidcraft(b"ISO-10303-21;").unwrap_err().contains("SolidCraft"));
}
