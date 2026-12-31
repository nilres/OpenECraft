//! Structure commands (IEC 81346): structure management with the defined identifiers,
//! project-wide renaming, templates, work areas, structure boxes, document kinds and
//! type designations; the built-in letter code schemes of device tags.

use crate::builtin::common::{editable, page_index, xy, PAGE};
use crate::params::{optional, param, Args, Kind, Param};
use crate::{Ctx, Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::geom::{p, P};
use openecraft_core::engine::TypedOp;
use openecraft_core::model::Project;
use openecraft_core::page_tree::{self, Level};
use openecraft_core::structure::{self, notation, Aspect, BoxCorner, BoxLine, Dt, PageNumbers, StructureBox, WorkArea};
use openecraft_core::structure::schemes::{DeviceKind, Naming};
use openecraft_core::{device_schemes, letter_codes, page_rename, structure_boxes, structure_edit, structure_file};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub struct Structure;

impl Plugin for Structure {
    fn info(&self) -> Info {
        info("structure", tr_const!("Structure"), tr_const!("Structure identifiers, aspects, work areas and letter codes"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        for s in letter_codes::builtin() {
            reg.letter_scheme(s);
        }
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_structure",
        help: tr_const!("Lists the structure management: aspects of the pages, defined and used identifiers, work areas"),
        params: &[],
        run: |c, a| list_structure(c.project(), a),
    },
    CtxSpec {
        name: "list_structure_boxes",
        help: tr_const!("Lists the structure boxes of a page (or of all pages) with the devices whose main function lies in them"),
        params: &[optional("page", Kind::Str, tr_const!("Page name; empty = all pages"))],
        run: |c, a| list_structure_boxes(c.project(), a),
    },
    CtxSpec {
        name: "list_type_designations",
        help: tr_const!("Lists the devices by their type (%, the type aspect of IEC 81346-1): the type set for them (property device.type_designation), else the type number of their part"),
        params: &[],
        run: |c, a| list_type_designations(c.project(), a),
    },
    CtxSpec {
        name: "list_letter_classes",
        help: tr_const!("Lists the devices with their letter-code class (set for the device in device.letter_class, from its symbol or from the product group of its part) and whether their letters fit the project's scheme"),
        params: &[],
        run: |c, a| list_letter_classes(c.project(), a),
    },
    CtxSpec {
        name: "list_letter_codes",
        help: tr_const!("Lists the letter-code classes with the letters of their symbols and their code in the project's scheme"),
        params: &[],
        run: |c, a| list_letter_codes(c.project(), a),
    },
    CtxSpec {
        name: "set_letter_code",
        help: tr_const!("Sets the code new devices of a letter-code class get (e.g. relay KF, contactor QA); the scheme becomes the project's own, starting with the codes of the one chosen before, and a project template passes it on"),
        params: &[
            param("class", Kind::Str, tr_const!("Letter-code class (list_letter_codes), e.g. relay")),
            optional("code", Kind::Str, tr_const!("Letters A to Z, further accepted codes after | (QA|FC); empty: the letters of the symbols")),
            optional("convert", Kind::Bool, tr_const!("Rename the devices whose letters do not fit the scheme")),
        ],
        run: set_letter_code,
    },
    CtxSpec {
        name: "define_structure",
        help: tr_const!("Defines a structure identifier or a code of a page aspect (document kind) or changes its description"),
        params: &[
            ASPECT,
            param("id", Kind::Str, tr_const!("Identifier, e.g. A1 or CAB1")),
            optional("description", Kind::Str, tr_const!("Description")),
            optional("before", Kind::Str, tr_const!("Code of a page aspect: put it before this code (the order of the codes is the order of the pages); default: at the end")),
            optional("scheme", Kind::Str, tr_const!("Code of a page aspect: name of the classification, e.g. IEC 61355-1 (DCC)")),
        ],
        run: define_structure,
    },
    CtxSpec {
        name: "remove_structure",
        help: tr_const!("Removes the definition of a structure identifier (pages and devices keep it)"),
        params: &[ASPECT, param("id", Kind::Str, tr_const!("Identifier"))],
        run: remove_structure,
    },
    CtxSpec {
        name: "rename_structure",
        help: tr_const!("Renames a structure identifier in the whole project: pages, devices, cables, definition and work areas"),
        params: &[
            ASPECT,
            param("id", Kind::Str, tr_const!("Identifier")),
            param("new_id", Kind::Str, tr_const!("New identifier")),
            optional("merge", Kind::Bool, tr_const!("Allow renaming onto an identifier in use: both become one")),
            optional("levels_below", Kind::Bool, tr_const!("Rename the levels below it too (A1.1 with A1), the default; false: they stay")),
        ],
        run: rename_structure,
    },
    CtxSpec {
        name: "rename_page_structure",
        help: tr_const!("Gives some pages another structure identifier, with the functions on them: a device with functions on other pages too is separated. rename_structure renames in the whole project"),
        params: &[
            ASPECT,
            param("id", Kind::Str, tr_const!("Identifier")),
            param("new_id", Kind::Str, tr_const!("New identifier")),
            param("pages", Kind::Str, tr_const!("The pages (names separated by commas); those with another identifier stay as they are")),
            optional("whole_devices", Kind::Bool, tr_const!("Devices and cables that also lie on other pages go along as a whole; default: functions on other pages keep their tag, such a cable stays")),
            optional("merge", Kind::Bool, tr_const!("Allow device tags that exist already: the devices become one")),
            optional("dry_run", Kind::Bool, tr_const!("Only list what would change")),
        ],
        run: rename_page_structure,
    },
    CtxSpec {
        name: "replace_in_structure",
        help: tr_const!("Replaces a text in the structure identifiers and their descriptions, in the whole project"),
        params: &[
            ASPECT_OR_ALL,
            param("find", Kind::Str, tr_const!("Text to find; of an identifier only the text of its own level is searched")),
            param("replace", Kind::Str, tr_const!("New text; empty: the text found is removed")),
            optional("match_case", Kind::Bool, tr_const!("Tell upper and lower case apart")),
            optional("in", Kind::Str, tr_const!("designations, descriptions or both (default)")),
            optional("merge", Kind::Bool, tr_const!("Allow renaming onto an identifier in use: both become one")),
            optional("dry_run", Kind::Bool, tr_const!("Only list what would change")),
        ],
        run: replace_in_structure,
    },
    CtxSpec {
        name: "upper_case_structure",
        help: tr_const!("Turns the structure identifiers into upper case, in the whole project"),
        params: &[
            ASPECT_OR_ALL,
            optional("merge", Kind::Bool, tr_const!("Allow renaming onto an identifier in use: both become one")),
            optional("dry_run", Kind::Bool, tr_const!("Only list what would change")),
        ],
        run: upper_case_structure,
    },
    CtxSpec {
        name: "paste_structure",
        help: tr_const!("Defines structure identifiers from rows copied from a spreadsheet: identifier, tab, description"),
        params: &[
            param("aspect", Kind::Str, tr_const!("assignment (==), function (=), installation (++), location (+), other (#) or product (-)")),
            param("rows", Kind::Str, tr_const!("The rows, one identifier per line; without a second column a known description stays")),
        ],
        run: paste_structure,
    },
    CtxSpec {
        name: "move_structure",
        help: tr_const!("Moves a structure identifier among the identifiers of its level, or a code of a page aspect among the codes; nothing is renumbered"),
        params: &[
            ASPECT,
            param("id", Kind::Str, tr_const!("Identifier")),
            optional("before", Kind::Str, tr_const!("Identifier or code of the same level to put it before; empty: at the end")),
        ],
        run: move_structure,
    },
    CtxSpec {
        name: "tidy_structure",
        help: tr_const!("Defines all identifiers in use and / or removes the definitions nobody uses"),
        params: &[
            optional("define_used", Kind::Bool, tr_const!("Define the identifiers in use (default: true)")),
            optional("remove_unused", Kind::Bool, tr_const!("Remove unused definitions (default: false)")),
        ],
        run: tidy_structure,
    },
    CtxSpec {
        name: "set_structure_aspects",
        help: tr_const!("Sets the aspects the pages use and which of them only describe a page. Refused when two pages would then have one full name"),
        params: &[param("aspects", Kind::Str, tr_const!("Aspects separated by commas, e.g. function,location,document (document: the document kind & of the page designation; leaving it out removes its codes)")),
            optional("describing", Kind::Str, tr_const!("Those of the aspects that only describe a page, separated by commas: they stay on the page and its devices inherit them, but its full name leaves them out (empty: all aspects name the page)")),
        ],
        run: set_aspects,
    },
    CtxSpec {
        name: "set_device_scheme",
        help: tr_const!("Sets which structure aspects identify the devices of a kind: the others leave their tags, one that identifies again comes from the place of the device. Refused when two devices would then have one tag"),
        params: &[
            param("kind", Kind::Str, tr_const!("general, terminal_strip, cable or device_box")),
            optional("describing", Kind::Str, tr_const!("Aspects that only describe these devices, separated by commas (function,location): a device has that of its place. Empty: none; left out: as they are")),
            optional("unavailable", Kind::Str, tr_const!("Aspects these devices do not have, separated by commas. Empty: none; left out: as they are")),
        ],
        run: set_device_scheme,
    },
    CtxSpec {
        name: "structure_notation",
        help: tr_const!("Lists the prefix and the level separator of every aspect (the default where the project sets none)"),
        params: &[],
        run: |c, _| Ok(notation_json(c.project())),
    },
    CtxSpec {
        name: "set_structure_notation",
        help: tr_const!("Sets the prefix and / or the level separator of an aspect; a notation under which a tag would read two ways is refused. Tags stay stored in the default notation"),
        params: &[
            param("aspect", Kind::Str, tr_const!("assignment (==), function (=), installation (++), location (+), other (#) or product (-)")),
            optional("prefix", Kind::Str, tr_const!("Prefix, 1 to 4 signs; empty: the default")),
            optional("separator", Kind::Str, tr_const!("Separator of the levels, 1 or 2 signs; empty: the default (.)")),
        ],
        run: set_notation,
    },
    CtxSpec {
        name: "set_page_tree",
        help: tr_const!("Sets the levels of the page tree (navigator, PDF bookmarks, table of contents, sorting) and what page numbers count in"),
        params: &[
            optional("levels", Kind::Str, tr_const!("Aspects separated by commas, e.g. function,location,document; empty: one level per page designation")),
            optional("numbers", Kind::Str, tr_const!("per_section (default: a number once per section) or per_designation (&EFS/1 and &EMA/1)")),
        ],
        run: set_page_tree,
    },
    CtxSpec {
        name: "set_work_area",
        help: tr_const!("Creates or changes a work area: only the pages and devices of its structure are shown"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the work area")),
            optional("assignment", Kind::Str, tr_const!("Functional assignment filter (==)")),
            optional("function", Kind::Str, tr_const!("Function filter (= A1, A*; empty = any)")),
            optional("installation", Kind::Str, tr_const!("Installation site filter (++)")),
            optional("location", Kind::Str, tr_const!("Location filter (+)")),
            optional("other", Kind::Str, tr_const!("Other aspect filter (#)")),
            optional("product", Kind::Str, tr_const!("Product filter (-)")),
        ],
        run: set_work_area,
    },
    CtxSpec {
        name: "delete_work_area",
        help: tr_const!("Deletes a work area"),
        params: &[param("name", Kind::Str, tr_const!("Name of the work area"))],
        run: delete_work_area,
    },
    CtxSpec {
        name: "add_structure_box",
        help: tr_const!("Draws a structure box: the devices whose main function lies in it take its identifiers instead of the page's"),
        params: &[
            PAGE,
            param("x1", Kind::Num, tr_const!("X of one corner in mm")),
            param("y1", Kind::Num, tr_const!("Y of one corner in mm (downwards)")),
            param("x2", Kind::Num, tr_const!("X of the opposite corner in mm")),
            param("y2", Kind::Num, tr_const!("Y of the opposite corner in mm")),
            BOX_ASSIGNMENT,
            BOX_FUNCTION,
            BOX_INSTALLATION,
            BOX_LOCATION,
            BOX_OTHER,
            BOX_PRODUCT,
            optional("description", Kind::Str, tr_const!("Description")),
            BOX_LABEL,
            BOX_LINE,
        ],
        run: add_structure_box,
    },
    CtxSpec {
        name: "update_structure_box",
        help: tr_const!("Changes a structure box (only the given properties); the devices in it follow"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Id of the structure box")),
            optional("x1", Kind::Num, tr_const!("X of one corner in mm")),
            optional("y1", Kind::Num, tr_const!("Y of one corner in mm (downwards)")),
            optional("x2", Kind::Num, tr_const!("X of the opposite corner in mm")),
            optional("y2", Kind::Num, tr_const!("Y of the opposite corner in mm")),
            BOX_ASSIGNMENT,
            BOX_FUNCTION,
            BOX_INSTALLATION,
            BOX_LOCATION,
            BOX_OTHER,
            BOX_PRODUCT,
            optional("description", Kind::Str, tr_const!("Description")),
            BOX_LABEL,
            BOX_LINE,
        ],
        run: update_structure_box,
    },
];

const BOX_ASSIGNMENT: Param = optional("assignment", Kind::Str, tr_const!("Functional assignment (==) the box sets; empty = inherited"));
const BOX_FUNCTION: Param = optional("function", Kind::Str, tr_const!("Function (=) the box sets; empty = inherited"));
const BOX_INSTALLATION: Param = optional("installation", Kind::Str, tr_const!("Installation site (++) the box sets; empty = inherited"));
const BOX_LOCATION: Param = optional("location", Kind::Str, tr_const!("Location (+) the box sets; empty = inherited"));
const BOX_OTHER: Param = optional("other", Kind::Str, tr_const!("Other aspect (#) the box sets; empty = inherited"));
const BOX_PRODUCT: Param = optional("product", Kind::Str, tr_const!("Product (-) the box sets; empty = inherited"));
const BOX_LABEL: Param = optional("label", Kind::Str, tr_const!("Corner of the identifiers: top_left, top_right, bottom_left or bottom_right"));
const BOX_LINE: Param = optional("line", Kind::Str, tr_const!("Outline: dash_dot, dashed or solid"));

const ASPECT: super::Param = param("aspect", Kind::Str, tr_const!("assignment (==), function (=), installation (++), location (+), other (#), product (-) or document (&)"));
const ASPECT_OR_ALL: super::Param = optional("aspect", Kind::Str, tr_const!("Only this aspect: assignment (==), function (=), installation (++), location (+), other (#) or product (-); default: all of them"));

fn aspect(a: &Args) -> Result<Aspect, String> {
    let s = a.req("aspect");
    Aspect::from_key(s).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown aspect: {}", s)))
}

/// An aspect or a page aspect.
fn level(a: &Args) -> Result<Level, String> {
    let s = a.req("aspect");
    Level::from_key(s).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown aspect: {}", s)))
}

fn page_tree_json(prj: &Project) -> Value {
    let numbers = match prj.structures.page_numbers {
        PageNumbers::PerSection => "per_section",
        PageNumbers::PerDesignation => "per_designation",
    };
    json!({ "levels": page_tree::levels(&prj.structures).into_iter().map(Level::key).collect::<Vec<_>>(), "numbers": numbers })
}

fn work_area_json(w: &WorkArea) -> Value {
    json!({ "name": w.name, "filter": w.filter.structure() })
}

fn list_structure(prj: &Project, _: &Args) -> Result<Value, String> {
    let rows: Vec<Value> = structure::overview(prj)
        .into_iter()
        .map(|u| {
            json!({
                "aspect": u.aspect.key(),
                "id": u.id,
                "identifier": u.aspect.format(&u.id),
                "level": structure::levels(u.aspect, &u.id).len(),
                "description": u.description,
                "defined": u.defined,
                "pages": u.pages,
                "devices": u.devices,
            })
        })
        .collect();
    let codes: Vec<Value> = structure::code_overview(prj)
        .into_iter()
        .map(|u| json!({ "aspect": u.kind.key, "id": u.id, "identifier": u.kind.format(&u.id), "description": u.description, "defined": u.defined, "pages": u.pages }))
        .collect();
    let schemes: serde_json::Map<String, Value> = prj.structures.page_aspects.iter().filter(|p| !p.scheme.is_empty()).map(|p| (p.key.clone(), p.scheme.clone().into())).collect();
    let mut v = json!({
        "aspects": prj.structures.aspect_keys(),
        "describing": prj.structures.describing,
        "identifiers": rows,
        "work_areas": prj.structures.work_areas.iter().map(work_area_json).collect::<Vec<_>>(),
        "page_tree": page_tree_json(prj),
    });
    if let Some(s) = letter_codes::scheme(prj) {
        v["letter_codes"] = json!({ "name": s.name, "title": letter_codes::title(&s) });
    }
    if !prj.structures.device_schemes.is_empty() {
        v["device_schemes"] = device_schemes_json(prj);
    }
    if !codes.is_empty() || !schemes.is_empty() {
        v["codes"] = codes.into();
        v["schemes"] = schemes.into();
    }
    Ok(v)
}

fn list_type_designations(prj: &Project, _: &Args) -> Result<Value, String> {
    let tags: Vec<String> = structure::device_tags(prj).into_iter().collect();
    let groups: Vec<Value> = structure::type_groups(prj, &tags).into_iter().map(|(ty, tags)| json!({ "type": ty, "devices": tags })).collect();
    Ok(Value::Array(groups))
}

fn list_letter_classes(prj: &Project, _: &Args) -> Result<Value, String> {
    let scheme = letter_codes::scheme(prj);
    let devices: Vec<Value> = letter_codes::device_classes(prj)
        .into_iter()
        .map(|(tag, c)| {
            let letters = structure::letters_of(&Dt::parse(&tag).name).unwrap_or_default();
            let code = scheme.as_ref().and_then(|s| letter_codes::code(s, &c.class)).map(str::to_string);
            let fits = scheme.as_ref().and_then(|s| s.codes.get(&c.class)).map(|codes| letter_codes::fits(codes, &letters));
            json!({ "tag": tag, "class": c.class, "title": letter_codes::class_title_in(prj, &c.class), "from": c.source.key(), "letters": letters, "code": code, "fits": fits })
        })
        .collect();
    Ok(json!({ "scheme": scheme.map(|s| s.name), "devices": devices }))
}

fn letter_scheme_json(prj: &Project) -> Value {
    letter_codes::scheme(prj).map_or(Value::Null, |s| json!({ "name": s.name, "title": letter_codes::title(&s) }))
}

fn list_letter_codes(prj: &Project, _: &Args) -> Result<Value, String> {
    let rows: Vec<Value> = letter_codes::code_rows(prj).into_iter().map(|r| json!({ "class": r.class, "title": r.title, "symbols": r.symbols, "code": r.code })).collect();
    Ok(json!({ "scheme": letter_scheme_json(prj), "classes": rows }))
}

fn set_letter_code(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let class = a.req("class").trim();
        let code = letter_codes::set_code(prj, class, a.str("code"))?;
        let renamed = match letter_codes::scheme(prj).filter(|_| a.flag("convert")) {
            Some(s) => letter_codes::convert(prj, &s)?,
            None => Vec::new(),
        };
        let renamed: Vec<Value> = renamed.into_iter().map(|(from, to)| json!({ "from": from, "to": to })).collect();
        Ok(json!({ "class": class, "code": code, "scheme": letter_scheme_json(prj), "renamed": renamed, "not_fitting": letter_codes::problems(prj).len() }))
    })
}

fn define_structure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        if let Level::Page(kind) = level(a)? {
            let id = structure::check_code(kind, a.req("id"))?;
            if id.is_empty() {
                return Err(tr("The identifier must not be empty").into());
            }
            let before = a.str("before").map(|b| structure::existing_code(kind, b)).transpose()?;
            if let Some(b) = before.as_deref().filter(|b| prj.structures.code(kind.key, b).is_none()) {
                return Err(tr_fmt!("{} is not defined", kind.format(b)));
            }
            let description = a.str("description").map(String::from).unwrap_or_else(|| prj.structures.code_description(kind.key, &id).to_string());
            let known = prj.structures.code(kind.key, &id).is_some();
            prj.structures.define_code(kind.key, &id, &description, before.as_deref());
            if known && before.is_some() {
                prj.structures.move_code(kind.key, &id, before.as_deref());
            }
            if let Some(s) = a.str("scheme") {
                prj.structures.page_aspect_mut(kind.key).scheme = s.trim().to_string();
            }
            return Ok(json!({ "identifier": kind.format(&id), "description": description }));
        }
        let aspect = aspect(a)?;
        let id = structure::check_identifier_in(&prj.structures.notation, aspect, a.req("id"))?;
        if id.is_empty() {
            return Err(tr("The identifier must not be empty").into());
        }
        let description = a.str("description").map(String::from).or_else(|| prj.structures.entry(aspect, &id).map(|e| e.description.clone())).unwrap_or_default();
        prj.structures.define(aspect, &id, &description);
        Ok(json!({ "identifier": aspect.format(&id), "description": description }))
    })
}

