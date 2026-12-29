use super::*;
use crate::testing::{database, field, files, object, text, Row};
use crate::{Database, Record};

fn record(fields: Vec<u8>) -> Record {
    let files = files(database("", 900, &[("Page", vec![Row::new(4, 1, fields)])]));
    let db = Database::open(&files, "").unwrap();
    db.records("Page").unwrap().remove(0)
}

#[test]
fn every_type_of_value_is_read() {
    let reals = |v: &[f64]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let set = [&902u16.to_le_bytes()[..], &3u16.to_le_bytes(), &text("K1"), &[0xFF, 0xFF]].concat();
    let r = record([
        field(3, &[200]), field(4, &[0xF8]), field(6, &70_000u32.to_le_bytes()), field(16, &5u64.to_le_bytes()), field(7, &reals(&[1.5])), field(8, &reals(&[1.0, -2.0])),
        field(9, &reals(&[1.0, 2.0, 3.0])), field(11, &set), field(12, &[object(17, 8), 2u32.to_le_bytes().to_vec()].concat()), field(13, &[7; 16]),
        field(14, &[&7u32.to_le_bytes()[..], &[1, 2, 3]].concat()), vec![0xFF, 0xFF],
        [&1000u16.to_le_bytes()[..], &0u16.to_le_bytes(), &text("free")].concat(),
        field(19, &(-12f32).to_le_bytes()), field(19, &(-16002i32).to_le_bytes()), field(15, &text("Ø")),
    ].concat());
    let id = ObjectId { kind: 17, number: 8 };
    let values: Vec<Value> = r.fields[1..].iter().map(|f| f.value.clone()).collect();
    assert_eq!(values, [
        Value::Whole(200), Value::Whole(-8), Value::Whole(70_000), Value::Whole(5), Value::Real(1.5), Value::Point([1.0, -2.0]), Value::Point3([1.0, 2.0, 3.0]),
        Value::Properties(vec![Property { id: 902, index: 3, text: "K1".into() }]), Value::Part(id, 2), Value::Guid([7; 16]), Value::Data(vec![1, 2, 3]),
        Value::Property(Property { id: 1000, index: 0, text: "free".into() }), Value::Real(-12.0), Value::Whole(-16002), Value::Text("Ø".into()),
    ]);
    assert_eq!(r.stopped, None);
}

/// A field nobody described ends the reading and is told; what stands before it is kept.
#[test]
fn an_unknown_or_cut_off_field_is_told() {
    let r = record([field(5, &[1, 0]), field(99, &[1, 2]), field(5, &[2, 0])].concat());
    assert_eq!((r.get(60005), r.stopped.as_ref().map(|s| (s.field, s.kind))), (Some(&Value::Whole(1)), Some((60099, None))));
    let r = record(field(14, &2u32.to_le_bytes()));
    assert_eq!(r.stopped.map(|s| (s.field, s.kind)), Some((60014, Some(20))), "a length shorter than itself");
}

fn list(number: u16, values: &[u8]) -> Vec<u8> {
    let [low, high] = number.to_le_bytes();
    [&(896 + u16::from(high)).to_le_bytes()[..], &[low], &(values.len() as u32).to_le_bytes(), values].concat()
}

/// An object inside a record ends at its mark, also the ones inside it; a long list names its field in two parts.
#[test]
fn objects_inside_a_record_and_long_lists_are_read() {
    let inner = |v: &[u8]| [field(17, &54u16.to_le_bytes()), field(10, v), vec![0xFF, 0xFF]].concat();
    let words = [&2u32.to_le_bytes()[..], &text("a"), &text("b;c")].concat();
    let r = record([field(17, &53u16.to_le_bytes()), inner(&text("x")), field(3, &[1]), vec![0xFF, 0xFF], field(3, &[2]), list(10, &words), list(3, &[&2u32.to_le_bytes()[..], &[7, 8]].concat())].concat());
    let of = |id, value| Field { id, value };
    let text = |t: &str| Value::Text(t.into());
    assert_eq!(r.fields[1..], [
        of(60017, Value::Inside(53, vec![of(60017, Value::Inside(54, vec![of(60010, text("x"))])), of(60003, Value::Whole(1))])),
        of(60003, Value::Whole(2)), of(60010, Value::List(vec![text("a"), text("b;c")])), of(60003, Value::Data(vec![7, 8])),
    ]);
    assert_eq!(r.stopped, None);
    for damaged in [&words[..6], &[&9u32.to_le_bytes()[..], &words[4..]].concat(), &[&words[..], &[0]].concat(), &u32::MAX.to_le_bytes()] {
        assert!(record(list(10, damaged)).stopped.is_some());
    }
    assert!(record(field(17, &1u16.to_le_bytes()).repeat(40)).stopped.is_some(), "too deep");
}
