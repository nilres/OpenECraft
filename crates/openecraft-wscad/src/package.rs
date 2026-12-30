//! Packages of WSCAD Universe (`.wspak`): parts with their symbol, front view and 3D model.
//!
//! A ZIP archive with `info.xml`, `Data/part.json`, `Databases/article.mdb`, symbol libraries (`.wsLIB`) and 3D models
//! (`.obj` with `.mtl`). The database counts first, the other file fills in what it leaves empty.

use openecraft_i18n::{tr, tr_fmt};
use crate::graphics::{self, Counts, Role, Shape, Style};
use openecraft_import::jet::{self, Row};
use crate::project::{pin_names, shown};
use crate::source::{arc, at, field, graphic, r2, MEASURED_CAPITALS};
use crate::container;
use openecraft_base::xml::{self, Element};
use openecraft_base::zip;
use openecraft_core::symlib::UserSymbol;
use openecraft_core::symbols::FieldKind;
use openecraft_import::model::{self, Definition, Graphic, Loss, LossKind, Values};
use openecraft_import::symbols;
use openecraft_parts::{FnKind, FunctionTemplate, LinkKind, Mesh3d, MeshBuilder, Model2d, Part, PartLink, Prim2d};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const LIBRARY: &str = "WSCAD-Import";
const LANGUAGES: [&str; 7] = ["DE", "EN", "PL", "HU", "FR", "IT", "ES"];
/// Fields of the database that have a place of their own in the part or say nothing about it.
const OWN: [&str; 22] = [
    "artAutoValue", "artNumber", "artTypeName", "artManufacturer", "artVendor", "artBEZEICHNUNG1", "artBEZEICHNUNG2", "artWeight", "artCreatedName", "artCreatedDate", "artChangedName", "artChangedDate", "artNumberOrder",
    "artCategory", "artSubCategory", "artSymbolSelection", "artActionFlag", "artChecked", "artTechnology", "artStatus", "artRevision", "artWSCADModule",
];
const DOCUMENTS: &str = "artEXTDOKU";

#[derive(Default)]
pub struct Package {
    pub parts: Vec<Part>,
    pub symbols: Vec<UserSymbol>,
    pub losses: Vec<Loss>,
}

/// Whether these are the names of the files in a package.
pub fn is_package<'a>(names: impl Iterator<Item = &'a str>) -> bool {
    let (mut info, mut parts) = (false, false);
    for n in names {
        let n = n.replace('\\', "/").to_lowercase();
        info |= n == "info.xml";
        parts |= n.ends_with(".mdb") || n.ends_with("part.json");
    }
    info && parts
}

/// Reads a package, or all packages in an archive as the portal gives it.
pub fn read(bytes: &[u8]) -> Result<Package, String> {
    let files = zip::read_zip(bytes)?;
    let mut out = Package::default();
    if is_package(files.iter().map(|f| f.0.as_str())) {
        out.add(files);
        return Ok(out);
    }
    let mut found = false;
    for (name, data) in files {
        let low = name.to_lowercase();
        if low.ends_with(".wspak") {
            found = true;
            match zip::read_zip(&data) {
                Ok(files) => out.add(files),
                Err(e) => out.lose(LossKind::Missing, "package", format!("{name}: {e}")),
            }
        } else if low.ends_with(".dwg") {
            out.lose(LossKind::Missing, "drawing beside the package, to be imported by itself", name);
        }
    }
    if found { Ok(out) } else { Err(tr("no WSCAD package in the archive").into()) }
}

/// The files and tables of one package.
#[derive(Default)]
struct Content {
    json: Vec<Value>,
    tables: HashMap<&'static str, Vec<Row>>,
    /// Symbols with the name of their library.
    symbols: Vec<(String, String, Element)>,
    /// 3D files by their path in lower case.
    models: BTreeMap<String, Vec<u8>>,
}

const TABLES: [&str; 7] = ["adress", "article", "articleAttribute", "articleCabinet", "article3D", "articleLexicon", "articleBibSymb"];

