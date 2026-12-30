//! Writes the graphics of the page files of a folder, to compare them: `compare_graphics <folder> <out.json>`.
use openecraft_base::xml::{self, Element};
use openecraft_wscad::{container, graphics};

fn symbols<'a>(e: &'a Element, out: &mut Vec<&'a Element>) {
    for c in &e.children {
        if c.name == "SL" {
            out.push(c);
        }
        symbols(c, out);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut files: Vec<_> = std::fs::read_dir(&args[0]).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    let mut all = serde_json::Map::new();
    for f in files {
        let Ok(data) = std::fs::read(&f) else { continue };
        if !container::is_container(&data) {
            continue;
        }
        let Ok(Ok(root)) = container::content(&data).map(|t| xml::parse(&t)) else { continue };
        let mut found = Vec::new();
        symbols(&root, &mut found);
        let mut counts = graphics::Counts::new();
        let mut templates = Vec::new();
        for t in root.descendants("Template") {
            templates.push(graphics::template(Some(t), "", &mut counts));
        }
        let page: Vec<_> = std::iter::once(&root).chain(root.children.iter()).map(|e| graphics::shapes(e, (0.0, 0.0), graphics::ON_PAGE, &mut Default::default())).collect();
        let symbols: Vec<_> = found.iter().map(|s| (graphics::symbol_shapes(s, &mut counts), graphics::symbol_texts(s, "=A1+ST"), graphics::pins(s))).collect();
        all.insert(f.file_name().unwrap().to_string_lossy().into(), serde_json::json!({ "symbols": symbols, "templates": templates, "page": page }));
    }
    std::fs::write(&args[1], serde_json::to_string(&all).unwrap()).unwrap();
}
