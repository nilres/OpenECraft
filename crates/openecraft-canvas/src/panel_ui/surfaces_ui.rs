//! The mounting surfaces among the properties of an enclosure (roadmap F16.4): what each carries, and
//! the exchange of the equipment of two of them. What does not fit after it, or after an exchange of the
//! part of the enclosure, is listed there.

use super::{PanelUi, View};
use openecraft_core::analysis::Analysis;
use openecraft_core::model::Project;
use openecraft_core::panel::surfaces::{self, Misfit};
use openecraft_core::panel::{enclosure_part, types, Enclosure, EnclosureExt, Face, MountingPlane, PanelItem};
use openecraft_core::routing3d::manual;
use openecraft_i18n::{tr, tr_fmt};

/// What the section keeps between frames.
#[derive(Clone, Debug, Default)]
pub struct Exchange {
    /// The surface the one shown is exchanged with.
    with: Option<Face>,
    done: Option<Done>,
}

/// What was exchanged last.
#[derive(Clone, Debug)]
enum What {
    /// The equipment of surfaces: the items and copper bars moved.
    Surfaces(Vec<u64>),
    /// The part of the enclosure.
    Part(enclosure_part::Before),
}

/// The last exchange.
#[derive(Clone, Debug)]
struct Done {
    enclosure: u64,
    what: What,
    /// The items, the planes and the size as `misfits` was found for them.
    seen: Seen,
    misfits: Vec<Misfit>,
}

type Seen = (Vec<PanelItem>, Vec<MountingPlane>, String, [f32; 3]);

fn seen(e: &Enclosure) -> Seen {
    (e.items.clone(), e.planes.clone(), e.part.clone(), [e.width, e.height, e.depth])
}

impl Done {
    fn new(prj: &Project, ei: usize, what: What) -> Done {
        let e = &prj.layout.enclosures[ei];
        let mut done = Done { enclosure: e.id, what, seen: seen(e), misfits: Vec::new() };
        done.find(prj, ei);
        done
    }

    fn find(&mut self, prj: &Project, ei: usize) {
        self.misfits = match &self.what {
            What::Surfaces(ids) => surfaces::misfits(prj, ei, ids),
            What::Part(before) => enclosure_part::misfits(prj, ei, before),
        };
    }
}

impl PanelUi {
    /// Exchanges the equipment of the surface shown for that of `with`, or moves it there, and shows
    /// where it went.
    pub(super) fn exchange_surface(&mut self, prj: &mut Project, ei: usize, with: Face, one_way: bool) {
        match surfaces::exchange(prj, ei, self.face, with, one_way) {
            Ok(done) => {
                let n = done.moved.len() + done.bars.len();
                self.status = if done.misfits.is_empty() { tr_fmt!("{} items moved", n) } else { tr_fmt!("{} items moved, {} problems", n, done.misfits.len()) };
                self.exchange.done = Some(Done::new(prj, ei, What::Surfaces([done.moved, done.bars].concat())));
                self.exchange.with = Some(self.face);
                self.front_face(with, false);
            }
            Err(e) => self.status = e,
        }
    }

    /// Gives the enclosure another part of the project, or says why not; what does not fit any more is listed in its properties.
    pub(super) fn exchange_part(&mut self, prj: &mut Project, ei: usize, number: &str) -> bool {
        let routes = manual::Before::of(prj, ei);
        match enclosure_part::exchange(prj, ei, number) {
            Ok(before) => {
                if let Some(routes) = routes.filter(|b| b.moved(prj)) {
                    let an = Analysis::build(prj);
                    manual::go_along(prj, &an.routing, &routes);
                }
                let done = Done::new(prj, ei, What::Part(before));
                self.status = tr_fmt!("{} is {} now, {} problems", prj.layout.enclosures[ei].name, number, done.misfits.len());
                self.exchange.done = Some(done);
                self.switch_enclosure(ei);
                self.selection.clear();
                true
            }
            Err(e) => {
                self.status = e;
                false
            }
        }
    }

    /// What does not fit after the last exchange in the enclosure.
    pub(super) fn misfits_list(&mut self, ui: &mut egui::Ui, prj: &Project, ei: usize) {
        let e = &prj.layout.enclosures[ei];
        let Some(done) = self.exchange.done.as_mut().filter(|d| d.enclosure == e.id) else { return };
        // What was put right since is no longer listed.
        let now = seen(e);
        if done.seen != now {
            done.seen = now;
            done.find(prj, ei);
        }
        if !done.misfits.is_empty() {
            ui.label(tr("Does not fit after the exchange:"));
        }
        let mut select = None;
        for m in &done.misfits {
            let text = egui::RichText::new(&m.reason).color(crate::style::warning());
            if ui.add(egui::Label::new(text).sense(egui::Sense::click())).on_hover_text(tr("Selects the items")).clicked() {
                select = Some(m.items.iter().copied().filter(|id| e.item(*id).is_some()).collect::<std::collections::BTreeSet<u64>>());
            }
        }
        if let Some(ids) = select {
            // Shown where the first of them is.
            if let Some(face) = ids.first().and_then(|id| e.item(*id)).map(|i| i.face).filter(|f| *f != self.face && self.view == View::Front) {
                self.front_face(face, false);
            }
            self.selection = ids;
        }
    }

    pub(super) fn surfaces_section(&mut self, ui: &mut egui::Ui, prj: &mut Project, ei: usize) {
        let e = &prj.layout.enclosures[ei];
        let faces = types::mounting_faces(e);
        if faces.len() < 2 {
            return;
        }
        let count = |f: Face| e.items.iter().filter(|i| i.face == f).count();
        let mut show = None;
        let mut asked = None;
        egui::CollapsingHeader::new(tr("Mounting surfaces")).id_salt("surfaces").show(ui, |ui| {
            for &f in faces.iter().filter(|f| count(**f) > 0 || **f == self.face) {
                if ui.selectable_label(self.face == f && self.view == View::Front, tr_fmt!("{} ({} items)", e.face_title(f), count(f))).clicked() {
                    show = Some(f);
                }
            }
            let with = self.exchange.with.filter(|f| *f != self.face && faces.contains(f)).or_else(|| faces.iter().copied().find(|f| *f != self.face));
            let Some(mut with) = with.filter(|_| faces.contains(&self.face)) else { return };
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Other surface"));
                egui::ComboBox::from_id_salt("exchange_with").selected_text(e.face_title(with)).show_ui(ui, |ui| {
                    for &f in faces.iter().filter(|f| **f != self.face) {
                        ui.selectable_value(&mut with, f, e.face_title(f));
                    }
                });
                self.exchange.with = Some(with);
                let hint = tr("Everything on the two surfaces changes places, cutouts and copper bars too; each item keeps its distance from the left top corner. What does not fit there is listed");
                if ui.add_enabled(count(self.face) + count(with) > 0, egui::Button::new(tr("Exchange"))).on_hover_text(hint).clicked() {
                    asked = Some((with, false));
                }
                if ui.add_enabled(count(self.face) > 0, egui::Button::new(tr("Move over"))).on_hover_text(tr("Everything on the surface shown goes to the other one, what is there stays")).clicked() {
                    asked = Some((with, true));
                }
            });
        });
        if let Some(f) = show {
            self.front_face(f, false);
        }
        if let Some((with, one_way)) = asked {
            self.exchange_surface(prj, ei, with, one_way);
        }
    }
}

#[cfg(test)]
mod tests;
