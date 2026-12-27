use super::*;
use crate::engine::op::FieldValue;
use crate::engine::{Object, Place, PropRef, Value};
use crate::model::page_graphics::{Drawing, GraphicsSource};
use crate::model::{PageKind, Shape, TextItem, Wire};

fn wire(id: u64) -> Object {
    Object::Wire(Box::new(Wire { id, ..Default::default() }))
}

fn create(page: u64, id: u64) -> Op {
    Op::Typed(TypedOp::Create { at: Place { parent: page, index: 0 }, object: wire(id) })
}

/// Pages of the ids 100, 200 and 300 with a wire of the next id each.
fn three_pages() -> Project {
    let pages = [100, 200, 300].map(|id| {
        let mut page = Page::new(id, "1", "", PageKind::Schematic);
        page.wires.push(Wire { id: id + 1, ..Default::default() });
        page
    });
    Project { pages: Vec::from(pages).into(), next_id: 400, ..Default::default() }
}

#[test]
fn a_step_on_what_pages_hold_names_them() {
    let prj = three_pages();
    let mut ids = PageIds::default();
    let counter = Op::Typed(TypedOp::set_field(FieldValue::next_id(400), FieldValue::next_id(401)));
    assert_eq!(ids.pages_of_step(&prj, &[create(200, 400), counter.clone()]), Some(vec![1]));
    assert_eq!(ids.pages_of_step(&prj, &[create(300, 400), create(100, 401)]), Some(vec![0, 2]));
    assert_eq!(ids.pages_of_step(&prj, &[counter]), None, "no page");
    assert_eq!(ids.pages_of_step(&prj, &[create(999, 400)]), None, "no such page");
    assert_eq!(ids.pages_of_step(&prj, &[create(200, 101)]), None, "an id of another page");
    assert_eq!(ids.pages_of_step(&prj, &[create(200, 300)]), None, "the id of another page itself");
    let name = Op::Typed(TypedOp::Create { at: Place { parent: crate::engine::PROJECT, index: 0 }, object: Object::Page(Box::default()) });
    assert_eq!(ids.pages_of_step(&prj, &[name]), None, "a page added");
    let title = TypedOp::set(&prj, 200, PropRef::PageDescription, Value::Text("T".into())).expect("the page");
    assert_eq!(ids.pages_of_step(&prj, &[create(200, 400), Op::Typed(title)]), None, "a property of the page itself");
}

#[test]
fn a_changed_page_is_read_again() {
    let mut prj = three_pages();
    let mut ids = PageIds::default();
    assert_eq!(ids.pages_of_step(&prj, &[create(200, 400)]), Some(vec![1]));
    // Written in place by its only owner.
    prj.pages[2].texts.push(TextItem { id: 400, ..Default::default() });
    assert_eq!(ids.pages_of_step(&prj, &[create(200, 400)]), None);
    prj.pages[2].texts.clear();
    assert_eq!(ids.pages_of_step(&prj, &[create(200, 400)]), Some(vec![1]));
    prj.pages.remove(0);
    assert_eq!(ids.pages_of_step(&prj, &[create(200, 101)]), Some(vec![0]), "its page is gone");
    prj.pages[1].id = 200;
    assert_eq!(ids.pages_of_step(&prj, &[create(200, 400)]), None, "an id of a page there twice");
}

/// A graphics file with a shape of the id 500.
struct OneShape;

impl GraphicsSource for OneShape {
    fn load(&self, _page: u64, hash: &str) -> Result<(Drawing, String), String> {
        Ok((with_shape().graphics().to_drawing(), hash.to_string()))
    }

    fn holds(&self, _page: u64, _hash: &str) -> bool {
        true
    }
}

fn with_shape() -> Page {
    let mut page = Page::default();
    page.graphics_mut().shapes_mut().push(Shape { id: 500, ..Default::default() });
    page
}

#[test]
fn a_page_whose_drawing_was_loaded_since_is_read_again() {
    let mut prj = three_pages();
    prj.pages[2].put_on_disk(Arc::new(OneShape), "h".into(), with_shape().graphics().summary());
    let mut ids = PageIds::default();
    for loaded in [false, true] {
        assert_eq!(prj.pages[2].unloaded().is_none(), loaded);
        assert_eq!(ids.pages_of_step(&prj, &[create(200, 400)]), Some(vec![1]), "loaded: {loaded}");
        assert_eq!(ids.pages_of_step(&prj, &[create(200, 500)]), None, "an id of the drawing, loaded: {loaded}");
        // As showing the page does: the page stays where it is.
        prj.pages[2].graphics();
    }
}
