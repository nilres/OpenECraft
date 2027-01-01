use super::*;

#[test]
fn given_weights_are_taken_while_they_are_given_and_fit() {
    let prj = crate::sample::demo_project();
    let own = weights(&prj);
    assert_eq!(own, Analysis::build(&prj).weights);
    let other = vec![Weight { own: 1234.0, ..Default::default() }; prj.layout.enclosures.len()];
    {
        let _given = give_weights(other.clone());
        assert_eq!(weights(&prj), other);
        {
            let _inner = give_weights(Vec::new());
            assert_eq!(weights(&prj), own, "weights of another number of enclosures are of another project");
        }
        assert_eq!(weights(&prj), other);
    }
    assert_eq!(weights(&prj), own);
}
