use super::*;
use crate::symbols::Pin;

fn found(frames: &[Rect], tags: &[(&str, Rect)]) -> Vec<(usize, String)> {
    let groups: Vec<Group> = frames.iter().map(|f| Group { frame: *f, pins: vec![Pin { at: [f[0], f[1]], wire: None, dir: None }, Pin { at: [f[0], f[3]], wire: None, dir: None }], ..Group::default() }).collect();
    let d = Drawing { groups, ..Drawing::default() };
    let blocks: Vec<Block> = tags.iter().map(|(t, r)| Block { text: t.to_string(), frame: *r, terminal: false }).collect();
    assign(&Page::default(), &d, &(0..frames.len()).collect::<Vec<_>>(), &blocks).into_iter().map(|(g, b)| (g, blocks[b].text.clone())).collect()
}

fn named(list: &[(usize, &str)]) -> Vec<(usize, String)> {
    list.iter().map(|(g, t)| (*g, t.to_string())).collect()
}

#[test]
fn a_tag_belongs_to_the_device_at_its_right() {
    let devices = [[50.0, 50.0, 60.0, 65.0], [80.0, 50.0, 90.0, 65.0]];
    // The second tag is as near to the first device.
    assert_eq!(found(&devices, &[("Q1", [42.0, 55.0, 47.0, 58.0]), ("Q2", [66.0, 55.0, 74.0, 58.0])]), named(&[(0, "Q1"), (1, "Q2")]));
}

#[test]
fn the_poles_beside_a_device_have_its_tag() {
    let poles = [[50.0, 50.0, 53.0, 65.0], [60.0, 50.0, 63.0, 65.0], [70.0, 50.0, 73.0, 65.0]];
    assert_eq!(found(&poles, &[("K1", [42.0, 55.0, 47.0, 58.0])]), named(&[(0, "K1"), (1, "K1"), (2, "K1")]));
}

#[test]
fn a_frame_around_several_devices_is_none() {
    let all = [[10.0, 10.0, 200.0, 200.0], [50.0, 50.0, 60.0, 65.0], [100.0, 50.0, 110.0, 65.0]];
    assert_eq!(found(&all, &[("Q1", [42.0, 55.0, 47.0, 58.0]), ("Q2", [92.0, 55.0, 97.0, 58.0])]), named(&[(1, "Q1"), (2, "Q2")]));
}

#[test]
fn what_two_tags_are_as_near_to_has_none() {
    assert_eq!(found(&[[50.0, 50.0, 60.0, 65.0]], &[("Q1", [42.0, 51.0, 47.0, 54.0]), ("Q2", [42.0, 60.0, 47.0, 63.0])]), []);
}

#[test]
fn names_of_connections_are_no_tags() {
    let r = [50.0, 50.0, 60.0, 65.0];
    assert_eq!(found(&[r], &[("X1", [46.0, 48.0, 49.0, 51.0]), ("X2", [46.0, 64.0, 49.0, 67.0]), ("P2", [38.0, 56.0, 43.0, 59.0])]), named(&[(0, "P2")]));
}