/// A part as both files of the package say it.
struct Record<'a> {
    number: String,
    row: Option<&'a Row>,
    json: Option<&'a Value>,
}

/// Whether the value says something.
fn given(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn text(v: Option<&Value>) -> String {
    v.filter(|v| given(v)).map(shown).unwrap_or_default()
}

fn real(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => leading_number(s),
        _ => 0.0,
    }
}

/// The first number in a text such as `105 g`.
fn leading_number(s: &str) -> f64 {
    let Some(start) = s.find(|c: char| c.is_ascii_digit()) else { return 0.0 };
    let digits: String = s[start..].chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect();
    let digits = digits.replace(',', ".");
    let v = digits.trim_end_matches('.').parse::<f64>().unwrap_or(0.0);
    if s[..start].ends_with('-') { -v } else { v }
}

fn kilograms(v: Option<&Value>) -> f64 {
    let t = text(v).trim().to_lowercase();
    let n = leading_number(&t);
    if t.ends_with('g') && !t.ends_with("kg") { n / 1000.0 } else { n }
}

/// The first of the values that says something.
fn first<'a>(values: impl IntoIterator<Item = Option<&'a Value>>) -> Option<&'a Value> {
    values.into_iter().flatten().find(|v| given(v))
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

impl Package {
    fn lose(&mut self, kind: LossKind, text: impl Into<String>, place: impl Into<String>) {
        self.losses.push(Loss { kind, text: text.into(), count: 1, place: place.into() });
    }

    fn add(&mut self, files: Vec<(String, Vec<u8>)>) {
        let content = self.content(files);
        let mut records: Vec<Record> = Vec::new();
        for row in content.rows("article") {
            let number = text(row.get("artNumber")).trim().to_owned();
            if !number.is_empty() && records.iter().all(|r| r.number != number) {
                records.push(Record { number, row: Some(row), json: None });
            }
        }
        for j in &content.json {
            let number = text(j.get("number")).trim().to_owned();
            match records.iter_mut().find(|r| r.number == number) {
                _ if number.is_empty() => {}
                Some(r) => r.json = Some(j),
                None => records.push(Record { number, row: None, json: Some(j) }),
            }
        }
        for r in &records {
            let part = self.part(&content, r);
            self.parts.push(part);
        }
    }

