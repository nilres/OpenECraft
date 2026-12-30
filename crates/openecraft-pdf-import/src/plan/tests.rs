use super::*;

fn piece(a: Point, b: Point, number: &str) -> Piece {
    Piece { a, b, number: number.into() }
}

#[test]
fn a_net_becomes_runs_from_joint_to_joint() {
    let pieces = [piece([0.0, 0.0], [10.0, 0.0], "1"), piece([10.0, 0.04], [20.0, 0.0], ""), piece([20.0, 0.0], [20.0, 10.0], ""), piece([20.0, 0.0], [30.0, 0.0], "1")];
    let ends = snapped(&pieces, &[]);
    let runs = runs(0, &pieces, &ends, &HashSet::new());
    assert_eq!(runs.len(), 3);
    assert_eq!((runs[0].points.clone(), runs[0].number.as_str()), (vec![(0, 0), (1000, 4), (2000, 0)], "1"));
    assert!(runs[1..].iter().all(|r| r.number.is_empty()));
}

#[test]
fn a_wire_is_cut_where_something_is_connected() {
    let pieces = cut(vec![piece([0.0, 0.0], [10.0, 0.0], "")], &[[4.0, 0.0], [10.0, 0.0], [5.0, 1.0]]);
    assert_eq!(pieces.iter().map(|p| (p.a[0], p.b[0])).collect::<Vec<_>>(), [(0.0, 4.0), (4.0, 10.0)]);
}

#[test]
fn a_corner_on_the_wire_of_another_net_is_found() {
    let run = |net, points: &[Place]| Run { net, points: points.to_vec(), number: String::new() };
    let cross = [run(0, &[(0, 500), (1000, 500)]), run(1, &[(500, 0), (500, 1000)])];
    assert!(touching(&cross, &[]).is_empty());
    let tee = [run(0, &[(0, 500), (1000, 500)]), run(1, &[(500, 0), (500, 500)])];
    assert_eq!(touching(&tee, &[]).len(), 2);
}
