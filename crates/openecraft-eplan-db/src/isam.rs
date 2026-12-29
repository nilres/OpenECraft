//! Tables in the C-ISAM format: the index file says the length of a record, the data file holds them one behind the other,
//! each with a mark behind it whether it is in use. The numbers in both are big endian.

/// The first two bytes of an index file.
const MAGIC: [u8; 2] = [0xFE, 0x53];
/// The mark of a record in use; a deleted one has 0 and still holds what it was.
const USED: u8 = 0x0A;

pub struct Table<'a> {
    data: &'a [u8],
    record: usize,
    stride: usize,
}

impl<'a> Table<'a> {
    /// The table of an index and a data file; none if they do not belong together.
    pub fn read(index: &[u8], data: &'a [u8]) -> Option<Table<'a>> {
        if index.get(..2)? != MAGIC {
            return None;
        }
        let record = usize::from(u16::from_be_bytes(index.get(13..15)?.try_into().ok()?));
        let slots = u32::from_be_bytes(index.get(33..37)?.try_into().ok()?) as usize;
        if record < 10 {
            return None;
        }
        // A table never used has a data file of one byte or none.
        if slots == 0 && data.len() < record {
            return Some(Table { data: &[], record, stride: record + 1 });
        }
        // Four bytes more stand behind the mark in some tables.
        let stride = [record + 1, record + 5].into_iter().find(|s| slots.checked_mul(*s) == Some(data.len()))?;
        let marked = data.chunks_exact(stride).all(|slot| slot[record] == USED || slot[record] == 0);
        marked.then_some(Table { data, record, stride })
    }

    /// The records in use, without what stands behind them.
    pub fn records(&self) -> impl Iterator<Item = &'a [u8]> + use<'a> {
        let record = self.record;
        self.data.chunks_exact(self.stride).filter(move |slot| slot[record] == USED).map(move |slot| &slot[..record])
    }
}

#[cfg(test)]
mod tests;