fn remove_structure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        if let Level::Page(kind) = level(a)? {
            let id = structure::existing_code(kind, a.req("id"))?;
            if !prj.structures.remove_code(kind.key, &id) {
                return Err(tr_fmt!("{} is not defined", kind.format(&id)));
            }
            return Ok(json!({ "removed": kind.format(&id) }));
        }
        let aspect = aspect(a)?;
        let id = structure::clean_aspect(a.req("id"));
        if !prj.structures.remove(aspect, &id) {
            return Err(tr_fmt!("{} is not defined", aspect.format(&id)));
        }
        Ok(json!({ "removed": aspect.format(&id) }))
    })
}

fn move_structure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let before = a.str("before").filter(|b| !b.trim().is_empty());
        if let Level::Page(kind) = level(a)? {
            let id = structure::existing_code(kind, a.req("id"))?;
            let before = before.map(|b| structure::existing_code(kind, b)).transpose()?;
            if let Some(c) = std::iter::once(&id).chain(&before).find(|c| prj.structures.code(kind.key, c).is_none()) {
                return Err(tr_fmt!("{} is not defined", kind.format(c)));
            }
            if before.as_deref() != Some(id.as_str()) {
                prj.structures.move_code(kind.key, &id, before.as_deref());
            }
            return Ok(json!({ "moved": kind.format(&id), "before": before.map(|b| kind.format(&b)) }));
        }
        let aspect = aspect(a)?;
        let id = structure::existing_identifier(aspect, a.req("id"))?;
        let before = before.map(|b| structure::existing_identifier(aspect, b)).transpose()?;
        prj.structures.move_segment(aspect, &id, before.as_deref())?;
        Ok(json!({ "moved": aspect.format(&id), "before": before.map(|b| aspect.format(&b)) }))
    })
}

