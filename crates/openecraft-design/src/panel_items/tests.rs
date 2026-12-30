use super::*;
use openecraft_parts::Part;

/// A rail with two devices, one of them carrying an accessory, a duct and a device on the door.
fn project() -> Project {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "MAKER.K1".into(), weight: 0.4, ..Default::default() });
    prj.parts.push(Part { number: "MAKER.K2".into(), weight: 1.5, ..Default::default() });
    let item = |id, kind, tag: &str, part: &str| PanelItem { id, kind, tag: tag.into(), part: part.into(), mounting_explicit: true, ..Default::default() };
    let on = |it: PanelItem, mounted_on| PanelItem { mounted_on, ..it };
    let items = vec![
        item(1, ItemKind::Rail, "", "RAIL"),
        on(item(2, ItemKind::Device, "-K1", "MAKER.K1"), 1),
        on(item(3, ItemKind::Device, "-K12", "MAKER.K2"), 1),
        on(item(4, ItemKind::Accessory, "", "MAKER.K2"), 3),
        PanelItem { group: 7, ..item(5, ItemKind::Duct, "", "DUCT") },
        PanelItem { face: Face::Door, ..item(6, ItemKind::Device, "-P1", "") },
    ];
    prj.layout.enclosures.push(Enclosure { id: 9, name: "+C1".into(), items, ..Default::default() });
    prj
}

fn ids(prj: &Project, filter: &ItemFilter, face: Option<Face>) -> Vec<u64> {
    filter.items(prj, &prj.layout.enclosures[0], face).unwrap().iter().map(|i| i.id).collect()
}

#[test]
fn items_are_chosen_by_kind_tag_part_face_and_assembly() {
    let prj = project();
    let all = ItemFilter::default();
    assert_eq!(ids(&prj, &all, None), [1, 2, 3, 4, 5, 6]);
    assert_eq!(ids(&prj, &all, Some(Face::Door)), [6]);
    assert_eq!(ids(&prj, &ItemFilter { kinds: kinds("rail, duct").unwrap(), ..Default::default() }, None), [1, 5]);
    assert_eq!(ids(&prj, &ItemFilter { tag: Some("-k*".into()), ..Default::default() }, None), [2, 3]);
    assert_eq!(ids(&prj, &ItemFilter { tag: Some("-K1".into()), ..Default::default() }, None), [2]);
    assert_eq!(ids(&prj, &ItemFilter { part: Some("maker.k?".into()), ..Default::default() }, None), [2, 3, 4]);
    // An empty pattern: the items without a part.
    assert_eq!(ids(&prj, &ItemFilter { part: Some("".into()), ..Default::default() }, None), [6]);
    assert_eq!(ids(&prj, &ItemFilter { group: Some(7), ..Default::default() }, None), [5]);
    // Every criterion has to hold.
    let both = ItemFilter { kinds: vec![ItemKind::Device], part: Some("*K2".into()), ..Default::default() };
    assert_eq!(ids(&prj, &both, None), [3]);
    assert!(kinds("rail, shelf").unwrap_err().contains("shelf"));
}

#[test]
fn items_are_chosen_by_what_carries_them() {
    let prj = project();
    let on = |item, nested| ids(&prj, &ItemFilter { mounted_on: Some(Support { item, nested }), ..Default::default() }, None);
    assert_eq!(on(1, false), [2, 3]);
    assert_eq!(on(1, true), [2, 3, 4]);
    assert_eq!(on(2, true), [] as [u64; 0]);
    assert_eq!(on(0, false), [1, 5, 6]);
    assert_eq!(on(0, true), [1, 2, 3, 4, 5, 6]);
}

#[test]
fn items_are_chosen_by_a_property_of_their_part_or_device() {
    let mut prj = project();
    prj.devices.entry("-K1".into()).or_default().values.insert("device.simultaneity_factor".into(), "0.5".into());
    let by = |text: &str| ids(&prj, &ItemFilter { property: Some(PropertyFilter::parse(&prj, text).unwrap()), ..Default::default() }, None);
    // The accessory has no device, only a part.
    assert_eq!(by("part.weight > 1 kg"), [3, 4]);
    assert_eq!(by("part.weight < 500 g"), [2]);
    assert_eq!(by("simultaneity_factor = 0.5"), [2]);
    // An item without the value satisfies no comparison: the rail and the duct name parts the project lacks,
    // MAKER.K3 states no weight.
    assert_eq!(by("simultaneity_factor < 2"), [2]);
    prj.parts.push(Part { number: "MAKER.K3".into(), ..Default::default() });
    prj.layout.enclosures[0].items[5].part = "MAKER.K3".into();
    assert_eq!(ids(&prj, &ItemFilter { property: Some(PropertyFilter::parse(&prj, "part.weight < 500 g").unwrap()), ..Default::default() }, None), [2]);
    let refused = |text: &str| PropertyFilter::parse(&prj, text).unwrap_err();
    assert!(refused("no_such_property > 1").contains("no_such_property"));
    assert!(refused("part.no_such_property > 1").contains("no_such_property"));
    assert!(refused("heavy").contains("heavy"));
}
