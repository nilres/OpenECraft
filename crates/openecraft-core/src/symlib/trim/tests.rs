use super::*;

#[test]
fn circular_touches_do_not_turn_into_cuts_after_rounding() {
    let circle = circle(0.0, p(1.0, 2.0).len());
    let tangent = line((5.0, 0.0), (-3.0, 4.0));
    assert!(plan_trim(&[circle, tangent], p(-1.0, -2.0), 0.01, TrimMode::Remove).is_none());
}

#[test]
fn an_arc_cannot_be_cut_again_only_at_the_endpoints_of_the_old_cut() {
    let mut prims = vec![circle(0.0, 16.0), line((-15.5, -17.0), (-15.5, 17.0))];
    plan_trim(&prims, p(16.0, 0.0), 0.01, TrimMode::Remove).unwrap().apply(&mut prims);
    assert!(plan_trim(&prims, p(-16.0, 0.0), 0.01, TrimMode::Remove).is_none());
}

#[test]
fn exact_hits_on_circles_need_no_pick_tolerance() {
    let prims = [circle(0.0, 4.0), line((-5.0, 0.0), (5.0, 0.0))];
    assert!(plan_trim(&prims, p(0.0, -4.0), 0.0, TrimMode::Remove).is_some());
}
use crate::model::Project;
use crate::symlib::{SymbolLibrary, UserSymbol};

fn line(a: (f32, f32), b: (f32, f32)) -> Prim {
    Prim::Line {
        a: p(a.0, a.1),
        b: p(b.0, b.1),
        dashed: false,
    }
}

fn circle(x: f32, r: f32) -> Prim {
    Prim::Circle {
        c: p(x, 0.0),
        r,
        fill: false,
        color: Some([0, 100, 150]),
    }
}

#[test]
fn line_preview_and_result_share_the_unsnapped_crossings() {
    let mut prims = vec![
        Prim::Path {
            pts: vec![p(0.0, 0.0), p(10.0, 0.0)],
            closed: false,
            fill: false,
            color: Some([0, 128, 255]),
            width: 0.25,
            dashed: true,
        },
        line((2.25, -2.0), (2.25, 2.0)),
        line((7.75, -2.0), (7.75, 2.0)),
    ];
    let result = |pts| Prim::Path {
        pts,
        closed: false,
        fill: false,
        color: Some([0, 128, 255]),
        width: 0.25,
        dashed: true,
    };
    let plan = plan_trim(&prims, p(4.0, 0.0), 0.1, TrimMode::Remove).unwrap();
    assert_eq!(plan.section, result(vec![p(2.25, 0.0), p(7.75, 0.0)]));
    let original = prims.clone();
    assert_eq!(plan.apply(&mut prims), 2);
    assert_eq!(prims[0], result(vec![p(0.0, 0.0), p(2.25, 0.0)]));
    assert_eq!(prims[1], result(vec![p(7.75, 0.0), p(10.0, 0.0)]));
    assert_eq!(prims[2..], original[1..]);
    let plan = plan_trim(&original, p(1.0, 0.0), 0.1, TrimMode::Remove).unwrap();
    assert_eq!(plan.ends, [p(0.0, 0.0), p(2.25, 0.0)]);
    let plan = plan_trim(&original, p(4.0, 0.0), 0.1, TrimMode::Keep).unwrap();
    assert_eq!(plan.replacement, [plan.section]);
}

#[test]
fn square_opens_into_one_polyline_even_at_the_closing_vertex() {
    let outline = Prim::Poly {
        pts: vec![p(0.0, 0.0), p(8.0, 0.0), p(8.0, 8.0), p(0.0, 8.0)],
        closed: true,
        fill: false,
    };
    let mut prims = vec![
        outline,
        line((2.0, -2.0), (2.0, 2.0)),
        line((-2.0, 2.0), (2.0, 2.0)),
    ];
    let plan = plan_trim(&prims, p(0.0, 1.0), 0.1, TrimMode::Remove).unwrap();
    assert_eq!(
        plan.section,
        Prim::Poly {
            pts: vec![p(0.0, 2.0), p(0.0, 0.0), p(2.0, 0.0)],
            closed: false,
            fill: false
        }
    );
    assert_eq!(plan.apply(&mut prims), 1);
    assert_eq!(
        prims[0],
        Prim::Poly {
            pts: vec![
                p(2.0, 0.0),
                p(8.0, 0.0),
                p(8.0, 8.0),
                p(0.0, 8.0),
                p(0.0, 2.0)
            ],
            closed: false,
            fill: false
        }
    );
}