fn rename_structure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    match level(a)? {
        Level::Page(kind) => ctx.edit(|prj| {
            let (old, new) = (structure::existing_code(kind, a.req("id"))?, structure::check_code(kind, a.req("new_id"))?);
            let known = structure::code_overview(prj);
            let exists = |id: &str| known.iter().any(|u| u.kind == kind && u.id == id);
            if !old.is_empty() && !exists(&old) {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No identifier {} in the project", kind.format(&old))));
            }
            if new != old && exists(&new) && !a.flag("merge") {
                return Err(crate::coded(crate::ErrorKind::NameConflict, tr_fmt!("{} exists already: pass merge to make both one identifier", kind.format(&new))));
            }
            let n = structure::rename_code(prj, kind, &old, &new)?;
            Ok(json!({ "renamed": n, "identifier": kind.format(&new) }))
        }),
        Level::Aspect(aspect) => {
            let (old, new) = (structure::existing_identifier(aspect, a.req("id"))?, structure::check_identifier_in(&ctx.project().structures.notation, aspect, a.req("new_id"))?);
            let known = structure::overview(ctx.project());
            let exists = |id: &str| known.iter().any(|u| u.aspect == aspect && u.id == id);
            if !old.is_empty() && !exists(&old) {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No identifier {} in the project", aspect.format(&old))));
            }
            if new != old && exists(&new) && !a.flag("merge") {
                return Err(crate::coded(crate::ErrorKind::NameConflict, tr_fmt!("{} exists already: pass merge to make both one identifier", aspect.format(&new))));
            }
            let n = match a.value("levels_below").and_then(Value::as_bool) {
                Some(false) => ctx.edit(|prj| structure_edit::rename_alone(prj, aspect, &old, &new))?,
                _ => rename_levels(ctx, aspect, &old, &new)?,
            };
            Ok(json!({ "renamed": n, "identifier": aspect.format(&new) }))
        }
    }
}

