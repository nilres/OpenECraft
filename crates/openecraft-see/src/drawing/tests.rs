use super::*;

#[derive(Default)]
struct Writer {
    out: Vec<u8>,
    /// Objects and classes so far.
    known: u16,
    classes: Vec<(String, u16)>,
}

impl Writer {
    fn put(&mut self, bytes: &[u8]) -> &mut Self {
        self.out.extend(bytes);
        self
    }

    fn real(&mut self, values: &[f64]) -> &mut Self {
        values.iter().for_each(|v| self.out.extend(v.to_le_bytes()));
        self
    }

    fn class(&mut self, name: &str) -> &mut Self {
        if let Some(c) = self.classes.iter().find(|c| c.0 == name) {
            self.out.extend((c.1 | 0x8000).to_le_bytes());
        } else {
            self.put(&[0xff, 0xff, 0x20, 0]).put(&(name.len() as u16).to_le_bytes()).put(name.as_bytes());
            self.known += 1;
            self.classes.push((name.into(), self.known));
        }
        self.known += 1;
        self
    }

    fn list(&mut self, n: u16) -> &mut Self {
        self.class("CDataCollection").put(&n.to_le_bytes())
    }

    fn keyed(&mut self, key: u32) -> &mut Self {
        self.class("CData").put(&key.to_le_bytes())
    }

    /// Layer 1, scale 1, of component 7, and the width of the pen.
    fn head(&mut self) -> &mut Self {
        self.put(&[1, 0]).real(&[1.0]).put(&[0, 7, 0, 25, 0])
    }

    /// No children.
    fn end(&mut self) -> &mut Self {
        self.put(&[0; 2 + 4])
    }

    fn line(&mut self) -> &mut Self {
        self.class("CDrawObjLine").head().put(&[0; 4]).real(&[1.0, 2.0, 3.0, 4.0]).end()
    }
}

fn page() -> Vec<u8> {
    let mut w = Writer::default();
    w.put(&[0; HEADER]).list(2);
    // A group in a group, and a symbol with a connection point.
    w.keyed(6).list(1).keyed(400_602).line();
    w.keyed(16000).class("CDrawObjSymbol").head().put(b"\x01T").real(&[10.0, 20.0]).list(1);
    w.class("CDrawObjConnection").head().put(&[0; 16]).real(&[10.0, 25.0, 1.0]).put(&[42, 0, 0, 0]).put(b"\xff\xfe\xff\x01\xac\x20").end();
    w.put(&[0; 4]);
    w.class("CPropertyList").put(&[1, 0]).class("CPropertyLong").put(&[0; 8]).put(&20002u32.to_le_bytes()).put(&420i32.to_le_bytes()).put(&[0; 8]);
    w.out
}

#[test]
fn groups_symbols_and_settings_are_read() {
    let d = read(&page()).unwrap();
    let [line, symbol] = &d.objects[..] else { panic!("{d:?}") };
    assert_eq!((line.key, &line.kind), (Some(400_602), &Kind::Line { pen: Pen { width: 25, style: 7, colour: 0 }, points: [[1.0, 2.0], [3.0, 4.0]] }));
    assert_eq!((symbol.key, symbol.component, &symbol.kind), (Some(16000), 7, &Kind::Symbol { name: "T".into(), at: [10.0, 20.0] }));
    assert_eq!(symbol.children[0].kind, Kind::Connection { at: [10.0, 25.0], counter: 42, name: "€".into() });
    assert_eq!(d.setting(20002), Some(420.0));
}

#[test]
fn a_page_cut_short_or_of_an_unknown_class_is_an_error() {
    let page = page();
    // (Between two of its lists it could end.)
    let whole: Vec<usize> = (HEADER + 3..page.len()).filter(|&n| read(&page[..n]).is_ok()).collect();
    assert_eq!(whole.len(), 1, "{whole:?}");
    let at = page.windows(8).position(|w| w == b"CDrawObj").unwrap();
    let other = [&page[..at], b"X", &page[at + 1..]].concat();
    assert!(matches!(read(&other), Err(Error::Broken(why)) if why.contains("not known")));
}

#[test]
fn a_field_without_a_drawing_says_what_it_is() {
    assert_eq!(read(&[]).unwrap_err(), Error::Other(Other::Empty));
    assert_eq!(read(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1").unwrap_err(), Error::Other(Other::Document));
}
