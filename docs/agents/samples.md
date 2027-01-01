# Demo and example projects

- **Demo and example projects:** `crates/openecraft-core/src/sample.rs` (demo) and the
  example projects of `sample::EXAMPLES` (`sample/<example>.rs`, simplest first) are
  checked by `sample/tests.rs` (no check errors, no warnings but the known gaps below). Keep them consistent when
  changing symbols, parts or checks. A new example gets the next level, an entry in
  `EXAMPLES` (title and description in the catalogs), a test of the features it shows
  and a row in the README table.
- **Known gaps:** what a check cannot verify in the samples for want of data is listed by name in
  `the_demo_and_the_examples_lack_only_data_their_parts_do_not_state`
  (`openecraft-analysis/tests/it/sample.rs`; the kinds of message are in `testkit::known_gap`). The invented
  parts `GEN.*` get plausible example values (`example_energy` in the catalog) and say so in their note. A real
  manufacturer's part gets a value from its data sheet only, else it stays a gap.
  The CI job `skill` (`skill/scripts/validate-examples.sh`) takes no gap: an example with one fails there, and
  `examples_are_listed_and_opened` (`cli/src/tools/project/tests.rs`) holds how many each still has.
