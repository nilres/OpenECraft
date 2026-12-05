use super::*;
use crate::model::Axis3;

fn solid(z: f32) -> Solid {
    Solid { name: "s".into(), color: [1, 2, 3], transparent: false, triangles: vec![[[0.0, 0.0, z], [10.0, 0.0, z], [0.0, 10.0, z + 1.0]]], colors: Vec::new() }
}

#[test]
fn a_section_keeps_one_side_of_the_plane_and_reports_the_cut() {
    let tri = [[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]]];
    let plane = SectionPlane { axis: Axis3::X, at: 5.0, flip: false };
    let (kept, cuts) = cut(&tri, &plane);
    assert!(!kept.is_empty() && kept.iter().flatten().all(|q| q[0] <= 5.0 + 1e-4));
    assert_eq!(cuts.len(), 1);
    assert!(cuts[0].iter().all(|q| (q[0] - 5.0).abs() < 1e-4));
    let (other, _) = cut(&tri, &SectionPlane { flip: true, ..plane });
    assert!(other.iter().flatten().all(|q| q[0] >= 5.0 - 1e-4));
    let (none, no_cuts) = cut(&tri, &SectionPlane { at: -1.0, ..plane });
    assert!(none.is_empty() && no_cuts.is_empty());
    let (all, _) = cut(&tri, &SectionPlane { at: 50.0, ..plane });
    assert_eq!(all, tri);
}

#[test]
fn an_exploded_view_moves_parts_away_from_the_middle() {
    let solids = [solid(0.0), solid(50.0), solid(100.0)];
    let mut v = ModelView { explode_axis: Axis3::Z, ..ModelView::default() };
    assert!(explode_offsets(&solids, &v).iter().all(|o| *o == [0.0; 3]));
    v.explode = 1.0;
    let o = explode_offsets(&solids, &v);
    assert!(o[0][2] < 0.0 && o[1][2].abs() < 1.0 && o[2][2] > 0.0);
    assert_eq!(o[0][0], 0.0);
    let moved = shown(&solids, &v);
    assert!(moved[2].triangles[0][0][2] > solids[2].triangles[0][0][2]);
}

#[test]
fn views_project_onto_the_page() {
    assert_eq!(project(ViewDir::Front, [1.0, 2.0, 3.0])[..2], [1.0, 2.0]);
    assert_eq!(project(ViewDir::Right, [1.0, 2.0, 3.0])[..2], [-3.0, 2.0]);
    assert_eq!(project(ViewDir::Top, [1.0, 2.0, 3.0])[..2], [1.0, -3.0]);
    let up = project(ViewDir::Iso, [0.0, 10.0, 0.0])[1] - project(ViewDir::Iso, [0.0; 3])[1];
    assert!(up > 0.0);
    assert_eq!(length(&HandDim { a: [0.0; 3], b: [3.0, 4.0, 0.0] }), 5.0);
}
