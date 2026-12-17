use super::*;
use serde_json::json;

fn text<T: Serialize + ?Sized>(value: &T) -> String {
    String::from_utf8(canonical(value).unwrap()).unwrap()
}

#[test]
fn one_property_per_line_with_two_spaces_per_level() {
    let value = json!({ "a": { "b": [true, null, "x"] }, "c": {}, "d": [] });
    assert_eq!(text(&value), "{\n  \"a\": {\n    \"b\": [\n      true,\n      null,\n      \"x\"\n    ]\n  },\n  \"c\": {},\n  \"d\": []\n}\n");
    assert_eq!(text(&5), "5\n");
    assert_eq!(text("a\"b\n"), "\"a\\\"b\\n\"\n");
}

#[test]
fn points_stay_on_one_line() {
    let value = json!({ "pos": [120, 80], "size": [1.5, 2, 3], "points": [[0, 0], [10, 0], [10, -5]], "four": [1, 2, 3, 4], "mixed": [1, "a"] });
    let text = text(&value);
    assert!(text.contains("\"pos\": [120, 80],\n"), "{text}");
    assert!(text.contains("\"size\": [1.5, 2, 3]\n}"), "{text}");
    assert!(text.contains("\"points\": [\n    [0, 0],\n    [10, 0],\n    [10, -5]\n  ],\n"), "{text}");
    // Any list of numbers: a list of ids does not change its layout when it grows.
    assert!(text.contains("\"four\": [1, 2, 3, 4],\n"), "{text}");
    for ids in [json!({ "via": [12, 15, 18] }), json!({ "via": [12, 15, 18, 21] })] {
        assert_eq!(super::tests::text(&ids).lines().count(), 3);
    }
    // Not only numbers: one item per line.
    assert!(text.contains("\"mixed\": [\n    1,\n    \"a\"\n  ]"), "{text}");
    // A point of the model is an object of `x` and `y`.
    let wire = crate::model::Wire { id: 4, a: crate::geom::P { x: 120.0, y: 80.5 }, bend: Some([crate::geom::P::default(); 2]), ..Default::default() };
    let text = super::tests::text(&wire);
    assert!(text.contains("\n  \"a\": {\"x\": 120, \"y\": 80.5},\n"), "{text}");
    assert!(text.contains("\n  \"bend\": [\n    {\"x\": 0, \"y\": 0},\n    {\"x\": 0, \"y\": 0}\n  ]\n}\n"), "{text}");
    // Not in this order, or not all numbers: one property per line.
    let other = json!({ "p": { "x": 1, "y": "a" } });
    assert!(super::tests::text(&other).contains("\"p\": {\n    \"x\": 1,\n    \"y\": \"a\"\n  }"));
}

#[test]
fn the_id_comes_first_then_the_name_or_tag_then_the_fields_in_their_order() {
    #[derive(Serialize)]
    struct Record {
        z: u32,
        tag: &'static str,
        a: u32,
        id: u64,
    }
    assert_eq!(text(&Record { z: 1, tag: "-K1", a: 2, id: 7 }), "{\n  \"id\": 7,\n  \"tag\": \"-K1\",\n  \"z\": 1,\n  \"a\": 2\n}\n");
    #[derive(Serialize)]
    struct Named {
        kind: u8,
        name: &'static str,
    }
    assert_eq!(text(&Named { kind: 1, name: "A" }), "{\n  \"name\": \"A\",\n  \"kind\": 1\n}\n");
    // A sorted map stays sorted.
    let map: std::collections::BTreeMap<&str, u8> = [("b", 1), ("a", 2), ("c", 3)].into();
    assert_eq!(text(&map), "{\n  \"a\": 2,\n  \"b\": 1,\n  \"c\": 3\n}\n");
}

#[test]
fn whole_numbers_are_written_without_a_fraction() {
    #[derive(Serialize)]
    struct Numbers {
        a: f64,
        b: f32,
        c: f64,
        d: f64,
        e: f64,
        f: u64,
    }
    let numbers = Numbers { a: 60.0, b: 0.5, c: -2.0, d: -0.0, e: 1e300, f: u64::MAX };
    assert_eq!(text(&numbers), format!("{{\n  \"a\": 60,\n  \"b\": 0.5,\n  \"c\": -2,\n  \"d\": -0.0,\n  \"e\": 1e+300,\n  \"f\": {}\n}}\n", u64::MAX));
    // Read back into floats: the same values.
    #[derive(Deserialize, PartialEq, Debug)]
    struct Back {
        a: f64,
        b: f32,
        c: f64,
        e: f64,
    }
    let back: Back = serde_json::from_slice(&canonical(&numbers).unwrap()).unwrap();
    assert_eq!(back, Back { a: 60.0, b: 0.5, c: -2.0, e: 1e300 });
    // 60.0 and 60 are the same node (the merge driver compares old and new files).
    assert_eq!(serde_json::from_str::<Node>("60.0").unwrap(), serde_json::from_str::<Node>("60").unwrap());
}

