//! Level 19: the lighting of an office floor. Three rooms on the ground level of an
//! office building – the open-plan office +OF1, the corridor +CO1 and the meeting room
//! +MR1 – say what they are used for, and each has the field of luminaires *Arrange*
//! gives it: LED panels of the project with a light distribution of their own in the
//! offices, generic downlights in the corridor. The office is furnished with two blocks
//! of desks and a shelf, the meeting room with its table; every desk and the table is a
//! task area, and at every desk sits an observer who looks across it. The calculation
//! finds what the uses ask for, in the rooms and on the task areas, and the glare of the
//! luminaires stays below its limit – at the observers of the office and at the assumed
//! seats of the other rooms; the report *Lighting of the rooms* lists it and the installation plan of the
//! level shows the luminaires.

use super::*;
use crate::lighting::{arrange, furniture, glare};
use crate::model::panel::{Opening, SitePlace};
use crate::panel::{self, buildings as bld, EnclosureExt, Face};
use crate::parts::photometry::{LuminousArea, Photometry};

/// The LED panel of the offices (a project part with its light distribution).
pub(super) const PANEL: &str = "PRJ.PANEL-LED-600";
/// The downlight of the corridor.
pub(super) const DOWNLIGHT: &str = "GEN.LAMP-DOWNLIGHT-LED";
/// Luminous flux, lm, and power, W, of the panel.
pub(super) const PANEL_FLUX: f32 = 3600.0;
const PANEL_POWER: f32 = 30.0;
/// How tight the beam of the panel is: its intensity falls with the cosine of the angle
/// to this power (1: a matt cover; 2: a cover of prisms that keeps the light off the eyes).
pub(super) const PANEL_BEAM: f32 = 2.0;
/// How far in front of the middle of a desk its observer sits, mm.
pub(super) const SEAT: f32 = 700.0;

/// A room of the example.
pub(super) struct Room {
    pub name: &'static str,
    pub description: &'static str,
    /// What it is used for: a key of the uses of the lighting calculation.
    pub usage: &'static str,
    /// Width and depth, mm.
    pub size: (f32, f32),
    /// The part of its luminaires and their field: columns and rows.
    pub luminaire: &'static str,
    pub field: (usize, usize),
}

pub(super) const ROOMS: [Room; 3] = [
    Room { name: "+OF1", description: "Open-plan office", usage: "office", size: (9000.0, 6000.0), luminaire: PANEL, field: (4, 3) },
    Room { name: "+CO1", description: "Corridor", usage: "corridor", size: (9000.0, 1800.0), luminaire: DOWNLIGHT, field: (4, 1) },
    Room { name: "+MR1", description: "Meeting room", usage: "meeting", size: (5000.0, 4000.0), luminaire: PANEL, field: (2, 2) },
];

/// The desks of the open-plan office, two blocks of two back to back: their middles in
/// the floor plan of the room, mm.
pub(super) const DESKS: [[f32; 2]; 4] = [[3000.0, 2600.0], [3000.0, 3400.0], [6000.0, 2600.0], [6000.0, 3400.0]];

