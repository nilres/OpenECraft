use super::*;
use openecraft_core::geom::p;

/// A page with dots, a wire at `x` and a text.
fn recorded(x: f32, dots: &[f32]) -> SceneBuilder {
    let mut b = SceneBuilder::default();
    dots.iter().for_each(|x| b.circle(p(*x, 5.0), 1.0, 0.0, Ink::Wire, true));
    b.item(Some(7));
    b.line(p(x, 0.0), p(x, 20.0), 0.35, Ink::Wire, false);
    b.item(Some(8));
    b.text(p(50.0, 50.0), "N1", 2.5, Anchor::Left, openecraft_core::model::VAnchor::Middle, Ink::Text);
    b
}

#[test]
fn a_change_takes_the_place_of_what_is_left_out_and_is_taken_back() {
    let (before, now) = (recorded(10.0, &[1.0, 2.0]).by_owner(), recorded(14.0, &[2.0, 3.0]).by_owner());
    let change = Arc::new(Change::between(&before, &now));
    let mut over = SceneBuilder::default();
    change.draw(&mut over);
    let line = |x: f32| Call::Line(p(x, 0.0), p(x, 20.0), 0.35, Ink::Wire, false);
    let dot = |x: f32| Call::Circle(p(x, 5.0), 1.0, 0.0, Ink::Wire, true);
    assert_eq!(over.by_owner().calls[&Owner::Page], [line(14.0), dot(3.0)]);

    let whole = recorded(10.0, &[1.0, 2.0]).finish(None);
    let mut scene = recorded(10.0, &[1.0, 2.0]).finish(None);
    scene.changed = false;
    scene.leave_out(Some(&change));
    assert!(std::mem::take(&mut scene.changed) && scene.same(&whole), "known as what was recorded");
    let left: Vec<Call> = scene.chunks.iter().flat_map(|c| c.calls.iter().cloned()).collect();
    assert!(left.len() == 2 && left[0] == dot(2.0) && matches!(left[1], Call::Text(..)), "{left:?}");
    // The same again costs nothing; without a change all is back.
    scene.leave_out(Some(&change));
    assert!(!scene.changed);
    scene.leave_out(None);
    assert!(scene.changed && scene.chunks.iter().zip(&whole.chunks).all(|(a, b)| a.calls == b.calls && a.hash == b.hash && a.geometry == b.geometry));
}