    fn content(&mut self, files: Vec<(String, Vec<u8>)>) -> Content {
        let mut out = Content::default();
        let files: Vec<(String, Vec<u8>)> = files.into_iter().map(|(n, d)| (n.replace('\\', "/"), d)).collect();
        // The one that lies least deep.
        let mut lists: Vec<&(String, Vec<u8>)> = files.iter().filter(|f| file_name(&f.0).eq_ignore_ascii_case("part.json")).collect();
        lists.sort_by_key(|f| f.0.matches('/').count());
        let depth = |f: &(String, Vec<u8>)| f.0.matches('/').count();
        match lists[..] {
            [a, b, ..] if depth(a) == depth(b) => self.lose(LossKind::Ambiguous, "several lists of parts in the package", &a.0),
            [a, ..] => match serde_json::from_slice(a.1.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&a.1)) {
                Ok(Value::Array(list)) => out.json = list,
                Ok(one) => out.json = vec![one],
                Err(e) => self.lose(LossKind::Missing, "list of parts not readable", format!("{}: {e}", a.0)),
            },
            [] => {}
        }
        for (name, data) in &files {
            let low = name.to_lowercase();
            if low.ends_with(".mdb") {
                if let Err(e) = self.tables(name, data, &mut out) {
                    self.lose(LossKind::Missing, "database not readable", format!("{name}: {e}"));
                }
            } else if low.ends_with(".wslib") {
                let library = file_name(name).rsplit_once('.').map_or("", |n| n.0);
                match container::content(data).and_then(|t| xml::parse(&t)) {
                    Ok(root) => out.symbols.extend(root.descendants("LibItem").into_iter().filter_map(|item| {
                        let name = item.children("P").find(|p| p.attr("id") == Some("ReferenzName")).and_then(|p| p.attr("val")).unwrap_or("");
                        Some((library.to_owned(), name.to_owned(), (*item.descendants("SL").first()?).clone()))
                    })),
                    Err(e) => self.lose(LossKind::Missing, "symbol library not readable", format!("{name}: {e}")),
                }
            } else if low.ends_with(".obj") || low.ends_with(".mtl") {
                out.models.insert(low, data.clone());
            }
        }
        out
    }

    fn tables(&mut self, name: &str, data: &[u8], out: &mut Content) -> Result<(), String> {
        let db = jet::Database::open(data)?;
        for table in TABLES {
            let Some((rows, unread)) = db.table(table)? else { continue };
            out.tables.entry(table).or_default().extend(rows);
            if unread > 0 {
                self.losses.push(Loss { kind: LossKind::Missing, text: "row of the database not readable".into(), count: unread, place: format!("{name}: {table}") });
            }
        }
        Ok(())
    }

    fn part(&mut self, c: &Content, r: &Record) -> Part {
        let null = Value::Null;
        let js = r.json.unwrap_or(&null);
        let of = |field: &str| r.row.and_then(|r| r.get(field));
        let either = |field: &str, name: &str| text(first([of(field), js.get(name)]));
        let lexicon = c.of("articleLexicon", "lexArticle", &r.number).find(|l| l.get("lexTextID").and_then(Value::as_i64) == Some(2) && l.get("DE").is_some_and(given));
        let mut translations: BTreeMap<String, String> = LANGUAGES.iter().filter_map(|&l| Some((l.to_lowercase(), text(lexicon?.get(l))))).filter(|t| !t.1.is_empty()).collect();
        if translations.is_empty() {
            translations = js["translateName"].as_object().into_iter().flatten().map(|(k, v)| (k.to_lowercase(), text(Some(v)))).filter(|t| !t.1.is_empty()).collect();
        }
        let (one, two) = (either("artBEZEICHNUNG1", "descriptionOne"), either("artBEZEICHNUNG2", "descriptionTwo"));
        let description = translations.remove("de").unwrap_or_else(|| one.clone());
        let mut note: Vec<&str> = Vec::new();
        for line in [one.trim(), two.trim()] {
            if !line.is_empty() && line != description.trim() && !note.contains(&line) {
                note.push(line);
            }
        }
        let maker = c.rows("adress").rev().find(|a| a.get("adrID").is_some_and(|i| given(i) && Some(i) == of("artManufacturer"))).or_else(|| c.rows("adress").rev().find(|a| a.get("adrAutoValue").is_some_and(|i| given(i) && Some(i) == of("artManufacturer"))));
        let (values, document) = attributes(c, r, js);
        let mut part = Part {
            number: r.number.clone(),
            type_number: either("artTypeName", "typeName"),
            order_number: Some(text(of("artNumberOrder"))).filter(|n| !n.is_empty()).unwrap_or_else(|| r.number.clone()),
            manufacturer: Some(text(maker.and_then(|a| a.get("adrName")))).filter(|n| !n.is_empty()).unwrap_or_else(|| text(js.get("manufacturerName"))),
            description,
            note: note.join("\n"),
            descriptions: translations,
            weight: kilograms(first([of("artWeight"), js.get("weight")])) as f32,
            tech_data: values.iter().map(|(k, v)| format!("{k}={}", shown(v))).collect::<Vec<_>>().join("; ").chars().take(4000).collect(),
            links: (!document.is_empty()).then(|| PartLink { kind: LinkKind::ProductPage, url: document, ..Default::default() }).into_iter().collect(),
            ..Default::default()
        };
        if part.manufacturer.is_empty() {
            self.lose(LossKind::Missing, "manufacturer of a part", &r.number);
        }
        let cabinet = c.of("articleCabinet", "cabArticle", &r.number).next();
        let size = |fields: &[&str], name: &str| real(first(fields.iter().map(|f| cabinet?.get(*f)).chain([js["cabinet"].get(name)])));
        let size = [size(&["cabWidth"], "width"), size(&["cabHeight"], "height"), size(&["cabLenght", "cabLength"], "length")];
        if size[0] != 0.0 {
            [part.width, part.height, part.depth] = size.map(|v| r2(v) as f32);
        }
        let paths = &js["formatDetails"][0]["symbolsPath"];
        let library = c.of("articleBibSymb", "bibsymbArticle", &r.number).next();
        let path = |field: &str, name: &str| text(first([library.and_then(|l| l.get(field)), paths.get(name)]));
        let (diagram, front) = (path("bibsymbElectrotechnics3P", "Electrotechnics"), path("bibsymbCabinet", "Cabinet"));
        match c.symbol(&diagram) {
            Some((name, symbol)) => {
                let (key, pins) = self.symbol(&r.number, name, symbol);
                part.symbol = key;
                part.functions = vec![FunctionTemplate { description: name.into(), ..FunctionTemplate::new(FnKind::Generic, &pins.join(" ")) }];
            }
            None if !diagram.is_empty() => self.lose(LossKind::Missing, "symbol of a part not in the package", format!("{}: {diagram}", r.number)),
            None => {}
        }
        match c.symbol(&front) {
            Some((_, symbol)) => {
                let view = front_view(symbol);
                if size[0] != 0.0 && ((f64::from(view.width) - size[0]).abs() > 1.0 || (f64::from(view.height) - size[1]).abs() > 1.0) {
                    self.lose(LossKind::Different, "front view of another size than the part", format!("{}: {} × {} mm, the part {} × {} mm", r.number, view.width, view.height, size[0], size[1]));
                }
                part.model_2d = Some(view.into());
            }
            None if !front.is_empty() => self.lose(LossKind::Missing, "front view of a part not in the package", format!("{}: {front}", r.number)),
            None => {}
        }
        self.model(c, r, js, size, &mut part);
        let snap = text(first([cabinet.and_then(|c| c.get("cabSnapCenterPoint")), js["cabinet"].get("snapCenterPoint")]));
        let data = json!({ "wscad": { "properties": values, "series": either("artSeries", "series"), "snap_point": snap, "symbols": { "diagram": diagram, "panel": front } } });
        part.source_data = Some(data.into());
        part
    }

    /// The symbol of a part: its key and the names of its connection points.
    fn symbol(&mut self, number: &str, name: &str, symbol: &Element) -> (String, Vec<String>) {
        let mut left_out = Counts::new();
        let mut graphics: Vec<Graphic> = graphics::symbol_shapes(symbol, &mut left_out).iter().map(graphic).collect();
        for s in graphics::symbol_texts(symbol, "") {
            graphics.push(match &s {
                Shape::Text(t) if t.role == Role::Tag => field(FieldKind::Tag, t),
                s => graphic(s),
            });
        }
        // The library leaves the place of the tag empty.
        if !graphics.iter().any(|g| matches!(g, Graphic::Field { kind: FieldKind::Tag, .. })) {
            let place = symbol.children("PHL").map(|p| (p, Style::read(p.attr("style")))).find(|(_, s)| s.get("wstype") == Some("BMKZ"));
            graphics.extend(place.map(|(p, style)| Graphic::Field { kind: FieldKind::Tag, at: at((number_of(p, "x"), number_of(p, "y"))), size: r2(graphics::number(style.get("size"), 3.5)), angle: 0.0, anchor: None }));
        }
        for g in &mut graphics {
            if let Graphic::Text { size, .. } | Graphic::Field { size, .. } = g {
                *size = r2(*size * MEASURED_CAPITALS).max(0.1);
            }
        }
        for (what, count) in left_out {
            self.losses.push(Loss { kind: LossKind::Missing, text: format!("graphic: {what}"), count, place: name.into() });
        }
        let pins = graphics::pins(symbol);
        let names = pins.iter().map(|p| if p.number.is_empty() { &p.name } else { &p.number }).map(|n| n.split_whitespace().collect::<String>()).filter(|n| !n.is_empty()).collect();
        let mut definition = Definition {
            name: format!("WSCAD {name}"),
            function: model::Function::Main,
            graphics,
            pins: pin_names(&pins, &BTreeSet::new()).into_iter().zip(&pins).map(|(name, p)| model::Pin { name, at: at(p.at), port: None }).collect(),
            show_tag: Some(true),
            source: Values::from([("wscad".into(), json!({ "kind": graphics::kind(symbol).0, "name": name }))]),
            ..Default::default()
        };
        let made = symbols::symbol(&definition, LIBRARY);
        if let Some(same) = self.symbols.iter().find(|s| s.prims == made.prims && s.pins == made.pins) {
            return (same.key.clone(), names);
        }
        let plain: String = number.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') { c } else { '_' }).take(60).collect();
        let taken = |k: &str| self.symbols.iter().any(|s| s.key == symbols::key(k));
        definition.key = (1..).map(|i| if i == 1 { format!("wscad_part_{plain}") } else { format!("wscad_part_{plain}_{i}") }).find(|k| !taken(k)).unwrap();
        self.symbols.push(symbols::symbol(&definition, LIBRARY));
        (symbols::key(&definition.key), names)
    }

    fn model(&mut self, c: &Content, r: &Record, js: &Value, size: [f64; 3], part: &mut Part) {
        let row = c.of("article3D", "a3dArticle", &r.number).next();
        let of = |field: &str, name: &str| match row {
            Some(row) => row.get(field),
            None => js["detail3D"].get(name),
        };
        let path = text(of("a3dFileName", "obj3DPath")).replace('\\', "/");
        if path.is_empty() {
            return;
        }
        let place = format!("{}: {path}", r.number);
        let (name, data) = match c.model(&path)[..] {
            [one] => one,
            [] => return self.lose(LossKind::Missing, "3D model of a part not in the package", place),
            _ => return self.lose(LossKind::Ambiguous, "3D model of a part several times in the package", place),
        };
        let materials = format!("{}.mtl", name.strip_suffix(".obj").unwrap_or(name));
        let materials = c.models.get(&materials).map(Vec::as_slice).or_else(|| match c.model(&format!("{}.mtl", path.rsplit_once('.').map_or(path.as_str(), |p| p.0)))[..] {
            [one] => Some(one.1),
            _ => None,
        });
        let turned = |field: &str, name: &str| (real(of(field, name)) / 90.0).round() as i64;
        let mirrored = |field: &str, name: &str| of(field, name).is_some_and(given);
        let turns = [turned("a3dRotateX", "rotateX"), turned("a3dRotateY", "rotateY"), turned("a3dRotateZ", "rotateZ")];
        let mirror = [mirrored("a3dMirrorX", "mirrorX"), mirrored("a3dMirrorY", "mirrorY"), mirrored("a3dMirrorZ", "mirrorZ")];
        match mesh(&String::from_utf8_lossy(data), &String::from_utf8_lossy(materials.unwrap_or_default())) {
            Ok(mut mesh) => {
                turn(&mut mesh, turns, mirror);
                let own = mesh.size().map(f64::from);
                if size[0] != 0.0 && own.iter().zip(size).any(|(a, b)| (a - b).abs() > 1.0) {
                    self.lose(LossKind::Different, "3D model of another size than the part", format!("{place}, {:.1} × {:.1} × {:.1} mm, the part {} × {} × {} mm", own[0], own[1], own[2], size[0], size[1], size[2]));
                }
                part.model_3d = Some(mesh.into());
            }
            Err(e) => self.lose(LossKind::Missing, "3D model of a part not readable", format!("{place}: {e}")),
        }
    }
}

