use super::*;

#[test]
fn a_variant_is_a_choice_with_the_kind_and_description_of_its_base() {
    let mut prj = Project::default();
    let (number, kind, description) = choices(&prj).into_iter().next().expect("a generic part of the installation");
    prj.parts.push(openecraft_core::parts::Part { number: "X.VAR".into(), variant_of: number, ..Default::default() });
    let var = choices(&prj).into_iter().find(|c| c.0 == "X.VAR").expect("the variant");
    assert_eq!((var.1, var.2), (kind, description));
}
