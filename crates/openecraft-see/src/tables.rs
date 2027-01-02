//! The tables of a project: devices (`Component`), their connection points (`Connection`), the connections between them
//! (`ConnectionTarget`) and the texts of all of these.

use openecraft_i18n::tr;
use openecraft_import::jet::{Database, Row};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The pages (their row in `Content`) with their drawing.
pub type Contents = Vec<(Row, Vec<u8>)>;

/// A value as text, empty where there is none.
pub fn text(row: &Row, column: &str) -> String {
    match row.get(column) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    }
}

/// A number, 0 where there is none.
pub fn number(row: &Row, column: &str) -> i64 {
    match row.get(column) {
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        Some(v) => v.as_i64().or_else(|| v.as_f64().map(|n| n as i64)).unwrap_or(0),
        None => 0,
    }
}

pub struct Tables {
    pub contents: Contents,
    pub components: BTreeMap<i64, Row>,
    pub connections: BTreeMap<i64, Row>,
    pub targets: Vec<Row>,
    pub locations: HashMap<i64, Row>,
    pub drawing_types: HashMap<i64, Row>,
    pub object_names: HashMap<i64, String>,
    pub signals: Vec<Row>,
    /// Descriptions of the types of devices.
    pub types: Vec<Row>,
    pub suppliers: HashMap<i64, String>,
    pub goods_groups: HashMap<i64, String>,
    /// Properties of the types: the program knows their names, the project their numbers.
    pub type_properties: Vec<Row>,
    /// The parts assemblies consist of.
    pub assemblies: Vec<Row>,
    /// Texts of the project by their number.
    pub project_texts: BTreeMap<i64, String>,
    /// Numbers of the texts of pages and projects.
    pub text_ids: HashSet<i64>,
    /// Texts of the pages, devices and connection points.
    pub page_texts: HashMap<i64, BTreeMap<i64, String>>,
    pub component_texts: HashMap<i64, BTreeMap<i64, String>>,
    pub connection_texts: HashMap<i64, BTreeMap<i64, String>>,
    /// Rows that could not be read, by their table.
    pub unread: Vec<(String, usize)>,
}

impl Tables {
    pub fn read(data: &[u8]) -> Result<Tables, String> {
        let db = Database::open(data)?;
        let mut unread = Vec::new();
        let mut rows = |name: &str| -> Result<Vec<Row>, String> {
            let (rows, lost) = db.table(name)?.unwrap_or_default();
            if lost > 0 {
                unread.push((name.to_owned(), lost));
            }
            Ok(rows)
        };
        fn by<K: std::hash::Hash + Eq, V>(rows: Vec<Row>, key: impl Fn(&Row) -> K, value: impl Fn(Row) -> V) -> HashMap<K, V> {
            rows.into_iter().map(|r| (key(&r), value(r))).collect()
        }
        let counter = |r: &Row| number(r, "Counter");
        let mut texts = |table: &str, of: &str| -> Result<HashMap<i64, BTreeMap<i64, String>>, String> {
            let mut out: HashMap<i64, BTreeMap<i64, String>> = HashMap::new();
            for r in rows(table)? {
                let t = text(&r, "Text");
                if !t.trim().is_empty() {
                    out.entry(number(&r, of)).or_default().insert(number(&r, "TextId"), t);
                }
            }
            Ok(out)
        };
        let page_texts = texts("ContentText", "PageCounter")?;
        let component_texts = texts("ComponentText", "ComponentCounter")?;
        let connection_texts = texts("ConnectionText", "ConnectionCounter")?;
        let project_texts = texts("ProjectText", "")?.remove(&0).unwrap_or_default();
        let mut object_names = HashMap::new();
        for r in rows("ObjectTypes")? {
            object_names.entry(number(&r, "ObjectId")).or_insert_with(|| text(&r, "ObjectDescription_en-GB"));
        }
        let tables = Tables {
            contents: db.table_with_data("Content", "DrawingObject")?,
            components: by(rows("Component")?, counter, |r| r).into_iter().collect(),
            connections: by(rows("Connection")?, counter, |r| r).into_iter().collect(),
            targets: rows("ConnectionTarget")?,
            locations: by(rows("DeviceLocation")?, counter, |r| r),
            drawing_types: by(rows("DrawingTypes")?.into_iter().filter(|r| r.get("DrawingTypeId").is_some_and(|v| !v.is_null())).collect(), |r| number(r, "DrawingTypeId"), |r| r),
            object_names,
            signals: rows("SignalTypes")?,
            types: rows("_Types")?,
            suppliers: by(rows("_Supplier")?, counter, |r| text(&r, "Name").trim().to_owned()),
            goods_groups: by(rows("_GoodsGroup")?, counter, |r| text(&r, "Group").trim().to_owned()),
            type_properties: rows("_TypeProperties")?,
            assemblies: rows("AllTypes")?,
            project_texts,
            text_ids: rows("TextIds")?.iter().map(|r| number(r, "TextId")).collect(),
            page_texts,
            component_texts,
            connection_texts,
            unread,
        };
        if tables.contents.is_empty() {
            return Err(tr("no pages: not a project of SEE Electrical").into());
        }
        Ok(tables)
    }

    pub fn component_text(&self, component: i64, id: i64) -> &str {
        self.component_texts.get(&component).and_then(|t| t.get(&id)).map_or("", String::as_str)
    }

    pub fn connection_text(&self, connection: i64, id: i64) -> &str {
        self.connection_texts.get(&connection).and_then(|t| t.get(&id)).map_or("", |t| t.trim())
    }

    /// Function and location (`=A1+S1`) of a row of `DeviceLocation`.
    pub fn location(&self, counter: i64) -> String {
        let Some(r) = self.locations.get(&counter) else { return String::new() };
        if r.contains_key("FullDevLoc") { text(r, "FullDevLoc") } else { text(r, "Device") + &text(r, "Location") }
    }

    /// The whole tag of a device by the name in one of its columns. A name with `#` in front is one the program gave
    /// something without a tag.
    pub fn tag_by(&self, component: i64, column: &str) -> String {
        let Some(c) = self.components.get(&component) else { return String::new() };
        let name = text(c, column);
        if name.trim().is_empty() || name.starts_with('#') {
            return String::new();
        }
        let before = self.location(number(c, "DeviceLocationCounter"));
        let sign = if before.is_empty() || name.starts_with(['-', '=', '+']) { "" } else { "-" };
        before + sign + &name
    }

    pub fn tag(&self, component: i64) -> String {
        self.tag_by(component, "Name")
    }

    /// The tag of a device, or its number where it has none.
    pub fn called(&self, component: i64) -> String {
        Some(self.tag(component)).filter(|t| !t.is_empty()).unwrap_or_else(|| format!("device {component}"))
    }

    /// The name of a connection point, or `Err` with a name for it (its number) where the source gives none.
    pub fn pin_name(&self, connection: &Row) -> Result<String, String> {
        let name = text(connection, "ConnectionText").trim().to_owned();
        if name.is_empty() { Err((number(connection, "ConnectionNumber") + 1).to_string()) } else { Ok(name) }
    }
}