fn number_of(e: &Element, name: &str) -> f64 {
    graphics::number(e.attr(name), 0.0)
}

impl Content {
    fn rows(&self, table: &str) -> std::slice::Iter<'_, Row> {
        self.tables.get(table).map(Vec::as_slice).unwrap_or_default().iter()
    }

    /// The rows of a part.
    fn of<'a>(&'a self, table: &str, field: &'a str, part: &'a str) -> impl Iterator<Item = &'a Row> {
        self.rows(table).filter(move |r| r.get(field).and_then(Value::as_str).is_some_and(|n| n.trim() == part))
    }

    /// The symbol of a path `library\name`, else the first of this name in another library.
    fn symbol(&self, path: &str) -> Option<(&str, &Element)> {
        let path = path.replace('/', "\\");
        let (library, name) = path.split_once('\\').unwrap_or(("", &path));
        let named = |s: &&(String, String, Element)| !name.is_empty() && (s.1 == name || s.1.replace('/', "\\") == name);
        let own = self.symbols.iter().filter(named).find(|s| s.0.eq_ignore_ascii_case(library));
        own.or_else(|| self.symbols.iter().find(named)).map(|s| (s.1.as_str(), &s.2))
    }

    /// The 3D files a path may mean: those at this path, else those of this name.
    fn model(&self, path: &str) -> Vec<(&str, &[u8])> {
        let path = path.trim_matches('/').to_lowercase();
        let ends = |with: &str| -> Vec<(&str, &[u8])> { self.models.iter().filter(|(k, _)| *k == with || k.ends_with(&format!("/{with}"))).map(|(k, d)| (k.as_str(), d.as_slice())).collect() };
        let exact = ends(&path);
        if exact.len() == 1 { exact } else { ends(file_name(&path)) }
    }
}

