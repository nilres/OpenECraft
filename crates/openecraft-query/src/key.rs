//! Keys of inputs and queries: a fixed hash (FNV-1a, 64 bit), never `DefaultHasher`,
//! so a key is the same on every machine and in every build.

/// The FNV-1a hasher.
pub struct Fnv(u64);

impl Fnv {
    pub fn new() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    pub fn bytes(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    pub fn finish(&self) -> u64 {
        self.0
    }
}

impl Default for Fnv {
    fn default() -> Self {
        Self::new()
    }
}

/// An argument of a query or input with a hash that does not depend on the machine.
pub trait StableKey {
    fn feed(&self, h: &mut Fnv);
}

impl StableKey for u64 {
    fn feed(&self, h: &mut Fnv) {
        h.bytes(&self.to_le_bytes());
    }
}

impl StableKey for u32 {
    fn feed(&self, h: &mut Fnv) {
        h.bytes(&self.to_le_bytes());
    }
}

impl StableKey for () {
    fn feed(&self, _: &mut Fnv) {}
}

impl StableKey for str {
    fn feed(&self, h: &mut Fnv) {
        h.bytes(self.as_bytes());
        h.bytes(&[0xff]);
    }
}

impl StableKey for String {
    fn feed(&self, h: &mut Fnv) {
        self.as_str().feed(h);
    }
}

impl<A: StableKey, B: StableKey> StableKey for (A, B) {
    fn feed(&self, h: &mut Fnv) {
        self.0.feed(h);
        self.1.feed(h);
    }
}

/// The identity of an input or a query with its argument.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Key(pub u64);

impl Key {
    pub fn new<A: StableKey + ?Sized>(name: &str, arg: &A) -> Key {
        let mut h = Fnv::new();
        name.feed(&mut h);
        arg.feed(&mut h);
        Key(h.finish())
    }
}

#[cfg(test)]
mod tests;
