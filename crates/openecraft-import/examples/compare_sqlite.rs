//! Writes the tables of a database, to compare them: `compare_sqlite <file> <out.json>`; `<file>-wal` is read with it.
use openecraft_import::sqlite::{Database, Value};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (file, wal) = (std::fs::read(&args[0]).unwrap(), std::fs::read(format!("{}-wal", args[0])).ok());
    let db = Database::open(&file, wal.as_deref()).unwrap();
    let hex = |b: &[u8]| b.iter().map(|c| format!("{c:02x}")).collect::<String>();
    let mut all = serde_json::Map::new();
    for name in db.tables() {
        let v = match db.table(name) {
            Err(e) => serde_json::json!(e),
            Ok(t) => {
                let t = t.unwrap();
                let rows: Vec<Vec<serde_json::Value>> = t.rows.iter().map(|r| r.iter().map(|v| match v {
                    Value::Null => serde_json::Value::Null,
                    Value::Integer(i) => (*i).into(),
                    Value::Real(f) => serde_json::json!({ "r": f }),
                    Value::Text(b) => format!("t{}", hex(b)).into(),
                    Value::Blob(b) => format!("b{}", hex(b)).into(),
                }).collect()).collect();
                serde_json::json!([t.columns, rows])
            }
        };
        all.insert(name.into(), v);
    }
    std::fs::write(&args[1], serde_json::to_string(&all).unwrap()).unwrap();
}
