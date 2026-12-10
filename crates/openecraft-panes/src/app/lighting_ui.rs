//! The panes of the lighting area: the lighting view with the results of the rooms, which
//! are calculated beside the window, the data of the room or luminaire picked in it and
//! the table of the rooms with the values asked for and reached. A pane takes the session
//! and the state of the area; what it writes is a command of the plugin `lighting`.

use crate::session::Session;
use egui::RichText;
use openecraft_api::Plugins;
use openecraft_canvas::lighting_ui::{Action, LightingUi, Picked};
use openecraft_core::engine::Origin;
use openecraft_core::lighting::arrange;
use openecraft_core::lighting::{self, Calculation, RoomLighting, Source};
use openecraft_core::model::Project;
use openecraft_core::panel;
use openecraft_core::render::lighting_plan::{self as plan, RoomMap};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_session::lighting::{Results, Shown};
use serde_json::{json, Map, Value};

/// What of a luminaire the pane changes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Placing {
    /// Its middle in the floor plan of its room, mm.
    at: [f32; 2],
    suspension: f32,
    turn: f32,
}

/// Values of the data pane that are not in the project yet (a field is being dragged).
#[derive(Clone, Debug, PartialEq)]
enum Edit {
    /// A room by its id.
    Room(u64, RoomLighting),
    /// A luminaire by its item.
    Luminaire(u64, Placing),
}

/// What a field of luminaires is arranged with in the pane of a room.
#[derive(Default)]
struct FieldChoice {
    /// Part number of the luminaire; empty: the first of the list.
    part: String,
    /// The luminaires on the ceiling stay.
    keep: bool,
    /// The luminaires to choose from, as of a revision of the project.
    parts: Option<(u64, Vec<(String, String)>)>,
    /// The room of the last field (its id) and what it gave.
    done: Option<(u64, String)>,
}

/// The state of the lighting area.
#[derive(Default)]
pub struct LightingPanes {
    pub view: LightingUi,
    pub results: Results,
    /// The history revision the results were asked for.
    rev: Option<u64>,
    edit: Option<Edit>,
    field: FieldChoice,
}

impl LightingPanes {
    /// Has every room calculated whose result is not of its present state, and takes the
    /// results that are ready.
    pub fn refresh(&mut self, session: &Session, ctx: &egui::Context) {
        let rev = session.history.rev;
        if self.rev == Some(rev) {
            self.results.poll();
            return;
        }
        let rooms = panel::rooms(&session.prj.layout);
        self.results.keep(&rooms.iter().map(|&ri| session.prj.layout.enclosures[ri].id).collect());
        self.results.update(Some(&crate::jobs::runner(ctx)), &session.prj, &rooms);
        self.rev = Some(rev);
    }

    /// Another project is in front: its rooms are looked at anew, nothing typed is kept.
    pub fn follow_project(&mut self) {
        self.rev = None;
        self.edit = None;
        self.field.parts = None;
        self.field.done = None;
    }

    /// A room is picked: a field of luminaires can be arranged in it.
    pub fn can_arrange(&self) -> bool {
        matches!(self.view.picked, Some(Picked::Room(_)))
    }

    /// The luminaires a field can be made of, read again when the project changed.
    fn field_parts(&mut self, session: &Session) -> &[(String, String)] {
        let rev = session.history.rev;
        if self.field.parts.as_ref().is_none_or(|p| p.0 != rev) {
            self.field.parts = Some((rev, arrange::parts(&session.prj)));
        }
        self.field.parts.as_ref().map_or(&[], |p| &p.1)
    }

    /// The luminaire a field is made of: the one chosen, else the first of the list.
    fn field_part(&mut self, session: &Session) -> Option<String> {
        let chosen = self.field.part.clone();
        let parts = self.field_parts(session);
        parts.iter().find(|p| p.0 == chosen).or(parts.first()).map(|p| p.0.clone())
    }

