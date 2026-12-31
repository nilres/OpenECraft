use super::*;

fn group(items: &[u64], groups: Vec<Group>) -> Group {
    Group { items: items.iter().copied().collect(), groups }
}

#[test]
fn a_group_loses_the_items_that_are_gone_and_ends_with_the_last_but_one() {
    let nested = vec![group(&[1], vec![group(&[2, 3], vec![])])];
    let without = |gone: &'static [u64]| remapped(&nested, |id| (!gone.contains(&id)).then_some(id));
    assert_eq!(without(&[]), nested);
    assert_eq!(without(&[1]), [group(&[2, 3], vec![])], "the group in it stays");
    assert_eq!(without(&[2]), [group(&[1, 3], vec![])], "the last item of the group in it is one of the outer group");
    assert_eq!(without(&[2, 3]), []);
    assert_eq!(remapped(&nested, |id| Some(id + 10)), [group(&[11], vec![group(&[12, 13], vec![])])]);
}

#[test]
fn a_group_is_taken_along_only_as_a_whole() {
    let nested = vec![group(&[1], vec![group(&[2, 3], vec![])]), group(&[4, 5], vec![])];
    assert_eq!(within(&nested, &[1, 2, 3].into()), nested[..1]);
    assert_eq!(within(&nested, &[2, 3, 4].into()), [group(&[2, 3], vec![])]);
}

#[test]
fn a_page_without_groups_writes_none() {
    let mut page = crate::model::Page::default();
    assert!(serde_json::to_value(&page).unwrap().get("groups").is_none());
    page.groups = vec![group(&[1], vec![group(&[2, 3], vec![])])];
    let text = serde_json::to_string(&page).unwrap();
    assert!(text.contains(r#""groups":[{"items":[1],"groups":[{"items":[2,3]}]}]"#), "{text}");
    assert_eq!(serde_json::from_str::<crate::model::Page>(&text).unwrap().groups, page.groups);
}
