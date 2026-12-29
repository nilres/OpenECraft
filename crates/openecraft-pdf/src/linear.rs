//! A finished document in the order of fast web view (linearized, ISO 32000-2 Annex F): what the first page needs
//! stands at the front of the file, and tables of hints say where every other page is, so that a viewer shows a page
//! of a file on a web server without loading the whole of it.

use lopdf::encryption::encrypt_object;
use lopdf::{dictionary, Dictionary, Document, EncryptionState, Object, ObjectId, Stream, Writer};
use std::collections::{HashMap, HashSet};

/// Keys of the catalog a viewer needs to open the document.
const OPENING: [&[u8]; 5] = [b"ViewerPreferences", b"PageMode", b"Threads", b"OpenAction", b"AcroForm"];

/// The length of the first object, which is written when everything else has its place.
const PARAMETERS: usize = 200;

/// The objects of the document by the part of the file they stand in, named as in the standard.
#[derive(Default)]
struct Parts {
    /// 4: the catalog and what opening the document takes.
    opening: Vec<ObjectId>,
    /// 6: the first page with all it uses, the page itself first; then the bookmarks when they open with the document.
    first: Vec<ObjectId>,
    /// How many of `first` are bookmarks, at its end.
    bookmarks: usize,
    /// 7: what only one page uses, for every page after the first; the page itself first.
    pages: Vec<Vec<ObjectId>>,
    /// 8: what several pages use, but not the first.
    shared: Vec<ObjectId>,
    /// 9: the rest.
    rest: Vec<ObjectId>,
    /// The objects of `first` and `shared` every page after the first uses, as numbers in the two lists together.
    uses: Vec<Vec<usize>>,
}

/// The references in `object`, those of the key `skip` of a dictionary left out.
fn references(object: &Object, skip: &[&[u8]], out: &mut Vec<ObjectId>) {
    let of_dictionary = |d: &Dictionary, out: &mut Vec<ObjectId>| d.iter().filter(|(key, _)| !skip.contains(&key.as_slice())).for_each(|(_, value)| references(value, &[], out));
    match object {
        Object::Reference(id) => out.push(*id),
        Object::Array(items) => items.iter().for_each(|item| references(item, &[], out)),
        Object::Dictionary(d) => of_dictionary(d, out),
        Object::Stream(s) => of_dictionary(&s.dict, out),
        _ => {}
    }
}

/// The objects reached from `start`, each once and in the order met; the pages and their tree (`stop`) are not entered.
fn reached(doc: &Document, start: Vec<ObjectId>, stop: &HashSet<ObjectId>) -> Vec<ObjectId> {
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    let mut open: std::collections::VecDeque<ObjectId> = start.into();
    while let Some(id) = open.pop_front() {
        let Some(object) = doc.objects.get(&id).filter(|_| !stop.contains(&id)) else { continue };
        if seen.insert(id) {
            out.push(id);
            let mut next = Vec::new();
            references(object, &[], &mut next);
            open.extend(next);
        }
    }
    out
}

