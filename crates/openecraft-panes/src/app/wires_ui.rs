//! Wire crossing settings: how wires jump over the wires they cross, how T-connections
//! are marked, and whether moved items route their connections anew.

use crate::session::Session;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_i18n::tr;
use openecraft_core::geom::{p, P};
use openecraft_core::parts::{self, PartsDb};
use openecraft_core::model::{JumpStyle, JumpWire, Project, SourceBy, TeeStyle, Wire, WireSettings};
use openecraft_core::render::jumps;
use openecraft_ui::icons::{self, Icon};

/// The wire settings `after` instead of the project's, as an edit that stays open while the user clicks: one undo
/// step at the commit after the gesture.
pub fn open_wire_settings(session: &mut Session, after: WireSettings) -> Result<(), String> {
    if after == session.prj.wire_settings {
        return Ok(());
    }
    if after.source_by != session.prj.wire_settings.source_by {
        // The connections turn round with the rule; their routes in the panel layout too.
        let mut next = Project::clone(&session.prj);
        next.wire_settings = after;
        openecraft_core::netlist::ends::align_routes(&mut next);
        let ops = openecraft_core::engine::diff(&session.prj, &next);
        return session.apply_ops(ops.into_iter().map(Op::Typed).collect()).map_err(|e| e.to_string());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::wire_settings(session.prj.wire_settings.clone()), FieldValue::wire_settings(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// The standard cable of the project and the parts to choose from; gives the part chosen (empty: none).
pub fn standard_cable(ui: &mut egui::Ui, prj: &Project, db: &PartsDb) -> Option<String> {
    let now = &prj.wire_settings.standard_cable;
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        if now.is_empty() {
            ui.label(tr("None: the cores are numbered"));
        } else {
            ui.monospace(now);
            match openecraft_core::core_rules::standard_cable(prj) {
                Some(p) => ui.label(p.tech_value("Cores").unwrap_or_default()).on_hover_text(&p.description),
                None => ui.colored_label(ui.visuals().warn_fg_color, tr("Not in the project")),
            };
            if icons::button(ui, Icon::Delete, tr("No standard cable")).clicked() {
                chosen = Some(String::new());
            }
        }
        ui.menu_button(tr("Choose a cable part…"), |ui| {
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                let parts = parts::group_choices(&prj.parts, Some(db), "Cables");
                for p in parts.iter().filter(|p| p.number != *now && p.tech_value("Cores").is_some_and(|c| !c.trim().is_empty())) {
                    if ui.button(format!("{}  {}", p.number, p.description)).clicked() {
                        chosen = Some(p.number.clone());
                        ui.close();
                    }
                }
            });
        });
    });
    ui.weak(tr("A cable definition line drawn by hand gives the connections it crosses those cores of this cable that fit them. The new cable takes neither its part nor its type. Over wires of a cable, the line continues that cable."));
    chosen
}

pub fn jump_title(s: JumpStyle) -> &'static str {
    match s {
        JumpStyle::None => tr("No jump: plain crossing, connections have dots"),
        JumpStyle::Arc => tr("Arc"),
        JumpStyle::Bridge => tr("Bridge"),
        JumpStyle::Gap => tr("Gap"),
    }
}

pub fn source_by_title(s: SourceBy) -> &'static str {
    match s {
        SourceBy::Placement => tr("By placement: the end placed first"),
        SourceBy::TagOrder => tr("By tag order: the end whose device tag comes first"),
    }
}

pub fn jump_wire_title(w: JumpWire) -> &'static str {
    match w {
        JumpWire::Vertical => tr("The vertical wire"),
        JumpWire::Horizontal => tr("The horizontal wire"),
    }
}

pub fn tee_title(s: TeeStyle) -> &'static str {
    match s {
        TeeStyle::Dot => tr("Dot"),
        TeeStyle::LargeDot => tr("Large dot"),
        TeeStyle::None => tr("No dot: plain T"),
    }
}

/// A crossing and a T-connection drawn in the chosen styles.
pub fn preview(ui: &mut egui::Ui, s: &WireSettings) {
    const SCALE: f32 = 5.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0 * SCALE, 20.0 * SCALE), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let color = ui.visuals().text_color();
    let at = |q: P| rect.min + egui::vec2((q.x + 2.0) * SCALE, (q.y + 2.0) * SCALE);
    let wire = |id: u64, a: P, b: P| Wire { id, a, b, ..Default::default() };
    let level = wire(1, p(0.0, 8.0), p(40.0, 8.0));
    let upright = wire(2, p(12.0, 0.0), p(12.0, 16.0));
    let tee = wire(3, p(28.0, 8.0), p(28.0, 16.0));
    let crossing = [p(12.0, 8.0)];
    let jumping = if s.jump_wire == JumpWire::Horizontal { level.id } else { upright.id };
    for w in [&level, &upright, &tee] {
        let at_jumps: &[P] = if w.id == jumping { &crossing } else { &[] };
        for line in jumps::strokes(w, at_jumps, s.jump) {
            painter.add(egui::Shape::line(line.into_iter().map(at).collect(), egui::Stroke::new(1.5, color)));
        }
    }
    let dot = match s.tee {
        TeeStyle::Dot => Some(jumps::DOT_R),
        TeeStyle::LargeDot => Some(jumps::LARGE_DOT_R),
        TeeStyle::None => None,
    };
    if let Some(r) = dot {
        painter.circle_filled(at(p(28.0, 8.0)), r * SCALE, color);
    }
}
