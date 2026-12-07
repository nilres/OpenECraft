use super::*;
// uses of the module
use openecraft_core::forms::FormItem;
use openecraft_core::geom::p;
use openecraft_core::symbols::Anchor;
use egui::{Context, RawInput};

/// The elements after their properties were shown for a few frames with the element
/// `i` selected and nothing typed.
fn shown(mut items: Vec<FormItem>, i: usize) -> Vec<FormItem> {
    let ctx = Context::default();
    let mut fu = FormsUi { item: Some(i), ..Default::default() };
    for n in 0..3 {
        let input = RawInput { time: Some(f64::from(n) * 0.1), ..Default::default() };
        ctx.run_ui(input, |ui| item_properties(ui, &mut fu, &mut items)).drop_without_applying_deltas();
    }
    items
}

#[test]
fn showing_an_element_outside_the_area_keeps_its_position() {
    // A cover page built as a title block reaching above its area (#365).
    let items = vec![
        FormItem::image(p(8.0, -243.8), p(88.0, -211.8), None),
        FormItem::text(p(-20.0, 500.0), "{project}", 30.0, Anchor::Left),
        FormItem::line(p(-5.0, -100.0), p(450.0, -100.0), 3.0),
        FormItem::qr(p(300.0, -150.0), 250.0, "{project}"),
    ];
    for i in 0..items.len() {
        assert_eq!(shown(items.clone(), i), items, "element {i}");
    }
}

#[test]
fn showing_an_image_of_zero_size_keeps_it() {
    let items = vec![FormItem::image(p(8.0, -32.0), p(88.0, -32.0), None)];
    assert_eq!(shown(items.clone(), 0), items);
}