fn rename_page_structure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let pages: BTreeSet<u64> = crate::builtin::devices::page_list(ctx.project(), a.str("pages"))?.into_iter().map(|i| ctx.project().pages[i].id).collect();
    let (dry, new) = (a.flag("dry_run"), a.req("new_id"));
    let names = |prj: &Project, ids: &BTreeSet<u64>| prj.pages.iter().filter(|p| ids.contains(&p.id)).map(|p| prj.page_full_name(p)).collect::<Vec<_>>();
    let level = level(a)?;
    let nothing = |id: &str| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("None of the pages has the identifier {}", level.format(id)));
    match level {
        Level::Page(kind) => {
            let old = structure::existing_code(kind, a.req("id"))?;
            let ids: BTreeSet<u64> = ctx.project().pages.iter().filter(|p| pages.contains(&p.id) && kind.of(p) == old).map(|p| p.id).collect();
            if ids.is_empty() {
                return Err(nothing(&old));
            }
            if dry {
                page_rename::rename_code(&mut ctx.project().clone(), &ids, kind, &old, new)?;
            } else {
                ctx.edit(|prj| page_rename::rename_code(prj, &ids, kind, &old, new))?;
            }
            Ok(json!({ "pages": names(ctx.project(), &ids), "changed": !dry }))
        }
        Level::Aspect(aspect) => {
            let rename = page_rename::PageRename { pages, aspect, old: structure::existing_identifier(aspect, a.req("id"))?, new: new.to_string(), whole: a.flag("whole_devices") };
            let plan = match dry {
                true => page_rename::plan(ctx.project(), &rename)?,
                false => ctx.edit(|prj| page_rename::apply(prj, &rename, a.flag("merge")))?,
            };
            if plan.pages.is_empty() && structure::clean_aspect(new) != rename.old {
                return Err(nothing(&rename.old));
            }
            let pairs = |list: &[(String, String)]| list.iter().map(|(from, to)| json!({ "from": from, "to": to })).collect::<Vec<_>>();
            let cables: Vec<(String, String)> = plan.cables.iter().map(|(_, from, to)| (from.clone(), to.clone())).collect();
            Ok(json!({
                "pages": names(ctx.project(), &plan.pages), "devices": pairs(&plan.devices), "separated": pairs(&plan.separated),
                "cables": pairs(&cables), "joined": plan.joins, "cables_kept": plan.kept, "changed": !dry,
            }))
        }
    }
}

