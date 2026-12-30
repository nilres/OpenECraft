//! Contacts of a PLC card as channels of it.

use crate::Reader;
use openecraft_core::symbols::PlcChannelDef;
use openecraft_import::model::{LossKind, Placement};

const INPUTS: [&str; 6] = ["entree", "input", "eingang", "di", "ai", "f-di"];
const OUTPUTS: [&str; 7] = ["sortie", "output", "ausgang", "dq", "do", "ao", "aq"];
const DATA_TYPES: [&str; 7] = ["BOOL", "BYTE", "WORD", "DWORD", "INT", "DINT", "REAL"];

/// Whether the text of a kind names an input, and whether an analog one (`Entrée digitale`, `AQ`).
fn kind(text: &str) -> (Option<bool>, bool) {
    let plain = text.to_lowercase().replace(['é', 'è', 'ê'], "e");
    let word = plain.split_whitespace().next().unwrap_or("");
    let input = if INPUTS.contains(&word) { Some(true) } else { (OUTPUTS.contains(&word) || word == "f-dq").then_some(false) };
    (input, plain.contains("analog") || matches!(word, "ai" | "ao" | "aq"))
}

impl Reader<'_> {
    pub(crate) fn channel_kind(&self, i: usize) -> PlcChannelDef {
        let e = &self.file.elements[i];
        let (input, analog) = kind(e.info("plc_type"));
        PlcChannelDef { key: "K1".into(), index: 0, input, analog, data_type: String::new(), designation: String::new(), pins: (0..e.points()).collect(), signal_pin: self.signal(i) }
    }

    /// The point of the signal, where the card names one connection point for the channel and one of the element has
    /// that name. Of several the file does not say which it is.
    fn signal(&self, i: usize) -> Option<usize> {
        let [label] = self.masters(i).find_map(|m| self.file.group(i, m))? else { return None };
        let names = self.point_names(i);
        let mut found = names.iter().enumerate().filter(|(_, n)| *n == label);
        found.next().filter(|_| found.next().is_none()).map(|(k, _)| k)
    }

    /// The address and the data of a channel. An address of a card drawn once more shows the same channel.
    pub(crate) fn channel(&mut self, i: usize, out: &mut Placement) {
        let file = self.file;
        let e = &file.elements[i];
        let (address, comment, text) = (e.info("plc_address"), e.info("plc_comment"), e.info("plc_type"));
        let kind = kind(text);
        out.label = address.to_owned();
        if !address.is_empty() {
            let of = (self.cards[&i].clone(), address.to_owned());
            match self.channels.get(&of).copied() {
                Some(_) if self.wired.contains(&i) => self.at(LossKind::Different, "PLC channel drawn twice with wires at both: a function of its own", i),
                Some(first) => {
                    let of = &file.elements[first];
                    let first_kind = self::kind(of.info("plc_type"));
                    out.shows.clone_from(&of.key);
                    if (!comment.is_empty() && comment != of.info("plc_comment")) || (kind.0.is_some() && first_kind.0.is_some() && kind != first_kind) {
                        self.at(LossKind::Different, "PLC channel drawn twice with another comment or kind: those of the first kept", i);
                    }
                    return;
                }
                None => {
                    self.channels.insert(of, i);
                }
            }
        }
        let mut set = |key: &str, value: &str| {
            if !value.is_empty() {
                out.values.insert(key.into(), value.into());
            }
        };
        set("function.plc_address[1]", address);
        set("function.plc_comment[1]", comment);
        let data_type = text.to_uppercase();
        let known = DATA_TYPES.contains(&data_type.as_str());
        set(if known { "function.plc_data_type[1]" } else { "import.qet.plc_type" }, if known { &data_type } else { text });
        for key in ["plc_tc", "plc_t1", "plc_t2", "plc_function"] {
            set(&format!("import.qet.{key}"), e.info(key));
        }
        if address.is_empty() {
            self.at(LossKind::Missing, "PLC channel without an address", i);
        }
        if kind.0.is_none() {
            self.at(LossKind::Missing, "PLC channel of a kind that is neither input nor output", i);
        }
    }
}