impl Parts {
    fn of(doc: &Document) -> Result<Parts, lopdf::Error> {
        let root = doc.trailer.get(b"Root")?.as_reference()?;
        let catalog = doc.get_dictionary(root)?;
        let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
        let mut stop: HashSet<ObjectId> = pages.iter().copied().collect();
        stop.extend(doc.objects.iter().filter(|(_, o)| o.as_dict().is_ok_and(|d| d.has_type(b"Pages"))).map(|(id, _)| *id));
        stop.insert(root);
        let below = |keys: &[&[u8]]| {
            let mut out = Vec::new();
            keys.iter().filter_map(|key| catalog.get(key).ok()).for_each(|o| references(o, &[], &mut out));
            reached(doc, out, &stop)
        };
        let mut parts = Parts { opening: vec![root], ..Parts::default() };
        parts.opening.extend(doc.trailer.get(b"Encrypt").and_then(Object::as_reference));
        parts.opening.extend(below(&OPENING));
        let mut placed: HashSet<ObjectId> = parts.opening.iter().copied().collect();
        let mut bookmarks = below(&[b"Outlines"]);
        bookmarks.retain(|id| placed.insert(*id));
        // What the catalog reaches beside the pages is no page's own.
        let mut others = Vec::new();
        references(&Object::Dictionary(catalog.clone()), &[b"Pages"], &mut others);
        let others: HashSet<ObjectId> = reached(doc, others, &stop).into_iter().collect();

        let used: Vec<Vec<ObjectId>> = pages.iter().map(|&page| {
            let mut next = Vec::new();
            doc.objects.get(&page).into_iter().for_each(|o| references(o, &[b"Parent"], &mut next));
            let mut all = vec![page];
            all.extend(reached(doc, next, &stop));
            all.retain(|id| !placed.contains(id));
            all
        }).collect();
        let mut users: HashMap<ObjectId, usize> = HashMap::new();
        used.iter().flatten().for_each(|id| *users.entry(*id).or_default() += 1);
        parts.first = used.first().cloned().unwrap_or_default();
        placed.extend(&parts.first);
        if catalog.get(b"PageMode").and_then(Object::as_name).is_ok_and(|mode| mode == b"UseOutlines") {
            parts.bookmarks = bookmarks.len();
            parts.first.append(&mut bookmarks);
        }
        let mut number: HashMap<ObjectId, usize> = parts.first.iter().enumerate().map(|(k, id)| (*id, k)).collect();
        for objects in used.iter().skip(1) {
            let (mut own, mut uses) = (Vec::new(), Vec::new());
            for id in objects {
                if let Some(k) = number.get(id) {
                    uses.push(*k);
                } else if users[id] == 1 {
                    // What the catalog names too (a layer) stands with the rest.
                    own.extend(Some(*id).filter(|id| !others.contains(id)));
                } else {
                    let k = number.len();
                    number.insert(*id, k);
                    parts.shared.push(*id);
                    uses.push(k);
                }
            }
            placed.extend(&own);
            parts.pages.push(own);
            parts.uses.push(uses);
        }
        placed.extend(&parts.shared);
        parts.rest = bookmarks;
        parts.rest.extend(doc.objects.keys().filter(|id| !placed.contains(id)));
        Ok(parts)
    }

    /// The objects of the second half of the file, in their order.
    fn second_half(&self) -> impl Iterator<Item = &ObjectId> {
        self.pages.iter().flatten().chain(&self.shared).chain(&self.rest)
    }
}

/// Numbers of any width in bits, the highest bit first.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    used: u32,
}

impl Bits {
    fn put(&mut self, value: usize, width: u32) {
        for bit in (0..width).rev() {
            if self.used == 0 {
                self.bytes.push(0);
            }
            if let Some(last) = self.bytes.last_mut() {
                *last |= ((value >> bit & 1) as u8) << (7 - self.used);
            }
            self.used = (self.used + 1) % 8;
        }
    }

    /// One column of a table; every column starts at a byte.
    fn column(&mut self, values: impl IntoIterator<Item = usize>, width: u32) {
        values.into_iter().for_each(|value| self.put(value, width));
        self.used = 0;
    }
}

/// The bits a number up to `most` takes.
fn width(most: usize) -> u32 {
    usize::BITS - most.leading_zeros()
}

fn least_and_width(values: &[usize]) -> (usize, u32) {
    let least = values.iter().copied().min().unwrap_or_default();
    (least, width(values.iter().copied().max().unwrap_or_default() - least))
}

/// The renumbered objects as they stand in the file.
struct Written {
    numbers: HashMap<ObjectId, u32>,
    bytes: HashMap<ObjectId, Vec<u8>>,
}

impl Written {
    fn length(&self, ids: &[ObjectId]) -> usize {
        ids.iter().map(|id| self.bytes[id].len()).sum()
    }

