- **List properties:** one property definition can count something, such as the I/O points of a PLC card, the
  connection points of a device or their targets, and gives each entry its own texts (`user.io[2].address`). Its
  format says what is counted (`each point in connection_points`, up to four steps inside each other) and what each
  part of an entry shows; a `key` names the entries, so that a text stays with connection point 14. The property
  grid shows a list in one line that opens to its entries, *Place all* puts its texts at a symbol in rows, and the
  new command `place_list_property` does the same.
- **PLC modules with all channels on one symbol:** the formats read their channels with `channels`
  (`channels[address <> ""]`), with `name`, `number`, `kind`, `address`, `symbol`, `comment` and `data_type`.
- **Several targets of a connection point** come in the order they are read on the page, from left to right and then
  from top to bottom, instead of the order they were drawn in.