    /// Puts the smallest field of the luminaire chosen that reaches what the room picked
    /// asks for on its ceiling. Gives the message of a command that failed.
    pub fn arrange(&mut self, session: &mut Session, plugins: &Plugins) -> Option<String> {
        let Some(Picked::Room(id)) = self.view.picked else {
            return Some(tr("Pick a room in the lighting view first").to_string());
        };
        let name = session.prj.layout.enclosures[room_index(&session.prj, id)?].name.clone();
        let Some(part) = self.field_part(session) else {
            return Some(tr("No luminaire for the ceiling with a light distribution or a luminous flux is known").to_string());
        };
        self.field.done = None;
        match run(session, plugins, "arrange_luminaires", json!({ "room": name, "part": part, "keep": self.field.keep })) {
            Ok(out) => {
                let number = |key: &str, digits: usize| format!("{:.*}", digits, out[key].as_f64().unwrap_or(0.0));
                let (n, columns, rows) = (number("luminaires", 0), number("columns", 0), number("rows", 0));
                let text = if out["reached"].as_bool() == Some(true) {
                    tr_fmt!("Luminaires: {} ({} × {}), {} lx on average, uniformity {}", n, columns, rows, number("average", 0), number("uniformity", 2))
                } else {
                    tr_fmt!("Luminaires: {} ({} × {}), {} lx on average, but the uniformity is only {}", n, columns, rows, number("average", 0), number("uniformity", 2))
                };
                self.field.done = Some((id, text));
                None
            }
            Err(e) => Some(e),
        }
    }

    /// Stops the running calculations, or starts those again that were stopped.
    pub fn toggle_calculation(&mut self) {
        if self.results.running() > 0 {
            self.results.stop();
        } else {
            self.results.restart();
            self.rev = None;
        }
    }

    /// Every room is calculated or being calculated: none waits for Calculate.
    pub fn calculating(&self) -> bool {
        !self.results.stopped()
    }

    /// Another project: nothing of the one before is left.
    pub fn clear(&mut self) {
        let show = self.view.show;
        *self = LightingPanes::default();
        self.view.show = show;
    }
}

/// Runs a command of the plugin `lighting` on the project.
fn run(session: &mut Session, plugins: &Plugins, name: &str, args: Value) -> Result<Value, String> {
    let command = plugins.command(name).ok_or_else(|| tr("The plugin of the lighting calculation is switched off").to_string())?;
    session.run_command(plugins, command, Origin::Editor, args.as_object().unwrap_or(&Map::new()))
}

/// A number for a command: without the noise of an `f32`.
fn number(v: f32) -> Value {
    json!((f64::from(v) * 1000.0).round() / 1000.0)
}

fn room_index(prj: &Project, id: u64) -> Option<usize> {
    prj.layout.enclosures.iter().position(|e| e.id == id && e.is_room())
}

/// The rooms the view shows that have a result, each with it.
fn shown_rooms(prj: &Project, st: &LightingPanes) -> Vec<(usize, Shown)> {
    st.view.rooms(prj).into_iter().filter_map(|ri| Some((ri, st.results.get(prj.layout.enclosures[ri].id)?))).collect()
}

/// The lighting view of the level chosen. Gives the message of a command that failed.
pub fn lighting_view_pane(session: &mut Session, plugins: &Plugins, st: &mut LightingPanes, ui: &mut egui::Ui) -> Option<String> {
    st.refresh(session, ui.ctx());
    let prj: &Project = &session.prj;
    st.view.settle(prj);
    let shown = shown_rooms(prj, st);
    let maps: Vec<RoomMap> = shown.iter().map(|(ri, s)| RoomMap { room: *ri, result: &s.result, current: s.current }).collect();
    match st.view.show(ui, prj, &maps) {
        Some(Action::Move { item, x, z }) => run(session, plugins, "set_luminaire", json!({ "item": item, "x": number(x.round()), "z": number(z.round()) })).err(),
        None => None,
    }
}

/// The levels with rooms, for the menu of the ribbon.
pub fn lighting_level_menu(prj: &Project, view: &mut LightingUi, ui: &mut egui::Ui) {
    let levels = plan::levels(prj);
    if levels.is_empty() {
        ui.label(tr("The project has no rooms"));
    }
    let several = levels.len() > 1;
    for (id, name) in levels {
        if ui.selectable_label(!view.all && view.level == id, name).clicked() {
            view.set_level(id);
            ui.close();
        }
    }
    if several {
        ui.separator();
        if ui.selectable_label(view.all, tr("All levels")).on_hover_text(tr("Shows the levels beside each other, in 3D as they stand")).clicked() {
            view.set_all();
            ui.close();
        }
    }
}