    /// The hint tables; `first` is the place of the first page and `shared` that of the part 8, both without the hints.
    fn hints(&self, parts: &Parts, first: usize, shared: usize) -> (Vec<u8>, Dictionary) {
        let mut out = Bits::default();
        let counts: Vec<usize> = std::iter::once(parts.first.len()).chain(parts.pages.iter().map(Vec::len)).collect();
        let lengths: Vec<usize> = std::iter::once(self.length(&parts.first)).chain(parts.pages.iter().map(|p| self.length(p))).collect();
        // The first page needs no list: it stands whole at the front.
        let uses: Vec<&[usize]> = std::iter::once(&[][..]).chain(parts.uses.iter().map(Vec::as_slice)).collect();
        let ((least_count, count_width), (least_length, length_width)) = (least_and_width(&counts), least_and_width(&lengths));
        let uses_width = width(uses.iter().map(|u| u.len()).max().unwrap_or_default());
        let use_width = width(uses.iter().flat_map(|u| u.iter().copied()).max().unwrap_or_default());
        for (value, width) in [
            (least_count, 32), (first, 32), (count_width as usize, 16), (least_length, 32), (length_width as usize, 16),
            // The contents of a page: from the start of the page over its whole length.
            (0, 32), (0, 16), (least_length, 32), (length_width as usize, 16),
            (uses_width as usize, 16), (use_width as usize, 16), (0, 16), (4, 16),
        ] {
            out.put(value, width);
        }
        out.column(counts.iter().map(|n| n - least_count), count_width);
        out.column(lengths.iter().map(|n| n - least_length), length_width);
        out.column(uses.iter().map(|u| u.len()), uses_width);
        out.column(uses.iter().flat_map(|u| u.iter().copied()), use_width);
        out.column(lengths.iter().map(|n| n - least_length), length_width);

        let mut places = dictionary! { "S" => out.bytes.len() as i64 };
        let sizes: Vec<usize> = parts.first.iter().chain(&parts.shared).map(|id| self.bytes[id].len()).collect();
        let (least, size_width) = least_and_width(&sizes);
        let (number, place) = parts.shared.first().map(|id| (self.numbers[id] as usize, shared)).unwrap_or_default();
        for (value, width) in [(number, 32), (place, 32), (parts.first.len(), 32), (sizes.len(), 32), (0, 16), (least, 32), (size_width as usize, 16)] {
            out.put(value, width);
        }
        out.column(sizes.iter().map(|n| n - least), size_width);
        out.column(sizes.iter().map(|_| 0), 1);

        let bookmarks = &parts.first[parts.first.len() - parts.bookmarks..];
        if let Some(id) = bookmarks.first() {
            places.set("O", out.bytes.len() as i64);
            let length = self.length(bookmarks);
            for value in [self.numbers[id] as usize, first + self.length(&parts.first) - length, bookmarks.len(), length] {
                out.put(value, 32);
            }
        }
        (out.bytes, places)
    }
}

/// `object` with the new numbers of the objects it names; a name of an object the document lacks becomes nothing.
fn renumber(object: &mut Object, numbers: &HashMap<ObjectId, u32>) {
    match object {
        Object::Reference(id) => match numbers.get(id) {
            Some(&number) => *id = (number, 0),
            None => *object = Object::Null,
        },
        Object::Array(items) => items.iter_mut().for_each(|item| renumber(item, numbers)),
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, value)| renumber(value, numbers)),
        Object::Stream(s) => s.dict.iter_mut().for_each(|(_, value)| renumber(value, numbers)),
        _ => {}
    }
}

fn written(number: u32, object: &Object) -> Result<Vec<u8>, lopdf::Error> {
    let mut out = format!("{number} 0 obj\n").into_bytes();
    Writer::write_object(&mut out, object)?;
    out.extend(b"\nendobj\n");
    Ok(out)
}