#[test]
fn a_canonical_file_is_written_again_as_it_is() {
    let value = json!({ "id": 3, "name": "x", "pts": [[1.25, 2], [3, 4]], "m": { "k": [1, 2] } });
    let once = canonical(&value).unwrap();
    let node: Node = serde_json::from_slice(&once).unwrap();
    assert_eq!(written(&node), once);
    assert!(!once.contains(&b'\r') && once.ends_with(b"}\n"));
}

/// The value as JSON text read back into a [`Node`]: what the writer gives without the text.
fn through_text<T: Serialize + ?Sized>(value: &T) -> Vec<u8> {
    let text = crate::model::split_form(|| serde_json::to_string(value)).unwrap();
    written(&serde_json::from_str(&text).unwrap())
}

#[test]
fn every_kind_of_value_is_written_as_its_json_is() {
    use std::collections::BTreeMap;
    #[derive(Serialize)]
    enum E {
        Unit,
        New(f32),
        Tuple(u8, String),
        Struct { name: String, id: u64, at: Option<f32> },
    }
    #[derive(Serialize)]
    struct Unit;
    #[derive(Serialize)]
    struct Pair(i32, f64);
    #[derive(Serialize)]
    struct All {
        a: Vec<E>,
        floats: Vec<f32>,
        odd: Vec<f64>,
        keys: BTreeMap<u64, char>,
        signed: BTreeMap<i8, bool>,
        unit: Unit,
        pair: Pair,
        none: Option<u8>,
        bytes: serde_bytes_like::Bytes,
        raw: Box<serde_json::value::RawValue>,
        list: Vec<Box<serde_json::value::RawValue>>,
        name: &'static str,
    }
    mod serde_bytes_like {
        pub struct Bytes(pub Vec<u8>);
        impl serde::Serialize for Bytes {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_bytes(&self.0)
            }
        }
    }
    let raw = |json: &str| serde_json::value::RawValue::from_string(json.into()).unwrap();
    let all = All {
        a: vec![E::Unit, E::New(0.1), E::New(2.0), E::Tuple(3, "t".into()), E::Struct { name: "n".into(), id: 4, at: Some(1.25) }, E::Struct { name: String::new(), id: 0, at: None }],
        floats: vec![0.1, 1.0 / 3.0, -0.0, 3.0e-7, 1.0e20, f32::MAX, f32::NAN, 16_777_217.0],
        odd: vec![0.1, 1e300, -2.0, 5e-324, f64::INFINITY],
        keys: [(3, 'x'), (10, '"')].into(),
        signed: [(-1, true), (2, false)].into(),
        unit: Unit,
        pair: Pair(-7, 7.5),
        none: None,
        bytes: serde_bytes_like::Bytes(vec![1, 2, 255]),
        raw: raw(r#"{"z":1.0,"tag":"-K1","id":2,"p":{"x":1.0,"y":2.5}}"#),
        list: vec![raw("[1.0,2,3]"), raw("\"s\""), raw("{}")],
        name: "line\nbreak \u{1}",
    };
    assert_eq!(String::from_utf8(canonical(&all).unwrap()).unwrap(), String::from_utf8(through_text(&all)).unwrap());
    // The pages of the demo, its records and its index.
    let prj = crate::sample::demo_project();
    for pg in &prj.pages {
        assert!(canonical(pg).unwrap() == through_text(pg), "page {}", pg.id);
    }
    assert!(canonical(&prj.devices).unwrap() == through_text(&prj.devices));
    // Numbers wider than 64 bits stay exact (serde_json's `Value` holds them as floats).
    assert_eq!(text(&(i128::MIN, u128::MAX)), "[-170141183460469231731687303715884105728, 340282366920938463463374607431768211455]\n");
    // A key that is no text is refused, as serde_json refuses it.
    assert!(canonical(&BTreeMap::from([(vec![1], 1)])).is_err());
}

#[test]
fn a_large_file_leaves_no_large_buffers_behind() {
    let large = json!({ "a": { "b": { "c": (0..100_000).map(|i| json!({ "id": i, "name": "x" })).collect::<Vec<_>>() } } });
    assert!(text(&large).len() > 1_000_000);
    let kept: usize = LEVELS.with(|levels| {
        let all = levels.take();
        let bytes = all.iter().map(|level| level.text.capacity() + level.items.capacity() * std::mem::size_of::<Item>()).sum();
        levels.set(all);
        bytes
    });
    assert!(kept <= 16 * KEPT, "{kept}");
    // The levels are still there for the next file.
    assert_eq!(text(&json!({ "a": [1] })), "{\n  \"a\": [1]\n}\n");
}
