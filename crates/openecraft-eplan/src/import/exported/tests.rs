use super::*;
use crate::project::Terminal;

fn strip(terminals: &[(&str, Option<i64>, &str)]) -> Project {
    let terminal = |(i, &(name, position, bridge)): (usize, &(&str, Option<i64>, &str))| {
        let terminal = Terminal { name: name.into(), position, bridge: bridge.into(), ..Default::default() };
        (i as u32 + 1, Function { readable: true, tag: "-X1".into(), definition: (Some(TERMINAL), Some(1), Some(1)), pins: vec![String::new(); 4], terminal, ..Default::default() })
    };
    Project { functions: terminals.iter().enumerate().map(terminal).collect(), ..Default::default() }
}

fn pairs(j: &Jumpers) -> Vec<(u32, u32)> {
    j.connections.iter().map(|c| (c.ends[0].unwrap().id, c.ends[1].unwrap().id)).collect()
}

#[test]
fn steps_go_along_the_strip_in_its_order() {
    // By the place, not by the number.
    let found = jumpers(&strip(&[("1", Some(1), "1/0;2/0"), ("2", Some(3), ""), ("3", Some(2), ""), ("4", Some(4), "")]));
    assert_eq!((pairs(&found), found.left_out.len()), (vec![(1, 3), (3, 4)], 0));
    assert!(found.connections.iter().all(|c| c.definition == JUMPER && c.ends.iter().flatten().all(|e| e.pin == SLOT as i64)));
}

#[test]
fn one_text_that_does_not_fit_keeps_all_away() {
    for wrong in ["5/0", "1/1", "0/0", "x"] {
        let found = jumpers(&strip(&[("1", None, "1/0"), ("2", None, ""), ("3", None, wrong), ("4", None, "")]));
        assert_eq!((pairs(&found), found.left_out.len()), (vec![], 2), "{wrong}");
    }
}

#[test]
fn a_strip_with_places_at_some_terminals_only_is_not_clear() {
    let found = jumpers(&strip(&[("1", Some(1), "1/0"), ("2", None, "")]));
    assert_eq!((pairs(&found), found.left_out.len()), (vec![], 1));
}
