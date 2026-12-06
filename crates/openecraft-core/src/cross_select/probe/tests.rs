use super::*;
use crate::integration;
use crate::sample;

struct Views {
    prj: Project,
    an: Analysis,
    bom: Vec<BomLine>,
    points: Vec<plc::Point>,
}

fn views() -> Views {
    let prj = sample::demo_project();
    let an = Analysis::build(&prj);
    let bom = integration::bom(&prj, &an);
    let points = plc::points(&prj, &an.netlist);
    Views { prj, an, bom, points }
}

impl Views {
    fn shown(&self, p: &Probe) -> Shown {
        p.shown(&self.prj, &self.an, &self.bom, &self.points)
    }
}

#[test]
fn a_point_without_a_card_probes_the_device_it_is_wired_to() {
    let v = views();
    let Some(point) = v.points.iter().find(|p| p.card.is_empty() && !p.connected.is_empty()) else { return };
    let mut p = Probe::default();
    p.from_plc(point);
    let tag = p.tag.clone().expect("the connected device");
    assert!(v.shown(&p).plc.contains(&(point.page, point.id)));
    assert!(point.connected.contains(&tag));
}

#[test]
fn nothing_probed_shows_nothing() {
    let v = views();
    assert_eq!(v.shown(&Probe::default()), Shown::default());
}
