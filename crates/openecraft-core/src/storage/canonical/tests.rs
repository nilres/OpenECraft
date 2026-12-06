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
    // Not a point: one number per line.
    assert!(text.contains("\"four\": [\n    1,\n    2,\n    3,\n    4\n  ]"), "{text}");
    assert!(text.contains("\"mixed\": [\n    1,\n    \"a\"\n  ]"), "{text}");
    // A point of the model is an object of `x` and `y`.
    let wire = crate::model::Wire { id: 4, a: crate::geom::P { x: 120.0, y: 80.5 }, bend: Some([crate::geom::P::default(); 2]), ..Default::default() };
    let text = super::tests::text(&wire);
    assert!(text.contains("\n  \"a\": {\"x\": 120, \"y\": 80.5},\n"), "{text}");
    assert!(text.contains("\n  \"bend\": [\n    {\"x\": 0, \"y\": 0},\n    {\"x\": 0, \"y\": 0}\n  ],\n"), "{text}");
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
