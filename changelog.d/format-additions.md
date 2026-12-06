- **Address functions in formats:** `address_byte`, `address_bit`, `address_add`, `address_byte_add`,
  `address_word_add` and `address_next_even_byte` step PLC addresses written `byte.bit`, also after their
  operand (`I0.6`, `%IX1.7`), for example `address_add("I0.6", 3)` gives `I1.1`; with a start bit and a bit width
  per byte the unused bits are skipped.
- **error() in formats:** `error("text")` ends a format with an error value; the property shows `#ERR` with the
  text as its tooltip (and as `error` in `get_properties`), and `on_error` catches it.
- **Freeze to a value:** the command `freeze_property` (command line, MCP and the Plugins tab) and a freeze button in
  the property panel turn the value a format computes into the object's own value in one undo step, where the
  property allows a value of its own at an object and no value already wins over the format; resetting the value
  lets the format apply again.
