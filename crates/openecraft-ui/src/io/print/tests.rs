use super::*;

#[test]
fn a_page_fills_the_printable_area_in_the_middle() {
    // A4 portrait on a portrait area of 2:3.
    let placed = place((210.0, 297.0), (2000, 3000));
    assert!(!placed.turned);
    assert_eq!(placed.height, 3000.min((297.0 * 2000.0 / 210.0) as i32));
    assert_eq!(placed.x, (2000 - placed.width) / 2);
    assert_eq!(placed.y, (3000 - placed.height) / 2);
    assert!(placed.width <= 2000 && placed.height <= 3000);
}

#[test]
fn a_landscape_page_is_turned_on_portrait_paper_and_not_on_landscape_paper() {
    let portrait = place((420.0, 297.0), (4800, 6800));
    assert!(portrait.turned);
    // Turned, the long side of the page runs down the paper.
    assert!(portrait.height > portrait.width);
    assert!(portrait.height <= 6800 && portrait.width <= 4800);
    let landscape = place((420.0, 297.0), (6800, 4800));
    assert!(!landscape.turned);
    assert!(landscape.width > landscape.height);
    // A square page is never turned.
    assert!(!place((100.0, 100.0), (1000, 2000)).turned);
}

#[test]
fn the_ranges_of_the_dialog_name_the_pages_to_print() {
    assert_eq!(chosen(4, &[], None), vec![0, 1, 2, 3]);
    assert_eq!(chosen(5, &[(1, 2), (4, 9)], None), vec![0, 1, 3, 4]);
    assert_eq!(chosen(5, &[(3, 2)], None), vec![1, 2]);
    assert_eq!(chosen(5, &[(1, 2)], Some(3)), vec![3]);
    assert_eq!(chosen(2, &[], Some(5)), Vec::<usize>::new());
    assert_eq!(chosen(3, &[(0, 0)], None), Vec::<usize>::new());
}

#[test]
fn the_texts_of_a_page_have_a_font() {
    let fonts = fonts();
    let family = fonts.family_name(&usvg::fontdb::Family::SansSerif).to_string();
    assert!(fonts.faces().any(|f| f.families.iter().any(|(n, _)| *n == family)), "{family}");
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40mm\" height=\"10mm\" viewBox=\"0 0 40 10\" font-family=\"Arial, Helvetica, sans-serif\">\
               <text x=\"1\" y=\"8\" font-size=\"8\">-X1</text></svg>";
    let tree = tree(svg, fonts).unwrap();
    assert!(tree.root().abs_bounding_box().unwrap().width() > 10.0, "the text is laid out");
}

#[test]
fn why_a_print_beside_the_window_failed_is_reported_from_its_thread() {
    let (told, heard) = std::sync::mpsc::channel();
    let told = std::sync::Mutex::new(told);
    let here = std::thread::current().id();
    let report: Report = std::sync::Arc::new(move |e| told.lock().unwrap().send((std::thread::current().id(), e)).unwrap());
    beside(report.clone(), || Ok(())).unwrap();
    beside(report, || Err("no paper".into())).unwrap();
    let (thread, why) = heard.recv().unwrap();
    assert!(thread != here && why == "no paper");
    assert!(heard.recv().is_err(), "nothing of the one that went well");
}
