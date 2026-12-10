use super::*;

/// Parameter ranges of circular edges from their vertices: a unit circle about z with
/// vertices at 0°, 90° and 180°.
#[test]
fn arcs_get_their_range_from_their_vertices() {
    use cadmpeg_ir::geometry::Curve;
    use cadmpeg_ir::ids::{CurveId, EdgeId, PointId, VertexId};
    use cadmpeg_ir::topology::{Edge, Point, Vertex};
    use std::f64::consts::{FRAC_PI_2, PI, TAU};
    let mut ir = CadIr::empty(Default::default());
    for (k, (x, y)) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)].into_iter().enumerate() {
        ir.model.points.push(Point { id: PointId(format!("p{k}")), position: IrPoint::new(x, y, 0.0), source_object: None });
        ir.model.vertices.push(Vertex { id: VertexId(format!("v{k}")), point: PointId(format!("p{k}")), tolerance: None });
    }
    ir.model.curves.push(Curve {
        id: CurveId("c".into()),
        geometry: CurveGeometry::Circle { center: IrPoint::new(0.0, 0.0, 0.0), axis: IrVector::new(0.0, 0.0, 2.0), ref_direction: IrVector::new(3.0, 0.0, 0.0), radius: 1.0 },
        source_object: None,
    });
    let edges = [(0, 1), (1, 0), (2, 2), (1, 2)];
    for (k, (start, end)) in edges.into_iter().enumerate() {
        let id = EdgeId(format!("e{k}"));
        ir.model.edges.push(Edge { id, curve: Some(CurveId("c".into())), start: VertexId(format!("v{start}")), end: VertexId(format!("v{end}")), param_range: None, tolerance: None });
    }
    fill_arc_ranges(&mut ir);
    let ranges: Vec<[f64; 2]> = ir.model.edges.iter().map(|e| e.param_range.unwrap()).collect();
    // Counter-clockwise from start to end; a closed edge once round.
    for (got, want) in ranges.iter().zip([[0.0, FRAC_PI_2], [FRAC_PI_2, TAU], [PI, PI + TAU], [FRAC_PI_2, PI]]) {
        assert!((got[0] - want[0]).abs() < 1e-9 && (got[1] - want[1]).abs() < 1e-9, "{got:?} != {want:?}");
    }
}
