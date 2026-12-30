use super::*;

fn properties(values: &[(i64, &str)]) -> Properties {
    let mut p = Properties::default();
    for (i, (id, v)) in values.iter().enumerate() {
        p.numbered.entry(*id).or_default().push((Some(i as i64), v.to_string()));
    }
    p
}

fn terminal(tag: &str) -> Function {
    Function { class: 17, tag: tag.into(), definition: [100, 1, 1], ..Default::default() }
}

fn core(row: i64, part: &str) -> Function {
    Function { row, class: 59, tag: "-W1".into(), colour: "RD".into(), parts: vec![PlacedPart { number: part.into(), ..Default::default() }], ..Default::default() }
}

fn red(row: i64, part: &str) -> Connection {
    Connection { row, cable: "-W1".into(), of_cable: true, colour: "RD".into(), properties: properties(&[(id::CONNECTION_PART, part)]), ..Default::default() }
}

#[test]
fn a_cross_section_keeps_its_unit() {
    let read = |v: &[(i64, &str)]| section(&properties(v));
    assert_eq!(read(&[(id::SECTION, "1,5")]), ("1.5 mm²".into(), Some(1.5)));
    assert_eq!(read(&[(id::SECTION, "10"), (id::SECTION_UNIT, "mm")]), ("10 mm".into(), None));
    assert_eq!(read(&[(id::SECTION_TEXT, "0,75 mm²")]), ("0.75 mm²".into(), Some(0.75)));
    assert_eq!(read(&[]), (String::new(), None));
}

#[test]
fn a_count_left_out_does_not_move_the_others() {
    let mut p = Properties::default();
    p.numbered.insert(id::PART, vec![(Some(1), "A".into()), (Some(2), "B".into()), (Some(3), "C".into())]);
    p.numbered.insert(id::PART_COUNT, vec![(Some(1), "4".into()), (Some(3), " 7".into())]);
    assert_eq!(p.beside(id::PART_COUNT, id::PART), ["4", "", "7"]);
}

#[test]
fn only_a_bridge_by_its_definition_is_one() {
    let connection = |to: &str, n| Connection { from: "-X1:1".into(), to: to.into(), definition: [4, 1, n], ..Default::default() };
    let mut m = Manifest {
        functions: ["-X1:1", "-X1:2", "-X2:1"].map(terminal).into(),
        connections: vec![connection("-X1:2", 4), connection("-X1:2", 6), connection("-X1:2", 9), connection("-X2:1", 6)],
        ..Default::default()
    };
    m.read_strips();
    assert_eq!(m.strips["-X1"], ["1", "2"]);
    assert_eq!(m.bridges.iter().map(|b| (b.connection, b.wire)).collect::<Vec<_>>(), [(1, false), (2, true)]);
}

#[test]
fn which_of_two_red_cores_it_is_must_be_proved() {
    let read = |parts: [&str; 2]| {
        let mut m = Manifest { functions: vec![core(1, "P"), core(2, "Q")], connections: vec![red(8, parts[0]), red(9, parts[1])], ..Default::default() };
        m.read_cables();
        assert_eq!(m.cables["-W1"].cores, ["RD", "RD#2"]);
        (m.connections[0].core.clone(), m.connections[1].core.clone(), m.cables["-W1"].open.len())
    };
    assert_eq!(read(["Q", ""]), ("RD#2".into(), "RD".into(), 0));
    assert_eq!(read(["", ""]), (String::new(), String::new(), 2));
}

#[test]
fn an_archive_without_a_manifest_is_refused() {
    let files: Files = [("a.svg".to_string(), Vec::new())].into_iter().collect();
    assert!(Manifest::read(&files).unwrap_err().contains("manifest.db is missing"));
}

#[test]
fn a_part_without_an_order_number_does_not_get_that_of_the_next() {
    let mut p = Properties::default();
    p.numbered.insert(id::OBJECT, vec![(None, "17/5".into())]);
    p.numbered.insert(id::PART, vec![(Some(1), "A".into()), (Some(2), "B".into())]);
    p.numbered.insert(id::ORDER_NUMBER, vec![(Some(2), "B-1".into())]);
    p.numbered.insert(id::PART_NAME, vec![(Some(2), "Relay".into())]);
    let files = Files::default();
    let rows = Rows { files: &files, objects: BTreeMap::from([(1, ("function".into(), "f".into(), p))]), items: HashMap::new(), ambiguous: BTreeSet::new() };
    let parts: Vec<_> = rows.functions()[0].parts.iter().map(|p| (p.number.clone(), p.order_number.clone(), p.name.clone())).collect();
    let part = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(parts, [part("A", "", ""), part("B", "B-1", "Relay")]);
}
