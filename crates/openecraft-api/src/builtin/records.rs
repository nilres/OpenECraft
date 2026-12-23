//! Records of plugins (roadmap 2.47): the commands that list and write the records of the kinds plugins declare
//! ([`Registry::record_kind`]).

use super::info;
use crate::params::{optional, param, Args, Kind, Param};
use crate::{coded, Ctx, ErrorKind, Info, Plugin, Registry};
use openecraft_core::model::records::{FieldKind, Record, RecordKind};
use openecraft_core::model::Project;
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

/// The record kinds of the enabled plugins by their key `<plugin>.<name>`.
pub type Kinds = Arc<RwLock<BTreeMap<String, RecordKind>>>;

#[derive(Default)]
pub struct Records {
    kinds: Kinds,
}

impl Records {
    pub fn new(kinds: Kinds) -> Records {
        Records { kinds }
    }
}

impl Plugin for Records {
    fn info(&self) -> Info {
        info("plugin_records", tr_const!("Records of plugins"), tr_const!("Data of kinds that plugins declare, kept in the project"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        let kinds = self.kinds.clone();
        reg.command_ctx(
            "list_record_kinds",
            tr_const!("Lists the kinds of records of the plugins and of the project with their fields, the number of records and whether the plugin is there, without which they cannot be edited"),
            Vec::new(),
            move |ctx, _| list_kinds(ctx.project(), &kinds),
        );
        let kind = |help| optional("kind", Kind::Str, help);
        reg.command_ctx("list_records", tr_const!("Lists the records of plugins in the project"), vec![kind(tr_const!("Only the records of this kind (<plugin>.<name>)"))], list_records);
        let kinds = self.kinds.clone();
        let params: Vec<Param> = vec![
            optional("id", Kind::Int, tr_const!("ID of the record to change; without it a new one is created")),
            kind(tr_const!("Kind of a new record (<plugin>.<name>), see list_record_kinds")),
            param("fields", Kind::Object, tr_const!("The values to set by the name of the field; null removes a value, the others stay")),
        ];
        reg.command_ctx("set_record", tr_const!("Creates a record of a plugin or changes fields of one"), params, move |ctx, a| set_record(ctx, a, &kinds));
        let kinds = self.kinds.clone();
        reg.command_ctx("delete_record", tr_const!("Deletes a record of a plugin"), vec![param("id", Kind::Int, tr_const!("ID of the record"))], move |ctx, a| delete_record(ctx, id_of(a).unwrap_or_default(), &kinds));
        Ok(())
    }
}

/// The ID given; 0, which no record has, for one that cannot be an ID.
fn id_of(a: &Args) -> Option<u64> {
    a.value("id").filter(|v| !v.is_null()).map(|v| v.as_u64().unwrap_or_default())
}

fn find(prj: &Project, id: u64) -> Result<&Record, String> {
    prj.records.get(&id).ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("No record {}", id)))
}

/// The kind `key` of an enabled plugin.
fn declared(kinds: &Kinds, key: &str) -> Result<RecordKind, String> {
    let kinds = kinds.read().map_err(|e| e.to_string())?;
    kinds.get(key).cloned().ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("No plugin declares the record kind {}", key)))
}

fn list_kinds(prj: &Project, kinds: &Kinds) -> Result<Value, String> {
    let known = kinds.read().map_err(|e| e.to_string())?;
    let mut all: BTreeMap<&str, &RecordKind> = prj.record_kinds.iter().map(|(k, v)| (k.as_str(), v)).collect();
    for (key, kind) in known.iter() {
        if all.get(key.as_str()).is_none_or(|p| p.version <= kind.version) {
            all.insert(key, kind);
        }
    }
    let of = |(key, kind): (&str, &RecordKind)| json!({ "kind": key, "definition": kind, "records": prj.records.values().filter(|r| r.kind == key).count(), "plugin": known.contains_key(key) });
    Ok(json!({ "kinds": all.into_iter().map(of).collect::<Vec<_>>() }))
}

fn list_records(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let kind = a.str("kind").filter(|k| !k.is_empty());
    let of = |(id, r): (&u64, &Record)| json!({ "id": id, "kind": r.kind, "fields": r.fields });
    Ok(json!({ "records": ctx.project().records.iter().filter(|(_, r)| kind.is_none_or(|k| r.kind == k)).map(of).collect::<Vec<_>>() }))
}

pub(crate) fn delete_record(ctx: &mut Ctx, id: u64, kinds: &Kinds) -> Result<Value, String> {
    declared(kinds, &find(ctx.project(), id)?.kind)?;
    ctx.edit(|prj| {
        prj.records.remove(&id);
        Ok(json!({ "deleted": id }))
    })
}

pub(crate) fn set_record(ctx: &mut Ctx, a: &Args, kinds: &Kinds) -> Result<Value, String> {
    let id = id_of(a);
    let old = id.map(|id| find(ctx.project(), id).cloned()).transpose()?;
    let asked = a.str("kind").filter(|k| !k.is_empty());
    let key = match (&old, asked) {
        (Some(r), Some(k)) if r.kind != k => return Err(tr_fmt!("Record {} is of the kind {}", id.unwrap_or_default(), r.kind)),
        (Some(r), _) => r.kind.clone(),
        (None, Some(k)) => k.to_string(),
        (None, None) => return Err(tr_fmt!("A new record needs a kind")),
    };
    let declared = declared(kinds, &key)?;
    // The definition of a newer version of the plugin, which someone else has, stays.
    let stored = ctx.project().record_kinds.get(&key);
    let kind = stored.filter(|k| k.version > declared.version).cloned().unwrap_or(declared);
    let empty = Map::new();
    let values = a.value("fields").and_then(Value::as_object).unwrap_or(&empty);
    let mut record = old.unwrap_or_else(|| Record { kind: key.clone(), ..Default::default() });
    for (name, value) in values {
        if value.is_null() {
            record.put(name, None);
            continue;
        }
        let field = kind.fields.get(name).ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("The record kind {} has no field {}", key, name)))?;
        if !fits(ctx.project(), field.kind, value) {
            return Err(coded(ErrorKind::OutOfRange, tr_fmt!("The value {} does not fit the field {}", value, name)));
        }
        record.put(name, Some(value));
    }
    record.merge = kind.fields.iter().filter(|(_, f)| !f.merge.is_default()).map(|(name, f)| (name.clone(), f.merge)).collect();
    ctx.edit(|prj| {
        if prj.record_kinds.get(&key) != Some(&kind) {
            prj.record_kinds.insert(key, kind);
        }
        let id = id.unwrap_or_else(|| prj.new_id());
        let answer = json!({ "id": id, "kind": record.kind, "fields": record.fields });
        prj.records.insert(id, record);
        Ok(answer)
    })
}

/// Whether `value` is one of a field of `kind`; an object must be in the project.
fn fits(prj: &Project, kind: FieldKind, value: &Value) -> bool {
    match kind {
        FieldKind::Text => value.is_string(),
        FieldKind::Number => value.is_number(),
        FieldKind::Flag => value.is_boolean(),
        FieldKind::List => value.as_array().is_some_and(|l| l.iter().all(Value::is_string)),
        FieldKind::Object => value.as_u64().is_some_and(|id| id == 0 || prj.object_ids().contains(&id)),
    }
}

#[cfg(test)]
mod tests;