/// The data of what is picked in the lighting view. Gives the message of a command that
/// failed.
pub fn lighting_data_pane(session: &mut Session, plugins: &Plugins, st: &mut LightingPanes, ui: &mut egui::Ui) -> Option<String> {
    st.refresh(session, ui.ctx());
    st.view.settle(&session.prj);
    let mut error = None;
    egui::ScrollArea::vertical().id_salt("lighting_data").auto_shrink([false, false]).show(ui, |ui| match st.view.picked {
        None => {
            st.edit = None;
            ui.label(tr("Pick a room or a luminaire in the lighting view"));
        }
        Some(Picked::Room(id)) => error = room_data(session, plugins, st, ui, id),
        Some(Picked::Luminaire(room, item)) => error = luminaire_data(session, plugins, st, ui, room, item),
    });
    error
}

/// A field for a number that changes the project when it is left or let go.
fn field(ui: &mut egui::Ui, v: &mut f32, range: std::ops::RangeInclusive<f32>, speed: f64, decimals: usize, suffix: &str) -> egui::Response {
    ui.add(egui::DragValue::new(v).range(range).clamp_existing_to_range(false).speed(speed).max_decimals(decimals).update_while_editing(false).suffix(suffix))
}

fn room_form(ui: &mut egui::Ui, l: &mut RoomLighting, height: f32) {
    egui::Grid::new("lighting_room").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
        ui.label(tr("Use"));
        let shown = lighting::use_of(&l.usage).map_or(tr("(none)"), |u| tr(u.name));
        egui::ComboBox::from_id_salt("lighting_use").selected_text(shown).width(190.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut l.usage, String::new(), tr("(none)"));
            for u in lighting::USES {
                ui.selectable_value(&mut l.usage, u.key.to_string(), tr(u.name)).on_hover_text(tr_fmt!("{} lx, uniformity {}", u.lux, u.uniformity));
            }
        });
        ui.end_row();
        let of_use = tr("0: that of the use");
        ui.label(tr("Required illuminance"));
        field(ui, &mut l.required, 0.0..=20_000.0, 10.0, 0, " lx").on_hover_text(of_use);
        ui.end_row();
        ui.label(tr("Required uniformity"));
        field(ui, &mut l.uniformity, 0.0..=1.0, 0.01, 2, "").on_hover_text(of_use);
        ui.end_row();
        ui.label(tr("Working plane"));
        field(ui, &mut l.plane, 0.0..=height.max(0.0), 10.0, 0, " mm").on_hover_text(tr("Height of the working plane above the floor"));
        ui.end_row();
        ui.label(tr("Wall zone"));
        field(ui, &mut l.wall_zone, 0.0..=5000.0, 10.0, 0, " mm").on_hover_text(tr("Strip along the walls that is no part of the working plane"));
        ui.end_row();
        ui.label(tr("Reflectance of the ceiling"));
        field(ui, &mut l.ceiling, 0.0..=1.0, 0.01, 2, "");
        ui.end_row();
        ui.label(tr("Reflectance of the walls"));
        field(ui, &mut l.walls, 0.0..=1.0, 0.01, 2, "");
        ui.end_row();
        ui.label(tr("Reflectance of the floor"));
        field(ui, &mut l.floor, 0.0..=1.0, 0.01, 2, "");
        ui.end_row();
        ui.label(tr("Maintenance factor"));
        field(ui, &mut l.maintenance, 0.0..=1.0, 0.01, 2, "").on_hover_text(tr("The share of the light that is left with aged lamps and dirty surfaces"));
        ui.end_row();
        ui.label(tr("Distance of the points"));
        field(ui, &mut l.grid, 0.0..=10_000.0, 10.0, 0, " mm").on_hover_text(tr("0: by the size of the room"));
        ui.end_row();
    });
}

