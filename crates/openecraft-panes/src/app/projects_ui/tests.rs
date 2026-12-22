use super::*;
use openecraft_core::properties::{self, Object};

/// #1211: a bare number set on a built-in quantity in the project database is in the unit of the
/// property, as in the other value fields of the editor; `Batch` itself reads SI.
#[test]
fn a_batch_value_typed_as_a_bare_number_is_in_the_unit_of_the_property() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut b = Batch::default();
    for (key, typed) in [("project.ambient_max", "40"), ("project.short_circuit", "10")] {
        b.set.insert(key.into(), batch_value(&prj, key, typed));
    }
    b.apply(&mut prj).unwrap();
    assert_eq!(properties::display(&prj, &Object::Project, "project.ambient_max"), "40 °C");
    assert_eq!(properties::get(&prj, &Object::Project, "project.short_circuit"), "10000");
    // A number with a unit of its own, text and a free project property stay as typed.
    assert_eq!(batch_value(&prj, "project.short_circuit", "16 kA"), "16 kA");
    assert_eq!(batch_value(&prj, "project.number", "4711"), "4711");
    assert_eq!(batch_value(&prj, "customer_code", "40"), "40");
}
