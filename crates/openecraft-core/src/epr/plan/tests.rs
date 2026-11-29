use super::*;

fn rect(a: [f32; 2], b: [f32; 2]) -> Vec<([f32; 2], [f32; 2])> {
    let c = [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]]];
    (0..4).map(|i| (c[i], c[(i + 1) % 4])).collect()
}

fn name(at: [f32; 2], text: &str) -> ([f32; 2], String) {
    (at, text.to_string())
}

fn room<'a>(found: &'a Found, name: &str) -> &'a Room {
    found.rooms.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("{name}: {:?}", found.rooms))
}

#[test]
fn rectangles_with_a_name_are_rooms() {
    // A doubled outer wall, two rooms that share a wall and a door in it.
    let lines = [rect([0.0, 0.0], [100.0, 60.0]), rect([2.0, 2.0], [98.0, 58.0]), rect([2.0, 2.0], [50.0, 58.0]), rect([50.0, 2.0], [98.0, 58.0])].concat();
    let swing = [[50.0, 30.0], [55.5, 30.0], [60.0, 34.5], [60.0, 40.0]];
    let names = [name([20.0, 30.0], "Wohnen\r\n"), name([70.0, 30.0], "Bad\r\nRaum 2\r\n"), name([200.0, 30.0], "M 1:50")];
    let found = find(&lines, &[swing], &names, 20.0);
    assert_eq!(found.rooms.len(), 2, "{:?}", found.rooms);
    let bad = room(&found, "Bad Raum 2");
    assert!(!bad.squared && bad.outline.len() == 4 && bad.outline.contains(&[50.0, 2.0]) && bad.outline.contains(&[98.0, 58.0]), "{bad:?}");
    assert_eq!(room(&found, "Wohnen").outline.len(), 4);
    // The leaf is hinged where the quarter circle has its middle and closes in the wall.
    assert_eq!(found.doors, [Door { hinge: [50.0, 40.0], closed: [50.0, 30.0], open: [60.0, 40.0] }]);
    // A swing drawn a little beside its wall, and drawn twice, is one door in that wall.
    let beside = swing.map(|q| [q[0] + 0.2, q[1] + 0.1]);
    let found = find(&lines, &[beside, beside], &names, 20.0);
    assert_eq!(found.doors, [Door { hinge: [50.0, 40.1], closed: [50.0, 30.1], open: [60.2, 40.1] }]);
    assert!(find(&lines, &[beside], &names, 2.0).doors.is_empty());
    // A curve that is no swing at a wall is no door.
    let bump = [[20.0, 20.0], [20.0, 10.0], [30.0, 10.0], [32.0, 20.0]];
    assert!(find(&lines, &[bump], &names, 20.0).doors.is_empty());
}

#[test]
fn walls_drawn_as_lines_are_closed_across_doors_and_openings() {
    let mut lines = vec![([0.0, 0.0], [100.0, 0.0]), ([100.0, 0.0], [100.0, 60.0]), ([100.0, 60.0], [0.0, 60.0]), ([0.0, 60.0], [0.0, 0.0])];
    // A wall with the gap of a door, its leaf drawn open, and a shaft at the left wall.
    lines.extend([([60.0, 0.0], [60.0, 20.0]), ([60.0, 30.0], [60.0, 60.0]), ([60.0, 30.0], [50.0, 30.0])]);
    lines.extend([([0.0, 40.0], [10.0, 40.0]), ([10.0, 40.0], [10.0, 50.0]), ([10.0, 50.0], [0.0, 50.0])]);
    // A wall with an opening without a door.
    lines.extend([([60.0, 45.0], [75.0, 45.0]), ([85.0, 45.0], [100.0, 45.0])]);
    let swing = [[50.0, 30.0], [50.0, 24.5], [54.5, 20.0], [60.0, 20.0]];
    let names = [name([30.0, 10.0], "Flur"), name([80.0, 10.0], "Küche"), name([80.0, 52.0], "Bad")];
    let found = find(&lines, &[swing], &names, 15.0);
    assert_eq!(found.doors, [Door { hinge: [60.0, 30.0], closed: [60.0, 20.0], open: [50.0, 30.0] }]);
    assert_eq!(found.rooms.len(), 3, "{:?}", found.rooms);
    // The shaft is cut out of the room it stands in.
    let hall = room(&found, "Flur");
    assert!(hall.outline.len() == 8 && hall.outline.contains(&[10.0, 40.0]) && hall.outline.contains(&[60.0, 60.0]), "{hall:?}");
    let mut kitchen = room(&found, "Küche").outline.clone();
    kitchen.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(kitchen, [[60.0, 0.0], [60.0, 45.0], [100.0, 0.0], [100.0, 45.0]]);
    // A gap wider than an opening may be leaves the two areas one room.
    let wide = find(&lines, &[swing], &names, 5.0);
    assert_eq!(wide.rooms.len(), 2);
    assert_eq!(room(&wide, "Küche").outline.len(), 4);
    // Without the swing and the leaf the gap of the door is an opening like the other;
    // with the leaf alone the end of the wall is not open.
    let bare: Vec<_> = lines.iter().copied().filter(|l| *l != ([60.0, 30.0], [50.0, 30.0])).collect();
    assert_eq!(find(&bare, &[], &names, 15.0).rooms.len(), 3);
    assert_eq!(find(&lines, &[], &names, 15.0).rooms.len(), 2);
}

#[test]
fn walls_that_end_just_short_of_each_other_close_a_room() {
    // The right wall stops a tenth short of the lower one, the upper one reaches over.
    let lines = [([0.0, 0.0], [50.1, 0.0]), ([50.0, 0.0], [50.0, 39.9]), ([50.0, 40.0], [0.0, 40.0]), ([0.0, 40.0], [0.0, 0.0])];
    assert_eq!(find(&lines, &[], &[name([20.0, 20.0], "Bad")], 20.0).rooms.len(), 1);
    assert!(find(&lines, &[], &[name([20.0, 20.0], "Bad")], 1.0).rooms.is_empty());
}

#[test]
fn a_slanted_wall_becomes_a_corner_and_areas_without_a_name_are_no_rooms() {
    let lines = [([0.0, 0.0], [40.0, 0.0]), ([40.0, 0.0], [50.0, 10.0]), ([50.0, 10.0], [50.0, 40.0]), ([50.0, 40.0], [0.0, 40.0]), ([0.0, 40.0], [0.0, 0.0])];
    let found = find(&lines, &[], &[name([20.0, 20.0], "Bad")], 10.0);
    let mut outline = found.rooms[0].outline.clone();
    outline.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert!(found.rooms[0].squared);
    assert_eq!(outline, [[0.0, 0.0], [0.0, 40.0], [50.0, 0.0], [50.0, 40.0]]);
    assert!(find(&lines, &[], &[name([200.0, 20.0], "Legende"), name([20.0, 20.0], " ")], 10.0).rooms.is_empty());
    assert_eq!(find(&[], &[], &[], 10.0), Found::default());
}
