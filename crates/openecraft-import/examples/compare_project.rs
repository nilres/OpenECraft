//! Writes the project of a dumped source and one read again, to compare them: `compare_project <source.json> <project.json> <out>`.
use openecraft_core::model::Project;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let read = |i: usize| std::fs::read_to_string(&args[i]).unwrap();
    let source: openecraft_import::model::Source = serde_json::from_str(&read(0)).unwrap();
    let expected: Project = serde_json::from_str(&read(1)).unwrap();
    let start = std::time::Instant::now();
    let (got, counts) = openecraft_import::output::project(&source).unwrap();
    println!("{} pages in {:?} {counts:?}", got.pages.len(), start.elapsed());
    std::fs::write(format!("{}.py.json", args[2]), serde_json::to_string(&expected).unwrap()).unwrap();
    std::fs::write(format!("{}.rs.json", args[2]), serde_json::to_string(&got).unwrap()).unwrap();
}
