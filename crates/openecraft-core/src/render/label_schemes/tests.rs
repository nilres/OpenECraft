use super::*;
use crate::model::panel::ItemLabel;
use crate::model::panel_labels::{LabelAnchor, LabelGround};

/// What a page draws: the texts with their places, looks and colours, and the filled areas.
#[derive(Default)]
struct Drawn {
    texts: Vec<(P, String, TextStyle, Ink)>,
    areas: Vec<(Vec<P>, Ink)>,
}

impl Draw for Drawn {
    fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
    fn poly(&mut self, pts: &[P], _: bool, _: f32, ink: Ink, fill: bool) {
        if fill {
            self.areas.push((pts.to_vec(), ink));
        }
    }
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
    fn text(&mut self, pos: P, text: &str, size: f32, h: Anchor, v: VAnchor, ink: Ink) {
        self.texts.push((pos, text.into(), TextStyle::plain(size, h, v), ink));
    }
    fn styled_text(&mut self, pos: P, text: &str, style: &TextStyle, ink: Ink) {
        self.texts.push((pos, text.into(), *style, ink));
    }
    fn image(&mut self, _: &ImageItem) {}
}

/// A mounting layout page of an enclosure of `width` mm with these items.
fn page_of(width: f32, items: Vec<PanelItem>) -> Project {
    let mut prj = Project::default();
    prj.layout.enclosures.push(Enclosure { id: 5, name: "+S1".into(), width, height: width * 0.6, depth: 200.0, items, ..Default::default() });
    let mut page = Page::new(77, "9", "", PageKind::Mounting(5));
    page.label_scheme = "Mine".into();
    prj.pages.push(page);
    prj
}

/// Eight relays of 6.2 mm side by side.
fn relays() -> Vec<PanelItem> {
    (0..8).map(|i| PanelItem { id: 10 + i, kind: ItemKind::Device, tag: format!("+S1-K1{i}"), part: "R1".into(), x: 40.0 + 6.2 * i as f32, y: 20.0, w: 6.2, h: 80.0, d: 70.0, ..Default::default() }).collect()
}

fn ducts() -> Vec<PanelItem> {
    let duct = |id, x, y, w, h| PanelItem { id, kind: ItemKind::Duct, part: "D40".into(), x, y, w, h, d: 60.0, ..Default::default() };
    vec![duct(1, 20.0, 20.0, 400.0, 40.0), duct(2, 20.0, 80.0, 40.0, 200.0)]
}

fn with_rule(prj: &mut Project, rule: LabelRule) {
    prj.panel_label_schemes = vec![PanelLabelScheme { name: "Mine".into(), rules: vec![rule] }];
}

fn drawn(prj: &Project) -> Drawn {
    let an = Analysis::build(prj);
    let mut d = Drawn::default();
    draw_page(&mut d, prj, &an.index, &an, prj.pages.len() - 1, &Opts::default());
    d
}

fn labels<'a>(d: &'a Drawn, holds: &str) -> Vec<&'a (P, String, TextStyle, Ink)> {
    d.texts.iter().filter(|t| t.1.contains(holds)).collect()
}

#[test]
fn a_page_without_a_scheme_and_one_whose_scheme_changes_nothing_are_drawn_as_before() {
    let mut prj = crate::sample::demo_project();
    let pages: Vec<usize> = (0..prj.pages.len()).filter(|i| matches!(prj.pages[*i].kind, PageKind::Mounting(_))).collect();
    let an = Analysis::build(&prj);
    let svg = |prj: &Project| pages.iter().map(|i| crate::svg::page_svg_with(prj, &an, *i)).collect::<Vec<_>>();
    let before = svg(&prj);
    assert!(!before.is_empty());
    // A scheme the project does not have, then one without a rule that says anything.
    pages.iter().for_each(|i| prj.pages[*i].label_scheme = "Mine".into());
    assert!(svg(&prj) == before);
    prj.panel_label_schemes = vec![PanelLabelScheme { name: "Mine".into(), rules: Labelled::ALL.map(LabelRule::new).to_vec() }];
    assert!(svg(&prj) == before);
    with_rule(&mut prj, LabelRule { hidden: true, ..LabelRule::new(Labelled::Duct) });
    assert!(svg(&prj) != before);
}

