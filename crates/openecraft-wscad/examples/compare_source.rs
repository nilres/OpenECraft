//! Writes the content of a project archive, to compare it: `compare_source <file.zip> <out.json>`.
use openecraft_wscad::{container, project, source};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bytes = std::fs::read(&args[0]).unwrap();
    let start = std::time::Instant::now();
    let read = if container::is_container(&bytes) { project::read_page(&bytes, &args[0]) } else { project::read(&project::Files::of_project(openecraft_base::zip::read_zip(&bytes).unwrap()).unwrap()) }.unwrap();
    let src = source::source(read, "Test");
    println!("{:?}", start.elapsed());
    std::fs::write(&args[1], serde_json::to_string(&src).unwrap()).unwrap();
}
