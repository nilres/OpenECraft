use super::*;

/// Points on a line at `x`, in any order.
fn on_line(x: &[f32]) -> Vec<Vec<f32>> {
    x.iter().map(|a| x.iter().map(|b| (a - b).abs()).collect()).collect()
}

#[test]
fn points_on_a_line_are_chained_along_it() {
    let far = on_line(&[30.0, 0.0, 20.0, 10.0]);
    let chain = exact(&far, None);
    assert!(chain == [1, 3, 2, 0] || chain == [0, 2, 3, 1], "{chain:?}");
    assert_eq!(length(&far, &chain), 30.0);
}

#[test]
fn many_points_come_near_the_shortest_chain() {
    let x: Vec<f32> = (0..30).map(|i| ((i * 17) % 30) as f32).collect();
    let far = on_line(&x);
    let mut chain = exchanged(&far, None);
    assert_eq!(length(&far, &chain), 29.0);
    chain.sort_unstable();
    assert_eq!(chain, (0..30).collect::<Vec<_>>(), "each point once");
    // Both ways agree where the exact one can be asked.
    let few = on_line(&x[..9]);
    assert_eq!(length(&few, &exact(&few, None)), length(&few, &exchanged(&few, None)));
}

#[test]
fn a_chain_starts_where_it_is_told() {
    let far = on_line(&[30.0, 0.0, 20.0, 10.0]);
    assert_eq!(exact(&far, Some(2)), [2, 0, 3, 1]);
    assert_eq!(exchanged(&far, Some(2)), [2, 0, 3, 1]);
}