#[test]
fn narrow_relays_show_their_tags_upright_without_overlap() {
    let mut prj = page_of(100.0, relays());
    let numbered = drawn(&prj);
    assert!(!labels(&numbered, "1  -K10").is_empty(), "without a scheme: numbers and a legend");
    with_rule(&mut prj, LabelRule { turn: LabelTurn::Fit, min_size: Some(1.8), ..LabelRule::new(Labelled::Device) });
    let d = drawn(&prj);
    assert!(labels(&d, "  -K1").is_empty(), "no legend");
    let tags = labels(&d, "-K1");
    assert_eq!(tags.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), (0..8).map(|i| format!("-K1{i}")).collect::<Vec<_>>());
    assert!(tags.iter().all(|t| t.2.angle == 90.0 && t.2.size >= 1.8), "{tags:?}");
    assert!(tags.windows(2).all(|t| t[1].0.x - t[0].0.x >= t[0].2.size * 1.5 - 1e-3), "{tags:?}");
}

#[test]
fn a_label_that_fits_no_way_gets_a_number_unless_the_scheme_says_so() {
    let mut prj = page_of(2000.0, relays());
    let rule = LabelRule { turn: LabelTurn::Fit, ..LabelRule::new(Labelled::Device) };
    with_rule(&mut prj, rule.clone());
    assert_eq!(labels(&drawn(&prj), "  -K1").len(), 8);
    with_rule(&mut prj, LabelRule { no_numbers: true, ..rule.clone() });
    let d = drawn(&prj);
    assert!(labels(&d, "  -K1").is_empty() && labels(&d, "-K1").len() == 8);
    with_rule(&mut prj, LabelRule { hidden: true, ..rule });
    assert!(labels(&drawn(&prj), "K1").is_empty());
}

#[test]
fn the_text_of_a_scheme_is_a_format_read_at_the_item_and_at_its_device() {
    let mut prj = page_of(600.0, ducts());
    let texts = |prj: &Project, holds: &str| labels(&drawn(prj), holds).iter().map(|t| t.1.clone()).collect::<Vec<_>>();
    assert_eq!(texts(&prj, "L = ").len(), 2);
    let format = |f: &str| LabelRule { format: f.into(), ..LabelRule::new(Labelled::Duct) };
    with_rule(&mut prj, format("\"only \" & item.length"));
    assert_eq!(texts(&prj, "only"), ["only 400", "only 200"]);
    assert!(texts(&prj, "L = ").is_empty(), "every duct follows");
    with_rule(&mut prj, format("\"only \" & item.cross_section & \"/\" & item.kind & \"/\" & item.part & \"/\" & item.enclosure"));
    assert_eq!(texts(&prj, "only")[0], "only 40 × 60/duct/D40/+S1");
    // A format that fails shows it, it does not leave the label out.
    with_rule(&mut prj, format("item.nothing"));
    assert_eq!(texts(&prj, ERROR_TEXT).len(), 2);
    // A device: its own properties beside those of the item.
    let mut prj = page_of(200.0, vec![PanelItem { id: 3, kind: ItemKind::Device, tag: "+S1-Q1".into(), x: 20.0, y: 20.0, w: 120.0, h: 60.0, ..Default::default() }]);
    prj.devices.insert("+S1-Q1".into(), DeviceData { description: "Main".into(), ..Default::default() });
    with_rule(&mut prj, LabelRule { format: "item.short_tag & \" \" & device.description".into(), ..LabelRule::new(Labelled::Device) });
    assert_eq!(texts(&prj, "Main"), ["-Q1 Main"]);
}

