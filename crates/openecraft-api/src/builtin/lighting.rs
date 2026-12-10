//! Lighting commands: what the lighting calculation knows of the rooms – their use, the
//! light that use asks for, working plane and reflectances – and of their luminaires
//! with their light distributions, and a check of these inputs
//! ([`openecraft_core::lighting`]).

use super::rooms::room_index;
use super::{add_ctx_commands, info, CtxSpec};
use crate::builtin::common::{int_in, num_in, NO_LIMIT, NO_MAX};
use crate::params::{optional, param, Args, Kind};
use crate::{Ctx, Info, Plugin, Registry};
use openecraft_core::lighting::{self, RoomLighting};
use openecraft_core::model::Project;
use openecraft_core::panel;
use openecraft_core::report_queries::Area;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub struct Lighting;

/// What the check of the inputs reads.
const READS: &[Area] = &[Area::Layout, Area::Parts];

impl Plugin for Lighting {
    fn info(&self) -> Info {
        info("lighting", tr_const!("Lighting"), tr_const!("Lighting of rooms: their use and the light it asks for, working plane and reflectances, the luminaires with their light distributions"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.check("lighting", tr_const!("Lighting: rooms and luminaires"), |prj, _| Ok(lighting::problems(prj))).check_reads(READS, |rd| Ok(lighting::problems(&rd.view(READS))));
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

const ROOM: &str = tr_const!("Room (location, e.g. +ROOM1)");

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_lighting",
        help: tr_const!("Lists what the lighting calculation knows of the rooms: use, required illuminance (lx), uniformity, working plane, reflectances, and the luminaires with their place in the floor plan of the room (x, z in mm), height above the floor, luminous flux (lm), power (W) and where their light distribution comes from (file, flux: only the luminous flux is known, none)"),
        params: &[optional("room", Kind::Str, tr_const!("Room (location, e.g. +ROOM1); without: every room"))],
        run: |ctx, a| list_lighting(ctx.project(), a),
    },
    CtxSpec {
        name: "list_lighting_uses",
        help: tr_const!("Lists the uses a room can have for the lighting calculation, with the illuminance (lx), the uniformity and the limit of the glare rating (UGR) each asks for"),
        params: &[],
        run: |_, _| Ok(uses_json()),
    },
    CtxSpec {
        name: "set_room_lighting",
        help: tr_const!("Sets what the lighting calculation knows of a room: its use or a required illuminance, the working plane, the reflectances of ceiling, walls and floor and the maintenance factor"),
        params: &[
            param("room", Kind::Str, ROOM),
            optional("use", Kind::Str, tr_const!("Use of the room: a key of list_lighting_uses (office, corridor, living, …); empty: none")),
            optional("required", Kind::Num, tr_const!("Required illuminance on the working plane in lx; 0: that of the use")),
            optional("uniformity", Kind::Num, tr_const!("Required uniformity (smallest over average illuminance), 0 to 1; 0: that of the use")),
            optional("plane", Kind::Num, tr_const!("Height of the working plane above the floor in mm (default 750)")),
            optional("wall_zone", Kind::Num, tr_const!("Strip along the walls that is no part of the working plane, in mm (default 500)")),
            optional("ceiling", Kind::Num, tr_const!("Reflectance of the ceiling, 0 to 1 (default 0.7)")),
            optional("walls", Kind::Num, tr_const!("Reflectance of the walls, 0 to 1 (default 0.5)")),
            optional("floor", Kind::Num, tr_const!("Reflectance of the floor, 0 to 1 (default 0.2)")),
            optional("maintenance", Kind::Num, tr_const!("Maintenance factor: the share of the light that is left with aged lamps and dirty surfaces, above 0 up to 1 (default 0.8)")),
            optional("grid", Kind::Num, tr_const!("Distance of the points of the calculation in mm; 0: by the size of the room")),
            optional("reset", Kind::Bool, tr_const!("Back to the defaults first: no use, no required values")),
        ],
        run: set_room_lighting,
    },
    CtxSpec {
        name: "set_luminaire",
        help: tr_const!("Hangs a luminaire on the ceiling of a room below it or turns it: the plane C0 of its light distribution turns with it"),
        params: &[
            param("item", Kind::Int, tr_const!("Luminaire: its item as list_lighting shows it")),
            optional("suspension", Kind::Num, tr_const!("How far it hangs below the ceiling in mm (0: on the ceiling)")),
            optional("turn", Kind::Num, tr_const!("Turn about the vertical in degrees: 0, 90, 180 or 270")),
        ],
        run: set_luminaire,
    },
    CtxSpec {
        name: "set_part_photometry",
        help: tr_const!("Gives a part of the project the light distribution of its manufacturer from the text of an EULUMDAT (.ldt) or IES (.ies) file, or takes it away; the lighting calculation uses it for every luminaire with this part"),
        params: &[
            param("part", Kind::Str, tr_const!("Part number of the luminaire")),
            optional("name", Kind::Str, tr_const!("Name of the file with its extension (.ldt or .ies)")),
            optional("content", Kind::Str, tr_const!("Text of the file")),
            optional("remove", Kind::Bool, tr_const!("Take the light distribution away")),
        ],
        run: set_part_photometry,
    },
];

fn uses_json() -> Value {
    Value::Array(lighting::USES.iter().map(|u| json!({ "use": u.key, "name": tr(u.name), "required": u.lux, "uniformity": u.uniformity, "ugr_limit": (u.ugr > 0.0).then_some(u.ugr) })).collect())
}

fn room_json(prj: &Project, ri: usize) -> Value {
    let e = &prj.layout.enclosures[ri];
    let l = &e.lighting;
    let target = lighting::target(l);
    let lights = lighting::luminaires(prj, ri);
    let list: Vec<Value> = lights
        .iter()
        .map(|x| json!({ "item": x.item, "device": x.tag, "part": x.part, "x": x.at[0], "z": x.at[1], "height": x.height, "suspension": x.suspension, "turn": x.turn, "flux": x.flux.round(), "power": x.power, "light": x.source.key() }))
        .collect();
    json!({
        "room": e.name,
        "area": (panel::plot::area(&panel::outline(e)) * 100.0).round() / 100.0,
        "height": e.height,
        "use": l.usage,
        "use_name": lighting::use_of(&l.usage).map(|u| tr(u.name)),
        "required": target.map(|t| t.lux),
        "uniformity": target.map(|t| t.uniformity).filter(|u| *u > 0.0),
        "ugr_limit": target.map(|t| t.ugr).filter(|u| *u > 0.0),
        "plane": l.plane,
        "wall_zone": l.wall_zone,
        "reflectances": { "ceiling": l.ceiling, "walls": l.walls, "floor": l.floor },
        "maintenance": l.maintenance,
        "grid": l.grid,
        "luminaires": list,
        "flux": lights.iter().map(|x| x.flux).sum::<f32>().round(),
        "power": lights.iter().map(|x| x.power).sum::<f32>(),
    })
}

fn list_lighting(prj: &Project, a: &Args) -> Result<Value, String> {
    let rooms = match a.str("room").filter(|r| !r.trim().is_empty()) {
        Some(name) => vec![room_index(prj, name)?],
        None => panel::rooms(&prj.layout),
    };
    Ok(Value::Array(rooms.into_iter().map(|ri| room_json(prj, ri)).collect()))
}

fn set_room_lighting(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ri = room_index(prj, a.req("room"))?;
        let mut l = if a.flag("reset") { RoomLighting::default() } else { prj.layout.enclosures[ri].lighting.clone() };
        if let Some(key) = a.str("use") {
            // The key as the table writes it; an unknown one is refused below.
            l.usage = lighting::use_of(key).map_or_else(|| key.trim().to_string(), |u| u.key.to_string());
        }
        for (name, max, value) in [
            ("required", NO_MAX, &mut l.required),
            ("uniformity", 1.0, &mut l.uniformity),
            ("plane", NO_MAX, &mut l.plane),
            ("wall_zone", NO_MAX, &mut l.wall_zone),
            ("ceiling", 1.0, &mut l.ceiling),
            ("walls", 1.0, &mut l.walls),
            ("floor", 1.0, &mut l.floor),
            ("maintenance", 1.0, &mut l.maintenance),
            ("grid", NO_MAX, &mut l.grid),
        ] {
            if let Some(v) = num_in(a, name, 0.0, max)? {
                *value = v;
            }
        }
        lighting::check_room(&prj.layout.enclosures[ri], &l)?;
        prj.layout.enclosures[ri].lighting = l;
        Ok(room_json(prj, ri))
    })
}

