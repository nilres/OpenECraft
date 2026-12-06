//! Hidden, permanent ids of the objects of a project (ADR 0001): a 64-bit integer
//! `client × 2^47 + counter`, a 16-bit client number in the high bits and a 47-bit
//! counter. A local install is client 0, so its ids are 1, 2, 3 and so on; a user,
//! device, agent or branch that joins a shared project takes the lowest unused number of
//! the project's client table ([`Clients`]) and keeps it, so offline edits never collide.
//! A working copy of a project folder takes a number of its own
//! ([`crate::working_copy`]).
//! The objects of a project and its devices: [`crate::identity`]. Names (device tags, page names, cable tags) stay the readable identity and may
//! change; the id of an object does not.

use openecraft_i18n::tr;
use serde::{Deserialize, Serialize};

/// Bits of the counter; the client number sits above them.
pub const CLIENT_SHIFT: u32 = 47;
/// Largest counter of a client.
pub const COUNTER_MAX: u64 = (1 << CLIENT_SHIFT) - 1;

/// The id of the `counter`-th object of `client`.
pub fn make(client: u16, counter: u64) -> u64 {
    (u64::from(client) << CLIENT_SHIFT) | (counter & COUNTER_MAX)
}

/// The client that created an object.
pub fn client_of(id: u64) -> u16 {
    (id >> CLIENT_SHIFT) as u16
}

/// The counter part of an id.
pub fn counter_of(id: u64) -> u64 {
    id & COUNTER_MAX
}

/// Who a client number stands for.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Client {
    pub number: u16,
    /// Always written: versions before 3.28 need it to read the table.
    #[serde(default)]
    pub name: String,
    /// The computer of a working copy that took the number ([`crate::working_copy`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub computer: String,
}

/// The client table of a project: every number in use and who has it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Clients(pub Vec<Client>);

impl Default for Clients {
    /// The local install, client 0.
    fn default() -> Self {
        Clients(vec![Client { number: 0, name: "local".into(), computer: String::new() }])
    }
}

impl Clients {
    pub fn get(&self, number: u16) -> Option<&Client> {
        self.0.iter().find(|c| c.number == number)
    }

    /// The client a computer took.
    pub fn of_computer(&self, computer: &str) -> Option<&Client> {
        self.0.iter().find(|c| !c.computer.is_empty() && c.computer == computer)
    }

    /// Gives `name` the lowest unused number, so that the high numbers working copies
    /// pick at random do not fill the table.
    pub fn join(&mut self, name: &str) -> Result<u16, String> {
        let number = (0..=u16::MAX).find(|n| self.get(*n).is_none()).ok_or_else(|| tr("The client table is full"))?;
        self.add(Client { number, name: name.into(), computer: String::new() });
        Ok(number)
    }

    /// Puts `client` in the table, which stays sorted by number; one of the same number
    /// is replaced.
    pub fn add(&mut self, client: Client) {
        match self.0.binary_search_by_key(&client.number, |c| c.number) {
            Ok(at) => self.0[at] = client,
            Err(at) => self.0.insert(at, client),
        }
    }
}

#[cfg(test)]
mod tests;