#[test]
fn height_colour_background_place_and_direction_are_those_of_the_scheme() {
    let item = PanelItem { id: 3, kind: ItemKind::Device, tag: "+S1-Q1".into(), x: 20.0, y: 20.0, w: 120.0, h: 60.0, ..Default::default() };
    let mut prj = page_of(200.0, vec![item]);
    let centre = labels(&drawn(&prj), "-Q1")[0].0;
    let (_, views) = mounting_page::views(&prj, prj.pages.len() - 1).unwrap();
    let k = 1.0 / views[0].scale();
    let rule = LabelRule { size: Some(3.0), color: Some([200, 0, 0]), ground: LabelGround::Color([255, 255, 0]), ..LabelRule::new(Labelled::Device) };
    with_rule(&mut prj, rule.clone());
    let d = drawn(&prj);
    let tag = labels(&d, "-Q1")[0];
    assert_eq!((tag.2.size, tag.3), (3.0, Ink::Color([200, 0, 0])));
    assert!(tag.0.dist(centre) < 1e-3);
    assert!(d.areas.iter().any(|(_, ink)| *ink == Ink::Color([255, 255, 0])));
    // At the lower right corner, 1 mm from its edges, then moved.
    with_rule(&mut prj, LabelRule { anchor: Some(LabelAnchor::BottomRight), padding: 1.0, ..rule.clone() });
    let (at, half) = (labels(&drawn(&prj), "-Q1")[0].0, p((text::drawn_width("-Q1", 3.0, false) + 1.2) / 2.0, 2.25));
    assert!(at.dist(centre + p(60.0 * k - 1.0, 30.0 * k - 1.0) - half) < 0.01, "{at:?}");
    with_rule(&mut prj, LabelRule { anchor: Some(LabelAnchor::BottomRight), padding: 1.0, offset: p(2.0, -3.0), turn: LabelTurn::Vertical, ..rule });
    let turned = drawn(&prj);
    let tag = labels(&turned, "-Q1")[0];
    assert_eq!(tag.2.angle, 90.0);
    assert!(tag.0.dist(centre + p(60.0 * k - 1.0 - half.y + 2.0, 30.0 * k - 1.0 - half.x - 3.0)) < 0.01, "{:?}", tag.0);
}

#[test]
fn what_the_user_set_at_an_item_goes_before_the_scheme() {
    let mut prj = page_of(600.0, ducts());
    prj.layout.enclosures[0].items[0].label = ItemLabel { offset: Some(p(0.0, 100.0)), angle: Some(45.0), size: Some(30.0), ..Default::default() };
    let rule = LabelRule { format: "\"only \" & item.length".into(), size: Some(2.0), turn: LabelTurn::Horizontal, anchor: Some(LabelAnchor::Left), offset: p(5.0, 0.0), ..LabelRule::new(Labelled::Duct) };
    with_rule(&mut prj, rule);
    let (_, views) = mounting_page::views(&prj, prj.pages.len() - 1).unwrap();
    let k = 1.0 / views[0].scale();
    let d = drawn(&prj);
    let (own, other) = (labels(&d, "only 400")[0], labels(&d, "only 200")[0]);
    assert_eq!((own.2.angle, own.2.size), (45.0, 30.0 * k));
    assert!(own.0.dist(views[0].at(p(220.0, 140.0))) < 0.01, "{:?}", own.0);
    assert_eq!((other.2.angle, other.2.size), (0.0, 2.0));
}

#[test]
fn a_scheme_of_the_company_goes_before_one_of_the_project() {
    let mut prj = page_of(600.0, ducts());
    let format = |f: &str| LabelRule { format: f.into(), ..LabelRule::new(Labelled::Duct) };
    with_rule(&mut prj, format("\"ours\""));
    assert_eq!(labels(&drawn(&prj), "ours").len(), 2);
    prj.standards.order = vec!["acme".into()];
    prj.standards.libraries.entry("acme".into()).or_default().panel_label_scheme.push(PanelLabelScheme { name: "Mine".into(), rules: vec![format("\"theirs\"")] });
    let d = drawn(&prj);
    assert_eq!((labels(&d, "ours").len(), labels(&d, "theirs").len()), (0, 2));
}