/// [`structure::rename`] as typed ops: the structure part (the rows and the texts of every holder
/// of the level and the levels below it) is one [`TypedOp::RenameSegment`], the devices are the ops of
/// their own changes. A rename that joins an identifier that exists (`merge`) is no such op: it stays
/// the ordinary ops of what it changed, which undo exactly too.
fn rename_levels(ctx: &mut Ctx, aspect: Aspect, old: &str, new: &str) -> Result<usize, String> {
    let (old, new) = (structure::clean_aspect(old), structure::clean_aspect(new));
    if old == new && !old.is_empty() {
        return Ok(0);
    }
    let plan = structure::plan_rename(ctx.project(), aspect, &old, &new)?;
    // The rows of the levels exist before they are renamed, so that they keep their ids.
    if !ctx.project().structure_ids_current() {
        ctx.edit(|prj| {
            prj.sync_structure_ids();
            Ok(())
        })?;
    }
    let row = ctx.project().structures.segments.iter().find(|s| s.aspect == aspect && s.identifier == old).map(|s| s.id);
    if let Some(id) = row {
        if ctx.apply(TypedOp::RenameSegment { id, before: old.clone(), after: new.clone() }).is_ok() {
            ctx.edit(|prj| {
                openecraft_core::ops::rename_level_devices(prj, aspect, &|id| structure::renamed(aspect, id, &old, &new), &plan);
                Ok(())
            })?;
            return Ok(plan.count());
        }
    }
    ctx.edit(|prj| openecraft_core::ops::rename_level(prj, aspect, &old, &new))
}