/// The technical values of a part and the address of its documents.
fn attributes(c: &Content, r: &Record, js: &Value) -> (BTreeMap<String, Value>, String) {
    let (mut values, mut document) = (BTreeMap::new(), String::new());
    for (k, v) in r.row.into_iter().flatten().filter(|(k, v)| !OWN.contains(&k.as_str()) && *k != "artSeries" && given(v)) {
        if let Some(k) = k.strip_prefix("art") {
            values.insert(k.to_owned(), v.clone());
        }
    }
    for a in c.of("articleAttribute", "attArticle", &r.number) {
        let (name, value) = (text(a.get("attName")), a.get("attValue").cloned().unwrap_or_default());
        if name == DOCUMENTS && given(&value) {
            document = shown(&value);
        } else if !name.is_empty() && !matches!(&value, Value::Null) && value != "" {
            values.insert(name, value);
        }
    }
    for a in js["attributes"].as_array().into_iter().flatten() {
        let name = text(a.get("name"));
        let Some(value) = first([a.get("textValue"), a.get("numberValue")]) else { continue };
        if name == DOCUMENTS {
            if document.is_empty() {
                document = shown(value);
            }
        } else if !name.is_empty() {
            values.entry(name).or_insert_with(|| value.clone());
        }
    }
    if document.is_empty() {
        document = text(js.get("externalDocuments"));
    }
    (values, document)
}

