use super::*;

fn marks(n: usize, marked: &[usize]) -> Vec<bool> {
    (0..n).map(|i| marked.contains(&i)).collect()
}

#[test]
fn marked_units_move_by_steps_with_their_gaps_and_close_up_at_the_ends() {
    let m = marks(6, &[2, 4]);
    let steps = |n| moved(&m, Move::Steps(n), None);
    assert_eq!(steps(-1), [0, 2, 1, 4, 3, 5]);
    assert_eq!(steps(1), [0, 1, 3, 2, 5, 4]);
    assert_eq!(steps(-9), [2, 4, 0, 1, 3, 5]);
    assert_eq!(steps(9), [0, 1, 3, 5, 2, 4]);
    assert_eq!(steps(0), [0, 1, 2, 3, 4, 5]);
}

#[test]
fn marked_units_move_together_before_another_or_to_the_end() {
    let m = marks(6, &[1, 4]);
    let to = |b: Option<usize>| moved(&m, Move::Before(b.map(|b| b as u64)), b);
    assert_eq!(to(Some(0)), [1, 4, 0, 2, 3, 5]);
    assert_eq!(to(Some(3)), [0, 2, 1, 4, 3, 5]);
    assert_eq!(to(None), [0, 2, 3, 5, 1, 4]);
    // Before one of themselves: before the next that stays.
    assert_eq!(to(Some(4)), [0, 2, 3, 1, 4, 5]);
}

#[test]
fn units_are_sorted_by_each_criterion() {
    let labels = ["10", "PE", "2", "X1", "2+"];
    let members = Members { all: (0..5).map(|i| (0, i, i as u64 + 1)).collect(), units: (0..5).map(|i| vec![i]).collect() };
    let by = |jumpers: &[u32], by| sorted(&Project::default(), &[], &members, &labels, jumpers, by).into_iter().map(|u| labels[u]).collect::<Vec<_>>();
    assert_eq!(by(&[0; 5], SortBy::Numeric), ["X1", "2", "2+", "10", "PE"]);
    assert_eq!(by(&[0; 5], SortBy::Alphanumeric), ["10", "2", "2+", "PE", "X1"]);
    // The terminals of a jumper side by side at the place of its first one.
    assert_eq!(by(&[0, 1, 2, 1, 2], SortBy::Jumper), ["10", "PE", "X1", "2", "2+"]);
}