/// The aspect to edit, none: all of them.
fn aspect_or_all(a: &Args) -> Result<Option<Aspect>, String> {
    a.str("aspect").filter(|s| !s.trim().is_empty()).map(|_| aspect(a)).transpose()
}

fn edit_structure(ctx: &mut Ctx, a: &Args, edit: &structure_edit::Edit) -> Result<Value, String> {
    let changes = structure_edit::plan(ctx.project(), aspect_or_all(a)?, edit);
    let rows: Vec<Value> = changes
        .iter()
        .map(|c| {
            let mut row = json!({ "aspect": c.aspect.key(), "identifier": c.aspect.format(&c.from) });
            if c.to != c.from {
                row["new_identifier"] = json!(c.aspect.format(&c.to));
            }
            if c.new_description != c.description {
                row["description"] = json!(c.new_description);
            }
            if c.joins {
                row["joins"] = json!(true);
            }
            if let Some(e) = &c.error {
                row["error"] = json!(e);
            }
            row
        })
        .collect();
    if a.flag("dry_run") {
        return Ok(json!({ "changes": rows }));
    }
    let n = if changes.is_empty() { 0 } else { ctx.edit(|prj| structure_edit::apply(prj, &changes, a.flag("merge")))? };
    Ok(json!({ "changes": rows, "renamed": n }))
}

fn replace_in_structure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let (designations, descriptions) = match a.str("in").unwrap_or("both") {
        "both" => (true, true),
        "designations" => (true, false),
        "descriptions" => (false, true),
        other => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown value {}: designations, descriptions or both", other))),
    };
    let find = a.req("find").to_string();
    if find.is_empty() {
        return Err(tr("The text to find must not be empty").into());
    }
    edit_structure(ctx, a, &structure_edit::Edit::Replace { find, with: a.req("replace").to_string(), match_case: a.flag("match_case"), designations, descriptions })
}

fn upper_case_structure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    edit_structure(ctx, a, &structure_edit::Edit::UpperCase)
}

fn paste_structure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let aspect = aspect(a)?;
    let rows = structure_edit::rows(ctx.project(), aspect, a.req("rows"))?;
    let new = ctx.edit(|prj| Ok(structure_edit::define_rows(prj, aspect, &rows)))?;
    Ok(json!({ "rows": rows.len(), "new": new }))
}

fn tidy_structure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let defined = if a.value("define_used").and_then(Value::as_bool).unwrap_or(true) { structure::define_used(prj) } else { 0 };
        let removed = if a.flag("remove_unused") { structure::remove_unused(prj) } else { 0 };
        Ok(json!({ "defined": defined, "removed": removed }))
    })
}

