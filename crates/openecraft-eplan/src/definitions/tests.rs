use super::*;
use crate::eod::Kind;

#[test]
fn groups_of_connection_points_that_pass_their_potential() {
    let pins: Vec<Pin> = [vec![1], vec![], vec![3, 9], vec![2], vec![]].into_iter().map(|passes| Pin { passes, ..Default::default() }).collect();
    assert_eq!(joined(&pins), [vec![0, 1], vec![2, 3]]);
    assert_eq!(joined(&[]), Vec::<Vec<usize>>::new());
}

#[test]
fn connection_points_in_an_object_of_their_own() {
    let prop = |id, value| Prop { id, kind: Kind::U8, value };
    let point = |name: &str| prop(0xEE86, Value::Object(16, vec![prop(0xEB01, Value::Text(name.into())), prop(0xEB06, Value::Int(1)), prop(0xEB07, Value::Int(2))]));
    let own = [point("1")];
    let inside = [prop(0xEB17, Value::Object(61, vec![point("1"), point("2")]))];
    let names = |p: &[Prop]| pins(p).into_iter().map(|p| p.name).collect::<Vec<_>>();
    assert_eq!((names(&own), names(&inside)), (vec!["1".to_string()], vec!["1".into(), "2".into()]));
    assert_eq!((pins(&own)[0].signal, pins(&own)[0].target), (Some(1), Some(2)));
}
