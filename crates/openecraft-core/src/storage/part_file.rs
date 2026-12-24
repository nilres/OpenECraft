//! The file of a part: `<prefix>/<rest>.json` below the folder of the parts, one file per
//! part number. The mapping lives in [`openecraft_parts::part_file`]: a `/` in the number
//! stays in the number and is written `%2F` in the file name.

pub use openecraft_parts::part_file::{stem, MAX_PREFIX, MAX_REST, NO_PREFIX};