/// The document in the order of fast web view. `encryption` is that of an encrypted document, whose objects are
/// encrypted already: with AES-256 they do not depend on their numbers.
pub(crate) fn linearized(mut doc: Document, encryption: Option<&EncryptionState>) -> Result<Vec<u8>, String> {
    let failed = |e: lopdf::Error| e.to_string();
    let parts = Parts::of(&doc).map_err(failed)?;
    // The second half has the low numbers, so that each half is one run of its cross reference table.
    let second = parts.second_half().count() as u32;
    let parameters = second + 1;
    let hint = parameters + 1 + parts.opening.len() as u32;
    let numbers: HashMap<ObjectId, u32> = parts.second_half().zip(1..)
        .chain(parts.opening.iter().zip(parameters + 1..))
        .chain(parts.first.iter().zip(hint + 1..))
        .map(|(id, number)| (*id, number))
        .collect();
    let mut bytes = HashMap::with_capacity(numbers.len());
    for (id, mut object) in std::mem::take(&mut doc.objects) {
        renumber(&mut object, &numbers);
        bytes.insert(id, written(numbers[&id], &object).map_err(failed)?);
    }
    let file = Written { numbers, bytes };

    let mut out = format!("%PDF-{}\n", doc.version).into_bytes();
    out.extend([b'%', 0xBF, 0xF7, 0xA2, 0xFE, b'\n']);
    let parameters_at = out.len();
    let first_table_at = parameters_at + PARAMETERS;
    let entries = 2 + parts.opening.len() + parts.first.len();
    let mut trailer = Dictionary::new();
    for key in ["Root", "Info", "ID", "Encrypt"] {
        if let Ok(value) = doc.trailer.get(key.as_bytes()) {
            let mut value = value.clone();
            renumber(&mut value, &file.numbers);
            trailer.set(key, value);
        }
    }
    trailer.set("Size", i64::from(second) + 1 + entries as i64);
    let id = trailer.get(b"ID").ok().cloned();
    // The place of the other table is known last: its room is that of the longest number.
    let table_start = format!("xref\n{parameters} {entries}\n");
    let table_end = |main_table: usize| -> Result<Vec<u8>, String> {
        let mut out = b"trailer\n".to_vec();
        let mut dictionary = Vec::new();
        Writer::write_object(&mut dictionary, &Object::Dictionary(trailer.clone())).map_err(|e| e.to_string())?;
        dictionary.truncate(dictionary.len() - 2);
        out.extend(dictionary);
        out.extend(format!(" /Prev {main_table:<10} >>\nstartxref\n0\n%%EOF\n").bytes());
        Ok(out)
    };
    let opening_at = first_table_at + table_start.len() + 20 * entries + table_end(0)?.len();
    let hint_at = opening_at + file.length(&parts.opening);
    let pages: usize = parts.pages.iter().map(|p| file.length(p)).sum();
    let (table, places) = file.hints(&parts, hint_at, hint_at + file.length(&parts.first) + pages);
    let mut hints = places;
    hints.set("Filter", "FlateDecode");
    let mut stream = Object::Stream(Stream::new(hints, miniz_oxide::deflate::compress_to_vec_zlib(&table, 9)));
    if let Some(state) = encryption {
        encrypt_object(state, (hint, 0), &mut stream).map_err(|e| e.to_string())?;
    }
    let hints = written(hint, &stream).map_err(failed)?;

    let first_at = hint_at + hints.len();
    let first_end = first_at + file.length(&parts.first);
    let main_table_at = first_end + pages + file.length(&parts.shared) + file.length(&parts.rest);
    let table_length = main_table_at + format!("xref\n0 {}", second + 1).len();
    let mut main_table = format!("xref\n0 {}\n0000000000 65535 f \n", second + 1);
    let mut place = first_end;
    for id in parts.second_half() {
        main_table += &format!("{place:010} 00000 n \n");
        place += file.bytes[id].len();
    }
    main_table += "trailer\n<< ";
    let mut end = Vec::new();
    if let Some(id) = &id {
        end.extend(b"/ID ");
        Writer::write_object(&mut end, id).map_err(|e| e.to_string())?;
        end.push(b' ');
    }
    end.extend(format!("/Size {} >>\nstartxref\n{first_table_at}\n%%EOF\n", second + 1).bytes());
    let length = main_table_at + main_table.len() + end.len();

    let first_page = parts.first.first().map(|id| file.numbers[id]).unwrap_or_default();
    let head = format!("{parameters} 0 obj\n<< /Linearized 1 /L {length} /H [ {hint_at} {} ] /O {first_page} /E {first_end} /N {} /T {table_length} >>", hints.len(), parts.pages.len() + 1);
    let end_of_head = "\nendobj\n";
    out.extend(format!("{head:<0$}{end_of_head}", PARAMETERS - end_of_head.len()).bytes());
    out.extend(table_start.bytes());
    let mut entry = |place: usize| out.extend(format!("{place:010} 00000 n \n").bytes());
    entry(parameters_at);
    let mut place = opening_at;
    for id in &parts.opening {
        entry(place);
        place += file.bytes[id].len();
    }
    entry(hint_at);
    let mut place = first_at;
    for id in &parts.first {
        entry(place);
        place += file.bytes[id].len();
    }
    out.extend(table_end(main_table_at)?);
    parts.opening.iter().for_each(|id| out.extend(&file.bytes[id]));
    out.extend(hints);
    parts.first.iter().chain(parts.second_half()).for_each(|id| out.extend(&file.bytes[id]));
    out.extend(main_table.bytes());
    out.extend(end);
    debug_assert_eq!(out.len(), length);
    Ok(out)
}

/// The document `pdf` of [`crate::pdf`] in the order of fast web view.
pub fn fast_web_view(pdf: &str) -> Result<Vec<u8>, String> {
    linearized(Document::load_mem(pdf.as_bytes()).map_err(|e| e.to_string())?, None)
}

#[cfg(test)]
mod tests;