#[test]
fn circle_cut_through_zero_leaves_a_native_large_or_small_arc() {
    let prims = vec![circle(0.0, 4.0), line((2.0, -5.0), (2.0, 5.0))];
    for (cursor, expected) in [(p(4.0, 0.0), 240.0), (p(-4.0, 0.0), 120.0)] {
        let plan = plan_trim(&prims, cursor, 0.1, TrimMode::Remove).unwrap();
        let mut edited = prims.clone();
        assert_eq!(plan.apply(&mut edited), 1);
        let Prim::Arc { arc, color } = edited[0] else {
            panic!("expected a native arc")
        };
        assert_eq!(color, Some([0, 100, 150]));
        assert!((arc.sweep - expected).abs() < 0.001);
        assert!((arc.point(0.0).x - 2.0).abs() < 0.001);
        assert!((arc.point(1.0).x - 2.0).abs() < 0.001);
        let lib = SymbolLibrary {
            symbols: vec![UserSymbol {
                key: "user:arc".into(),
                prims: edited,
                ..Default::default()
            }],
        };
        let mut project = Project::default();
        project.symbols.extend(lib.symbols.clone());
        assert_eq!(
            Project::from_json(&project.to_json())
                .unwrap()
                .symbols
                .as_slice(),
            lib.symbols.as_slice()
        );
        let reloaded = SymbolLibrary::from_json(&serde_json::to_string(&lib).unwrap()).unwrap();
        assert_eq!(reloaded, lib);
    }
}

#[test]
fn clockwise_arc_uses_only_crossings_on_both_curves() {
    let arc = CircularArc {
        c: p(0.0, 0.0),
        r: 4.0,
        start: 45.0,
        sweep: -180.0,
    };
    let mut prims = vec![Prim::Arc { arc, color: None }, circle(4.0, 4.0)];
    let plan = plan_trim(&prims, arc.point(0.85), 0.1, TrimMode::Remove).unwrap();
    assert_eq!(plan.apply(&mut prims), 1);
    let Prim::Arc { arc: kept, .. } = prims[0] else {
        panic!("expected a native arc")
    };
    assert!((kept.sweep + 105.0).abs() < 0.001);
    assert_eq!(kept.point(0.0), arc.point(0.0));
    assert!(kept.point(1.0).dist(p(2.0, 12.0_f32.sqrt())) < 0.001);
}

#[test]
fn closed_strokes_without_two_distinct_cuts_and_filled_targets_stay_unchanged() {
    for cutter in [line((4.0, -5.0), (4.0, 5.0)), line((0.0, 0.0), (5.0, 0.0))] {
        assert!(plan_trim(
            &[circle(0.0, 4.0), cutter],
            p(-4.0, 0.0),
            0.1,
            TrimMode::Remove
        )
        .is_none());
    }
    let filled = Prim::Circle {
        c: p(0.0, 0.0),
        r: 4.0,
        color: None,
        fill: true,
    };
    assert!(plan_trim(
        &[filled, line((0.0, -5.0), (0.0, 5.0))],
        p(-4.0, 0.0),
        0.1,
        TrimMode::Remove
    )
    .is_none());
    assert!(plan_trim(
        &[line((0.0, 0.0), (5.0, 0.0))],
        p(2.0, 0.0),
        0.1,
        TrimMode::Remove
    )
    .is_none());
}

#[test]
fn repeated_closing_vertex_does_not_count_as_two_cuts() {
    let outline = Prim::Poly {
        pts: vec![
            p(0.0, 0.0),
            p(8.0, 0.0),
            p(8.0, 8.0),
            p(0.0, 8.0),
            p(0.0, 0.0),
        ],
        closed: true,
        fill: false,
    };
    let cutter = line((-2.0, -2.0), (2.0, 2.0));
    assert!(plan_trim(&[outline, cutter], p(4.0, 0.0), 0.1, TrimMode::Remove).is_none());
}