/// The symbol of the panel as the front view, from its upper left corner.
fn front_view(symbol: &Element) -> Model2d {
    let p = |q: model::Point| [r2(q.0) as f32, r2(q.1) as f32];
    let line = |points: &[model::Point], closed, fill| Prim2d::Polyline { pts: points.iter().map(|&q| p(q)).collect(), closed, fill };
    let shapes = graphics::symbol_shapes(symbol, &mut Counts::new());
    let prims = shapes.iter().filter_map(|s| match s {
        Shape::Line { a, b, .. } => Some(Prim2d::Line { a: p(*a), b: p(*b) }),
        Shape::Path { points, closed, filled, .. } => Some(line(points, *closed, *filled)),
        Shape::Circle { center, radius, filled } => Some(Prim2d::Circle { c: p(*center), r: r2(*radius) as f32, fill: *filled }),
        Shape::Arc { center, radius, from, to } => Some(line(&arc(*center, *radius, *from, *to), false, false)),
        Shape::Text(t) if !t.text.is_empty() => Some(Prim2d::Text { pos: p(t.at), text: t.text.clone(), size: r2(t.size) as f32 }),
        Shape::Text(_) | Shape::Image { .. } => None,
    });
    Model2d { prims: prims.collect(), width: r2(number_of(symbol, "wd")) as f32, height: r2(number_of(symbol, "hg")) as f32 }
}