fn set_aspects(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let mut aspects = Vec::new();
        let mut kinds = Vec::new();
        for key in crate::builtin::common::words(a.req("aspects")) {
            match Level::from_key(key).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown aspect: {}", key)))? {
                Level::Aspect(aspect) if !aspects.contains(&aspect) => aspects.push(aspect),
                Level::Page(kind) if !kinds.contains(&kind) => kinds.push(kind),
                _ => {}
            }
        }
        let alike = prj.pages_named_alike();
        prj.structures.aspects = aspects;
        prj.structures.page_aspects.retain(|p| kinds.iter().any(|k| k.key == p.key) || structure::page_aspect(&p.key).is_none_or(|k| k.key != p.key));
        for kind in kinds {
            prj.structures.page_aspect_mut(kind.key);
        }
        if let Some(keys) = a.str("describing") {
            let keys = crate::builtin::common::words(keys);
            let used = prj.structures.aspect_keys();
            if let Some(unknown) = keys.iter().find(|k| !used.iter().any(|u| u == *k)) {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The pages do not use the aspect {}", unknown)));
            }
            prj.structures.describing = used.iter().filter(|u| keys.iter().any(|k| k == *u)).map(|u| u.to_string()).collect();
        }
        let used = prj.structures.aspect_keys();
        prj.structures.describing.retain(|k| used.iter().any(|u| u == k));
        structure_file::names_stay_apart(prj, &alike)?;
        Ok(json!({ "aspects": prj.structures.aspect_keys(), "describing": prj.structures.describing }))
    })
}

fn device_schemes_json(prj: &Project) -> Value {
    let keys = |list: &[Aspect]| list.iter().map(|a| a.key()).collect::<Vec<_>>();
    prj.structures.device_schemes.iter().map(|(kind, s)| (kind.key().to_string(), json!({ "describing": keys(&s.describing), "unavailable": keys(&s.unavailable) }))).collect::<serde_json::Map<_, _>>().into()
}

fn set_device_scheme(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let not_found = |text: String| crate::coded(crate::ErrorKind::NotFound, text);
    let kind = DeviceKind::from_key(a.req("kind")).ok_or_else(|| not_found(tr_fmt!("Unknown kind of device: {}", a.req("kind"))))?;
    let list = |name: &str| -> Result<Option<Vec<Aspect>>, String> {
        let Some(keys) = a.str(name) else { return Ok(None) };
        crate::builtin::common::words(keys).into_iter().map(|key| Aspect::from_key(key).ok_or_else(|| not_found(tr_fmt!("Unknown aspect: {}", key)))).collect::<Result<_, _>>().map(Some)
    };
    let (describing, unavailable) = (list("describing")?, list("unavailable")?);
    if let Some(both) = describing.iter().flatten().find(|x| unavailable.iter().flatten().any(|y| y == *x)) {
        return Err(tr_fmt!("{} cannot describe the devices and be missing at once", both.title()));
    }
    ctx.edit(|prj| {
        let mut scheme = prj.structures.device_schemes.get(&kind).cloned().unwrap_or_default();
        for (given, naming) in [(&describing, Naming::Describing), (&unavailable, Naming::Unavailable)] {
            let Some(given) = given else { continue };
            for x in Aspect::ALL {
                if scheme.naming(x) == naming {
                    scheme.set(x, Naming::Identifying);
                }
            }
            given.iter().for_each(|x| scheme.set(*x, naming));
        }
        let plan = device_schemes::set(prj, kind, scheme)?;
        let renamed: Vec<Value> = plan.renames.iter().map(|(old, new)| json!({ "old": old, "new": new })).collect();
        Ok(json!({ "kind": kind.key(), "device_schemes": device_schemes_json(prj), "renamed": renamed, "lost_values": plan.lost }))
    })
}

fn notation_json(prj: &Project) -> Value {
    let n = &prj.structures.notation;
    Value::Array(Aspect::ALL.into_iter().map(|a| json!({ "aspect": a.key(), "title": a.title(), "prefix": n.prefix(a), "separator": n.separator(a) })).collect())
}

fn set_notation(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let aspect = aspect(a)?;
    ctx.edit(|prj| {
        let mut n = prj.structures.notation.clone();
        n.set(aspect, a.str("prefix").map(str::trim), a.str("separator").map(str::trim));
        notation::check(&n)?;
        prj.structures.notation = n;
        Ok(notation_json(prj))
    })
}

fn set_page_tree(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        if let Some(levels) = a.str("levels") {
            let mut keys: Vec<String> = Vec::new();
            for key in crate::builtin::common::words(levels) {
                let level = Level::from_key(key).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown aspect: {}", key)))?;
                if !keys.iter().any(|k| k == level.key()) {
                    keys.push(level.key().to_string());
                }
            }
            prj.structures.page_tree = keys;
        }
        if let Some(n) = a.str("numbers") {
            prj.structures.page_numbers = match n.trim().to_ascii_lowercase().as_str() {
                "per_section" | "section" => PageNumbers::PerSection,
                "per_designation" | "designation" => PageNumbers::PerDesignation,
                other => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown setting: {}", other))),
            };
        }
        Ok(page_tree_json(prj))
    })
}

fn set_work_area(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("name").trim();
        if name.is_empty() {
            return Err(tr("The name must not be empty").into());
        }
        let mut area = prj.structures.work_area(name).cloned().unwrap_or(WorkArea { name: name.into(), filter: Dt::default() });
        for aspect in Aspect::ALL {
            if let Some(v) = a.str(aspect.key()) {
                *area.filter.get_mut(aspect) = structure::clean_aspect(v);
            }
        }
        let v = work_area_json(&area);
        prj.structures.set_work_area(area);
        Ok(v)
    })
}

