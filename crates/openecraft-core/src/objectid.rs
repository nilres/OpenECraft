//! Hidden, permanent ids of the objects of a project (ADR 0001): a 64-bit integer
//! `client × 2^47 + counter`, a 16-bit client number in the high bits and a 47-bit
//! counter. A local install is client 0, so its ids are 1, 2, 3 and so on; a user,
//! device, agent or branch that joins a shared project takes the next number of the
//! project's client table ([`Clients`]) and keeps it, so offline edits never collide.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Client {
    pub number: u16,
    pub name: String,
}

/// The client table of a project: every number in use and who has it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Clients(pub Vec<Client>);

impl Default for Clients {
    /// The local install, client 0.
    fn default() -> Self {
        Clients(vec![Client { number: 0, name: "local".into() }])
    }
}

impl Clients {
    pub fn get(&self, number: u16) -> Option<&Client> {
        self.0.iter().find(|c| c.number == number)
    }

    /// Gives `name` the next free number.
    pub fn join(&mut self, name: &str) -> Result<u16, String> {
        let number = match self.0.iter().map(|c| c.number).max() {
            Some(u16::MAX) => return Err(tr("The client table is full").into()),
            Some(n) => n + 1,
            None => 0,
        };
        self.0.push(Client { number, name: name.into() });
        Ok(number)
    }
}

#[cfg(test)]
mod tests;