/// What `set_room_lighting` is told to turn `now` into `l`.
fn room_args(room: &str, now: &RoomLighting, l: &RoomLighting) -> Value {
    let mut args = Map::new();
    args.insert("room".into(), json!(room));
    if l.usage != now.usage {
        args.insert("use".into(), json!(l.usage));
    }
    let numbers = [
        ("required", now.required, l.required),
        ("uniformity", now.uniformity, l.uniformity),
        ("plane", now.plane, l.plane),
        ("wall_zone", now.wall_zone, l.wall_zone),
        ("ceiling", now.ceiling, l.ceiling),
        ("walls", now.walls, l.walls),
        ("floor", now.floor, l.floor),
        ("maintenance", now.maintenance, l.maintenance),
        ("grid", now.grid, l.grid),
    ];
    for (key, _, to) in numbers.into_iter().filter(|(_, from, to)| from != to) {
        args.insert(key.into(), number(to));
    }
    Value::Object(args)
}

fn row(ui: &mut egui::Ui, name: &str, value: String) {
    ui.label(name);
    ui.label(value);
    ui.end_row();
}

/// The figures of a result below the form of its room.
fn room_result(ui: &mut egui::Ui, l: &RoomLighting, shown: Option<Shown>) {
    let Some(shown) = shown else {
        ui.label(RichText::new(tr("Calculating …")).weak());
        return;
    };
    let c: &Calculation = &shown.result;
    egui::Grid::new("lighting_room_result").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
        row(ui, tr("Average illuminance"), tr_fmt!("{} lx", format!("{:.0}", c.average)));
        row(ui, tr("Smallest illuminance"), tr_fmt!("{} lx", format!("{:.0}", c.minimum)));
        row(ui, tr("Largest illuminance"), tr_fmt!("{} lx", format!("{:.0}", c.maximum)));
        row(ui, tr("Uniformity"), format!("{:.2}", c.uniformity));
        row(ui, tr("Illuminance of the walls"), tr_fmt!("{} lx", format!("{:.0}", c.surfaces[1])));
        row(ui, tr("Illuminance of the ceiling"), tr_fmt!("{} lx", format!("{:.0}", c.surfaces[0])));
        row(ui, tr("Luminaires"), c.lights.to_string());
        row(ui, tr("Luminous flux"), format!("{:.0} lm", c.flux));
        row(ui, tr("Power"), format!("{:.0} W, {:.1} W/m²", c.power, c.power_density()));
    });
    if !shown.current {
        ui.label(RichText::new(tr("Calculating …")).weak());
    } else if let Some(target) = lighting::target(l) {
        if c.meets(&target) {
            ui.label(RichText::new(tr("The required values are reached")).color(crate::style::ok()));
        } else {
            ui.label(RichText::new(tr("The required values are not reached")).color(crate::style::error()));
        }
    }
    if c.dark > 0 {
        ui.label(RichText::new(tr_fmt!("Luminaires without a light distribution and without a luminous flux stay dark: {}", c.dark)).color(crate::style::warning()));
    }
    if c.estimated {
        ui.label(RichText::new(tr("A luminaire is calculated from its luminous flux alone: give its part a light distribution")).weak());
    }
}

fn room_data(session: &mut Session, plugins: &Plugins, st: &mut LightingPanes, ui: &mut egui::Ui, id: u64) -> Option<String> {
    let prj: &Project = &session.prj;
    let e = &prj.layout.enclosures[room_index(prj, id)?];
    let (name, now) = (e.name.clone(), e.lighting.clone());
    let mut l = match &st.edit {
        Some(Edit::Room(i, l)) if *i == id => l.clone(),
        _ => now.clone(),
    };
    ui.heading(&name);
    room_form(ui, &mut l, e.height);
    ui.separator();
    room_result(ui, &now, st.results.get(id));
    ui.separator();
    let arrange = field_form(session, st, ui, id);
    st.edit = (l != now).then(|| Edit::Room(id, l.clone()));
    let mut error = None;
    // A field being dragged writes when it is let go.
    if l != now && !ui.ctx().egui_is_using_pointer() {
        st.edit = None;
        error = run(session, plugins, "set_room_lighting", room_args(&name, &now, &l)).err();
    }
    if arrange && error.is_none() {
        error = st.arrange(session, plugins);
    }
    error
}

