//! Lists the tables of an EPLAN project (`.zw1` or `.edb` folder) with their records and the fields reading stopped at:
//! `cargo run --release -p openecraft-eplan-db --example tables -- <path>`. It prints numbers only, nothing of the content.

use openecraft_eplan_db::{databases, Database, Files};
use std::collections::BTreeMap;

fn main() -> Result<(), String> {
    let path = std::env::args().nth(1).ok_or("give the path of a .zw1 file or an .edb folder")?;
    let path = std::path::Path::new(&path);
    let files = if path.is_dir() { Files::from_folder(path)? } else { Files::from_backup(&std::fs::read(path).map_err(|e| e.to_string())?)? };
    println!("version {}", files.version().unwrap_or_else(|| "not given".into()));
    for folder in databases(&files) {
        let db = Database::open(&files, &folder).map_err(|e| format!("{folder}: {e}"))?;
        for (name, count) in db.tables()? {
            let started = std::time::Instant::now();
            let records = db.records(&name)?;
            let mut stops: BTreeMap<(u16, Option<u8>), usize> = BTreeMap::new();
            for s in records.iter().filter_map(|r| r.stopped.as_ref()) {
                *stops.entry((s.field, s.kind)).or_default() += 1;
            }
            let fields: usize = records.iter().map(|r| r.fields.len()).sum();
            println!("{folder:30} {name:18} {count:7} records {fields:9} fields, stopped {stops:?}, {} ms", started.elapsed().as_millis());
        }
    }
    Ok(())
}