fn corner_key(c: BoxCorner) -> &'static str {
    match c {
        BoxCorner::TopLeft => "top_left",
        BoxCorner::TopRight => "top_right",
        BoxCorner::BottomLeft => "bottom_left",
        BoxCorner::BottomRight => "bottom_right",
    }
}

fn line_key(l: BoxLine) -> &'static str {
    match l {
        BoxLine::DashDot => "dash_dot",
        BoxLine::Dashed => "dashed",
        BoxLine::Solid => "solid",
    }
}

fn box_json(prj: &Project, page: usize, b: &StructureBox) -> Value {
    let symbols = prj.symbol_table();
    let pg = &prj.pages[page];
    // Devices whose main function lies in the box (the innermost box or region of its place).
    let devices: Vec<&str> = pg
        .symbols
        .iter()
        .filter(|s| !s.tag.is_empty() && b.contains(s.pos) && matches!(symbols.get(&s.sym).map(|d| s.func(&d)), Some(openecraft_core::symbols::Func::Main { .. })))
        .filter(|s| structure::listed_under(pg, s.pos) == Some(structure::Giver::Box(b.id)))
        .map(|s| s.tag.as_str())
        .collect();
    json!({
        "id": b.id,
        "page": pg.name,
        "from": xy(b.a),
        "to": xy(b.b),
        "identifiers": b.identifiers(),
        "structure": structure::box_scope(pg, b).structure(),
        "description": b.description,
        "label": corner_key(b.label),
        "line": line_key(b.line),
        "devices": devices,
    })
}

fn list_structure_boxes(prj: &Project, a: &Args) -> Result<Value, String> {
    let pages: Vec<usize> = match a.str("page").filter(|s| !s.is_empty()) {
        Some(name) => vec![page_index(prj, name)?],
        None => (0..prj.pages.len()).collect(),
    };
    let list: Vec<Value> = pages.into_iter().flat_map(|i| prj.pages[i].structure_boxes.iter().map(move |b| box_json(prj, i, b))).collect();
    Ok(Value::Array(list))
}

/// A corner given as `x<n>` / `y<n>`; `old` where it is not given.
fn corner(a: &Args, n: u8, old: P) -> P {
    let num = |name: String, old: f32| a.value(&name).and_then(Value::as_f64).map_or(old, |v| v as f32);
    p(num(format!("x{n}"), old.x), num(format!("y{n}"), old.y))
}

/// Applies the optional properties of a box.
fn apply_box(b: &mut StructureBox, n: &notation::Notation, a: &Args) -> Result<(), String> {
    for aspect in Aspect::ALL {
        if let Some(v) = a.str(aspect.key()) {
            *b.structure.get_mut(aspect) = structure::check_identifier_in(n, aspect, v)?;
        }
    }
    if let Some(d) = a.str("description") {
        b.description = d.to_string();
    }
    if let Some(l) = a.str("label") {
        b.label = [BoxCorner::TopLeft, BoxCorner::TopRight, BoxCorner::BottomLeft, BoxCorner::BottomRight]
            .into_iter()
            .find(|c| corner_key(*c) == l.trim())
            .ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown corner: {}", l)))?;
    }
    if let Some(l) = a.str("line") {
        b.line = [BoxLine::DashDot, BoxLine::Dashed, BoxLine::Solid].into_iter().find(|x| line_key(*x) == l.trim()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown line style: {}", l)))?;
    }
    let r = b.rect();
    if r.width() <= 0.0 || r.height() <= 0.0 {
        return Err(tr("A structure box needs a width and a height").into());
    }
    b.a = r.min;
    b.b = r.max;
    Ok(())
}

/// Lets the devices follow the changed box; the answer lists those that could not.
fn after_box_change(prj: &mut Project, before: &Project, page: usize, id: u64) -> Value {
    let kept = structure_boxes::follow(prj, before);
    let b = prj.pages[page].structure_boxes.iter().find(|b| b.id == id).cloned().unwrap_or_default();
    let mut v = box_json(prj, page, &b);
    if !kept.is_empty() {
        v["kept"] = json!(kept);
    }
    v
}

fn add_structure_box(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let i = editable(prj, a.req("page"))?;
        let before = prj.clone();
        let mut b = structure_boxes::new_box(prj, corner(a, 1, P::default()), corner(a, 2, P::default()), Dt::default(), "");
        apply_box(&mut b, &before.structures.notation, a)?;
        let id = b.id;
        prj.pages[i].structure_boxes.push(b);
        Ok(after_box_change(prj, &before, i, id))
    })
}

fn update_structure_box(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let i = editable(prj, a.req("page"))?;
        let id = a.int("id").unwrap_or_default() as u64;
        let before = prj.clone();
        let b = prj.pages[i].structure_boxes.iter_mut().find(|b| b.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No structure box with id {}", id)))?;
        let (a1, b1) = (b.a, b.b);
        b.a = corner(a, 1, a1);
        b.b = corner(a, 2, b1);
        apply_box(b, &before.structures.notation, a)?;
        Ok(after_box_change(prj, &before, i, id))
    })
}

fn delete_work_area(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("name");
        let areas = &mut prj.structures.work_areas;
        let n = areas.len();
        areas.retain(|w| w.name != name);
        if areas.len() == n {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No work area named {}", name)));
        }
        Ok(json!({ "deleted": name }))
    })
}

#[cfg(test)]
mod tests;
