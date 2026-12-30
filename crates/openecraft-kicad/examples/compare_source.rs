//! Writes the content of a schematic, to compare it: `compare_source <out.json> <root or -> <file.kicad_sch> …`.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let files: Vec<(String, String)> = args[2..].iter().map(|f| (std::path::Path::new(f).file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(f).unwrap())).collect();
    let start = std::time::Instant::now();
    let source = openecraft_kicad::kicad::sch::source(&files, Some(args[1].as_str()).filter(|r| *r != "-"), "Test").unwrap();
    println!("{:?}", start.elapsed());
    std::fs::write(&args[0], serde_json::to_string(&source).unwrap()).unwrap();
}