/// The colours of the materials: the name of one ends with its colour (`_ffRRGGBB`), else its diffuse colour.
fn colors(materials: &str) -> HashMap<&str, [u8; 3]> {
    let (mut out, mut name) = (HashMap::new(), "");
    for line in materials.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[..] {
            ["newmtl", n, ..] => {
                name = n;
                let color = n.rsplit_once('_').filter(|(_, c)| c.len() == 8).and_then(|(_, c)| u32::from_str_radix(c, 16).ok());
                if let Some(c) = color {
                    let [_, r, g, b] = c.to_be_bytes();
                    out.insert(n, [r, g, b]);
                }
            }
            ["Kd", r, g, b, ..] if !name.is_empty() => {
                out.entry(name).or_insert_with(|| [r, g, b].map(|v| (v.parse::<f64>().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0) as u8));
            }
            _ => {}
        }
    }
    out
}

/// A Wavefront OBJ file with the colours of its materials; without any where one of its faces has none.
fn mesh(text: &str, materials: &str) -> Result<Mesh3d, String> {
    let colors = colors(materials);
    let (mut corners, mut material): (Vec<[f32; 3]>, _) = (Vec::new(), "");
    let (mut out, mut painted) = (MeshBuilder::new(), true);
    for line in text.lines() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("v") => {
                let c: Vec<f32> = words.take(3).filter_map(|w| w.parse().ok()).collect();
                corners.push(c.try_into().map_err(|_| tr_fmt!("invalid corner: {}", line))?);
            }
            Some("usemtl") => material = words.next().unwrap_or(""),
            Some("f") => {
                let face = words.map(|w| {
                    let i: i64 = w.split('/').next()?.parse().ok()?;
                    let i = if i < 0 { corners.len() as i64 + i } else { i - 1 };
                    corners.get(usize::try_from(i).ok()?).copied()
                });
                let face: Vec<[f32; 3]> = face.collect::<Option<_>>().ok_or_else(|| tr_fmt!("invalid face: {}", line))?;
                let color = colors.get(material);
                painted &= color.is_some();
                for w in face.get(1..).unwrap_or_default().windows(2) {
                    match color {
                        Some(&c) => out.painted_triangle(face[0], w[0], w[1], c)?,
                        None => out.triangle(face[0], w[0], w[1])?,
                    }
                }
            }
            _ => {}
        }
    }
    let mut mesh = out.finish()?;
    if !painted {
        mesh.colors.clear();
    }
    Ok(mesh)
}

/// Mirrors, then turns around x, y and z in steps of 90°.
fn turn(mesh: &mut Mesh3d, turns: [i64; 3], mirror: [bool; 3]) {
    for v in &mut mesh.vertices {
        for k in (0..3).filter(|&k| mirror[k]) {
            v[k] = -v[k];
        }
    }
    // A mirrored face is seen from behind.
    if mirror.iter().filter(|&&m| m).count() % 2 == 1 {
        mesh.triangles.iter_mut().for_each(|t| t.swap(1, 2));
    }
    for (axis, n) in turns.into_iter().enumerate() {
        (0..n.rem_euclid(4)).for_each(|_| mesh.rotate90(axis));
    }
    mesh.normalize();
}

#[cfg(test)]
mod tests;
