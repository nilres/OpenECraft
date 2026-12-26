- **Missing data is no longer a pass in the electrical calculations:** every result is now *OK*,
  *Not OK* or *Not verified*, and *Not verified* names the device and what is missing, for example
  "-Q3: not verified, breaking capacity missing". **Projects that looked clean before will show new
  errors and warnings:** nothing got worse in them, the checks passed over data that is not there. It is
  an error for functional safety and short circuit, a warning for the sizing of wires and cables. Enter
  the data at the part, or accept the message with a note. The demo and the example projects show such
  errors too: their generic parts state no making capacity and no let-through energy.
- **Safety functions:** a subsystem of category 3 or 4 without a second channel no longer counts as if it
  had one: name its devices, or tick *Identical* when they are installed twice. New subsystems start
  without a category, a DCavg and the measures against common cause failure. A function that reaches no
  performance level is reported, and a PFHd with a decimal comma (`2,5E-9`) is read. Missing data and
  requirements that are not met are errors now, not warnings.
- **Short circuit:** missing breaking and making capacity, let-through energy, busbar withstand data and
  lengths or cross-sections of cables are reported per device, and so is a protective device without a
  rated current, which was left out. The report lists them with the defaults a result rests on
  (characteristic C, 30 mA, the preset 10 kA at the supply point). `short_circuit` gives `withstands` and
  `disconnects` as `null` where they are not known, and `result`, `missing` and `assumed`.
- **Thin wires behind a large breaker:** every wire is checked with its own cross-section, a cable core
  with that of its core. Before, one cross-section stood for the whole connection, so a thin tap could
  pass depending on the order it was drawn in. *Size wires* changes only the wires that are too thin.
  Cross-sections above 120 mm² or that cannot be read are reported instead of skipped.
- **Load calculation:** the message and the report name the diversity factor the current of a protective
  device is reduced by.