pub(super) fn project() -> Project {
    let mut prj = Project { pages: Vec::new(), ..Default::default() };
    prj.info = ProjectInfo {
        name: "Office lighting".into(),
        description: "Lighting of an office floor\nwith fields of luminaires and their report".into(),
        company: "OpenECraft".into(),
        creator: "OpenECraft".into(),
        date: "2026-12-10".into(),
        revision: "A".into(),
        ..Default::default()
    };
    add_page(&mut prj, "1", "Cover sheet", PageKind::Cover);

    // The panel: the generic ceiling light as a square of 600 mm with more light and a
    // cover of prisms against glare, its light distribution in the part.
    let mut part = crate::parts::catalog().iter().find(|p| p.number == "GEN.LAMP-CEILING-LED").cloned().expect("office lighting");
    part.number = PANEL.into();
    part.order_number = "PANEL-LED-600".into();
    part.type_number = part.order_number.clone();
    part.description = "LED panel 30 W, 3600 lm, 4000 K, IP20, 600 x 600 mm, surface-mounted, low glare".into();
    (part.width, part.height, part.depth) = (600.0, 600.0, 40.0);
    part.power = format!("{PANEL_POWER:.0} W");
    part.price = 79.0;
    part.tech_data = format!("Ceiling mounting: yes\nLuminous flux: {PANEL_FLUX:.0} lm");
    let mut light = Photometry::beam(PANEL_FLUX, PANEL_BEAM);
    light.name = "LED panel 30 W".into();
    light.power = PANEL_POWER;
    light.luminous = LuminousArea { c0: 600.0, c90: 600.0, heights: [0.0; 4], round: false };
    part.photometry = Some(light.into());
    prj.parts.push(part);

    // The office building with one level; the rooms behind each other, wall to wall:
    // the office at the rear, the corridor along it, the meeting room in front.
    let b = bld::add_building(&mut prj, "+B1").expect("office lighting");
    prj.layout.buildings[b].description = "Office building".into();
    let level = prj.layout.buildings[b].levels[0].id;
    let mut z = 0.0;
    for room in ROOMS {
        prj.structures.define(crate::structure::Aspect::Location, room.name, room.description);
        let ri = bld::add_room(&mut prj, room.name, Some(level)).expect("office lighting");
        let e = &mut prj.layout.enclosures[ri];
        (e.width, e.depth) = room.size;
        e.site = Some(SitePlace { x: 0.0, z, angle: 0.0 });
        e.lighting.usage = room.usage.into();
        z += room.size.1 + 2.0 * e.wall();
        let places = arrange::places(&prj.layout.enclosures[ri], room.field.0, room.field.1);
        arrange::put(&mut prj, ri, room.luminaire, &places).expect("office lighting");
    }
    // Walls: 0 rear, 1 right, 2 front, 3 left. Windows in the outer walls of the
    // offices, their doors to the corridor, the entrance at the corridor's end.
    let room = |prj: &Project, name: &str| prj.layout.enclosures.iter().position(|e| e.name == name).expect("office lighting");
    let (office, corridor, meeting) = (room(&prj, "+OF1"), room(&prj, "+CO1"), room(&prj, "+MR1"));
    for x in [1500.0, 4500.0, 7500.0] {
        panel::add_opening(&mut prj, office, Opening::Window, Face::Wall(0), Some(x), None, None).expect("office lighting");
    }
    panel::add_opening(&mut prj, office, Opening::Door, Face::Wall(2), Some(1500.0), None, None).expect("office lighting");
    panel::add_opening(&mut prj, corridor, Opening::Door, Face::Wall(1), None, None, None).expect("office lighting");
    panel::add_opening(&mut prj, meeting, Opening::Door, Face::Wall(0), Some(1500.0), None, None).expect("office lighting");
    panel::add_opening(&mut prj, meeting, Opening::Window, Face::Wall(2), Some(2500.0), None, None).expect("office lighting");

    // The furniture: the desks of the office and a shelf at its right wall, the table of
    // the meeting room. Every desk and the table is a task area.
    for (i, at) in DESKS.iter().enumerate() {
        let desk = furniture::add_obstruction(&mut prj, office, "desk", Some(*at)).expect("office lighting");
        furniture::set_obstruction(&mut prj, office, desk, |o| o.name = format!("Desk {}", i + 1)).expect("office lighting");
        furniture::add_task_area(&mut prj, office, None, Some(desk)).expect("office lighting");
        // Who works at it looks across it at the desk it stands back to back with.
        let behind = i % 2 == 0;
        let seat = glare::add_observer(&mut prj, office, Some([at[0], at[1] + if behind { -SEAT } else { SEAT }])).expect("office lighting");
        glare::set_observer(&mut prj, office, seat, |o| o.angle = if behind { 90.0 } else { 270.0 }).expect("office lighting");
    }
    let shelf = furniture::add_obstruction(&mut prj, office, "shelf", Some([8750.0, 3000.0])).expect("office lighting");
    furniture::set_obstruction(&mut prj, office, shelf, |o| {
        o.name = "Shelf".into();
        o.angle = 90.0;
    })
    .expect("office lighting");
    let table = furniture::add_obstruction(&mut prj, meeting, "desk", Some([2500.0, 2000.0])).expect("office lighting");
    furniture::set_obstruction(&mut prj, meeting, table, |o| {
        o.name = "Table".into();
        (o.width, o.depth) = (2400.0, 1200.0);
    })
    .expect("office lighting");
    furniture::add_task_area(&mut prj, meeting, None, Some(table)).expect("office lighting");

    let plan = crate::ops::add_page(&mut prj, PageKind::InstallationPlan(level), 1);
    prj.pages[plan].name = "2".into();
    prj.pages[plan].description = "Installation plan, ground level".into();
    add_page(&mut prj, "3", "Lighting of the rooms", PageKind::Report(ReportKind::Lighting.into()));
    prj
}