fn set_luminaire(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let item = int_in(a, "item", 1, NO_LIMIT)?.unwrap_or(0) as u64;
        let ri = lighting::room_of_luminaire(prj, item).ok_or_else(|| tr_fmt!("No luminaire is item {}", item))?;
        if let Some(drop) = num_in(a, "suspension", 0.0, NO_MAX)? {
            lighting::set_suspension(prj, ri, item, drop)?;
        }
        if let Some(degrees) = a.num("turn") {
            lighting::set_turn(prj, ri, item, degrees)?;
        }
        Ok(room_json(prj, ri))
    })
}

fn set_part_photometry(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let number = a.req("part");
        let light = if a.flag("remove") {
            None
        } else {
            let (Some(name), Some(content)) = (a.str("name"), a.str("content")) else {
                return Err(tr("Give the name and the text of the file, or remove").to_string());
            };
            Some(openecraft_core::parts::parse_photometry(name, content.as_bytes())?)
        };
        lighting::set_part_light(prj, number, light)?;
        Ok(part_json(prj, number))
    })
}

/// The light of part `number` of the project, as the commands answer.
pub fn part_json(prj: &Project, number: &str) -> Value {
    let Some(part) = prj.parts.iter().find(|p| p.number == number) else { return Value::Null };
    let (light, source) = lighting::light_of(part);
    let file = part.photometry.as_ref().map(|p| json!({ "name": p.name, "planes": p.c.len(), "angles": p.gamma.len(), "peak": p.max_intensity().round(), "power": p.power }));
    json!({ "part": part.number, "light": source.key(), "flux": light.map(|l| l.flux().round()), "photometry": file })
}

#[cfg(test)]
mod tests;
