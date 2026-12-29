use super::*;
use crate::panel::Enclosure;

#[test]
fn a_cable_across_a_line_up_is_shared_by_the_widths_it_crosses() {
    let mut prj = Project::new_default();
    for id in 1..=2 {
        prj.layout.enclosures.push(Enclosure { id, width: 600.0, bayed_to: id - 1, ..Default::default() });
    }
    let pos = positions(&prj.layout);
    assert_eq!(pos[1][0] - pos[0][0], 600.0);
    // 100 mm down in the first, then 400 mm of it and 200 mm of the second.
    let shares = cable_shares(&prj, &pos, &[(None, &[[200.0, 0.0, 0.0], [200.0, 100.0, 0.0], [800.0, 100.0, 0.0]])], Some(0));
    assert_eq!(shares.iter().map(|s| (s.0, s.1.round())).collect::<Vec<_>>(), [(0, 500.0), (1, 200.0)]);
}