/// What a field of luminaires is made of in room `id`, and the button that arranges it;
/// true when it was pressed.
fn field_form(session: &Session, st: &mut LightingPanes, ui: &mut egui::Ui, id: u64) -> bool {
    ui.strong(tr("Field of luminaires"));
    let chosen = st.field_part(session);
    let parts: Vec<(String, String)> = st.field_parts(session).to_vec();
    let Some(chosen) = chosen else {
        ui.label(RichText::new(tr("No luminaire for the ceiling with a light distribution or a luminous flux is known")).weak());
        return false;
    };
    egui::ComboBox::from_id_salt("lighting_field_part").selected_text(&chosen).width(230.0).show_ui(ui, |ui| {
        for (number, description) in &parts {
            if ui.selectable_label(*number == chosen, number).on_hover_text(description).clicked() {
                st.field.part = number.clone();
            }
        }
    });
    ui.checkbox(&mut st.field.keep, tr("Keep the luminaires on the ceiling")).on_hover_text(tr("They stay and shine with the field; otherwise the field takes their place"));
    let pressed = ui.button(tr("Arrange")).on_hover_text(tr("Puts the smallest regular field of this luminaire that reaches the required illuminance on the ceiling of the room")).clicked();
    if let Some((_, text)) = st.field.done.as_ref().filter(|d| d.0 == id) {
        ui.label(RichText::new(text).weak());
    }
    pressed
}

fn luminaire_form(ui: &mut egui::Ui, v: &mut Placing, lum: &lighting::Luminaire, height: f32) {
    egui::Grid::new("lighting_luminaire").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
        row(ui, tr("Part"), lum.part.clone());
        if lum.suspension.is_some() {
            ui.label(tr("Place"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut v.at[0]).speed(10.0).max_decimals(0).update_while_editing(false).prefix("x ").suffix(" mm"));
                ui.add(egui::DragValue::new(&mut v.at[1]).speed(10.0).max_decimals(0).update_while_editing(false).prefix("z ").suffix(" mm"));
            })
            .response
            .on_hover_text(tr("Its middle in the floor plan of the room"));
            ui.end_row();
            ui.label(tr("Below the ceiling"));
            field(ui, &mut v.suspension, 0.0..=height.max(0.0), 10.0, 0, " mm").on_hover_text(tr("How far it hangs below the ceiling"));
            ui.end_row();
            ui.label(tr("Turn"));
            let quarter = |turn: f32| ((turn / 90.0).round() as i32).rem_euclid(4);
            egui::ComboBox::from_id_salt("lighting_turn").selected_text(format!("{}°", quarter(v.turn) * 90)).show_ui(ui, |ui| {
                for k in 0..4 {
                    if ui.selectable_label(quarter(v.turn) == k, format!("{}°", k * 90)).clicked() {
                        v.turn = (k * 90) as f32;
                    }
                }
            })
            .response
            .on_hover_text(tr("The plane C0 of its light distribution turns with it"));
            ui.end_row();
        } else {
            row(ui, tr("Place"), tr("On a wall: it is moved in the layout space").to_string());
        }
        row(ui, tr("Height above the floor"), format!("{:.0} mm", lum.height));
        let light = match lum.source {
            Source::File => tr("The light distribution of its part"),
            Source::Flux => tr("Estimated from the luminous flux of its part"),
            Source::Unknown => tr("None: it stays dark"),
        };
        row(ui, tr("Light distribution"), light.to_string());
        if lum.flux > 0.0 {
            row(ui, tr("Luminous flux"), format!("{:.0} lm", lum.flux));
        }
        if lum.power > 0.0 {
            row(ui, tr("Power"), format!("{:.0} W", lum.power));
        }
    });
}

fn luminaire_data(session: &mut Session, plugins: &Plugins, st: &mut LightingPanes, ui: &mut egui::Ui, room: u64, item: u64) -> Option<String> {
    let prj: &Project = &session.prj;
    let ri = room_index(prj, room)?;
    let lum = lighting::luminaires(prj, ri).into_iter().find(|l| l.item == item)?;
    let now = Placing { at: lum.at, suspension: lum.suspension.unwrap_or(0.0), turn: lum.turn };
    let mut v = match &st.edit {
        Some(Edit::Luminaire(i, v)) if *i == item => *v,
        _ => now,
    };
    ui.heading(lum.name());
    ui.label(RichText::new(&prj.layout.enclosures[ri].name).weak());
    luminaire_form(ui, &mut v, &lum, prj.layout.enclosures[ri].height);
    st.edit = (v != now).then_some(Edit::Luminaire(item, v));
    if v == now || ui.ctx().egui_is_using_pointer() {
        return None;
    }
    st.edit = None;
    let mut args = Map::new();
    args.insert("item".into(), json!(item));
    if v.at != now.at {
        args.insert("x".into(), number(v.at[0]));
        args.insert("z".into(), number(v.at[1]));
    }
    if v.suspension != now.suspension {
        args.insert("suspension".into(), number(v.suspension));
    }
    if v.turn != now.turn {
        args.insert("turn".into(), number(v.turn));
    }
    run(session, plugins, "set_luminaire", Value::Object(args)).err()
}

/// What the table says of a room in its last column, and in which colour.
fn state(l: &RoomLighting, shown: Option<&Shown>) -> (&'static str, Option<egui::Color32>) {
    match (shown, lighting::target(l)) {
        (None, _) => (tr("Calculating …"), None),
        (Some(s), _) if !s.current => (tr("Calculating …"), None),
        (Some(s), _) if s.result.lights == 0 => (tr("No light"), Some(crate::style::warning())),
        (Some(_), None) => (tr("Nothing required"), None),
        (Some(s), Some(t)) if s.result.meets(&t) => (tr("Reached"), Some(crate::style::ok())),
        (Some(_), Some(_)) => (tr("Not reached"), Some(crate::style::error())),
    }
}

/// The rooms with the values asked for and reached. A click on a room shows it in the
/// lighting view: `true` when one was chosen.
pub fn lighting_results_pane(session: &mut Session, st: &mut LightingPanes, ui: &mut egui::Ui) -> bool {
    st.refresh(session, ui.ctx());
    let prj: &Project = &session.prj;
    st.view.settle(prj);
    let rooms = panel::rooms(&prj.layout);
    if rooms.is_empty() {
        ui.label(tr("No rooms: draw the rooms in the layout space and place luminaires on their ceilings"));
        return false;
    }
    let mut chosen = None;
    egui::ScrollArea::both().id_salt("lighting_results").auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("lighting_results").striped(true).num_columns(9).spacing([14.0, 4.0]).show(ui, |ui| {
            for title in [tr("Room"), tr("Use"), tr("Required"), tr("Average"), tr("Smallest"), tr("Uniformity"), tr("Luminaires"), tr("Power"), tr("Result")] {
                ui.label(RichText::new(title).strong());
            }
            ui.end_row();
            for ri in rooms {
                let e = &prj.layout.enclosures[ri];
                let shown = st.results.get(e.id);
                let target = lighting::target(&e.lighting);
                if ui.selectable_label(st.view.picked == Some(Picked::Room(e.id)), &e.name).on_hover_text(tr("Shows the room in the lighting view")).clicked() {
                    chosen = Some(ri);
                }
                ui.label(lighting::use_of(&e.lighting.usage).map_or("", |u| tr(u.name)));
                ui.label(target.map_or(String::new(), |t| if t.uniformity > 0.0 { tr_fmt!("{} lx, uniformity {}", t.lux, t.uniformity) } else { tr_fmt!("{} lx", t.lux) }));
                match shown.as_ref().map(|s| &s.result) {
                    Some(c) => {
                        ui.label(tr_fmt!("{} lx", format!("{:.0}", c.average)));
                        ui.label(tr_fmt!("{} lx", format!("{:.0}", c.minimum)));
                        ui.label(format!("{:.2}", c.uniformity));
                        ui.label(if c.dark > 0 { format!("{} + {}", c.lights, c.dark) } else { c.lights.to_string() }).on_hover_text(tr("Luminaires that shine, and those that stay dark for lack of data"));
                        ui.label(format!("{:.1} W/m²", c.power_density()));
                    }
                    None => (0..5).for_each(|_| {
                        ui.label("");
                    }),
                }
                let (text, colour) = state(&e.lighting, shown.as_ref());
                ui.label(RichText::new(text).color(colour.unwrap_or(ui.visuals().text_color())));
                ui.end_row();
            }
        });
    });
    if let Some(ri) = chosen {
        st.view.show_room(prj, ri);
    }
    chosen.is_some()
}

#[cfg(test)]
mod tests;
