- **Missing data is no longer a pass in the electrical calculations:** the results of short circuit, of the
  sizing of wires and cables, of the overload protection of motors and of functional safety are now *OK*,
  *Not OK* or *Not verified*, and *Not verified* names the device and what is missing, for example
  "-Q3: not verified, breaking capacity missing". The load calculation, the budget of the power supplies and
  the assembly ratings do not have it yet. **Projects that looked clean before will show new
  errors and warnings:** nothing got worse in them, the checks passed over data that is not there. It is
  an error for functional safety and short circuit, a warning for the sizing of wires and cables. Enter
  the data at the part, or accept the message with a note. The demo and the example projects show such
  messages too, where the part of a real manufacturer states no value; the short-circuit data of their
  invented parts (`GEN.*`) are examples and say so in the note of the part.
- **Safety functions:** a subsystem of category 3 or 4 without a second channel no longer counts as if it
  had one: name its devices, or tick *Identical* when they are installed twice. New subsystems start
  without a category, a DCavg and the measures against common cause failure. A function that reaches no
  performance level is reported, and a PFHd with a decimal comma (`2,5E-9`) is read. Missing data and
  requirements that are not met are errors now, not warnings.
- **Category 3 designs that showed PL e may now show PL d:** with a medium DCavg and a high MTTFd the simplified
  procedure gives d. Where a PFHd calculated in detail (annex K, SISTEMA) shows e, enter it at the parts.
- **Short circuit:** missing breaking capacity, let-through energy, busbar withstand data and
  lengths or cross-sections of cables are reported per device, and so is a protective device without a
  rated current, which was left out. The report lists them with the defaults a result rests on
  (characteristic C, 30 mA, a making capacity derived from the breaking capacity, the preset data of the
  supply). In a TT system the earth resistance RA (*Supply*) is checked against the residual current device.
  `short_circuit` gives `withstands` and
  `disconnects` as `null` where they are not known, and `result`, `missing` and `assumed`.
- **Thin wires behind a large breaker:** every wire is checked with its own cross-section, a cable core
  with that of its core. Before, one cross-section stood for the whole connection, so a thin tap could
  pass depending on the order it was drawn in. *Size wires* changes only the wires that are too thin.
  Cross-sections above 120 mm² or that cannot be read are reported instead of skipped.
- **Cables in series:** the cables behind a protective device add up up to the end of the circuit, and every
  cable, not only the longest, has to withstand the energy let through at its start. Currents at the end of
  a circuit with several cables in a row are lower than before. Cables whose order the drawing does not
  tell (in parallel, in a ring) are not verified.
- **Motor circuits:** behind an overload relay its setting counts, and the wires in front of it may be sized for
  the setting where they withstand the energy the breaker lets through. A relay or motor protection switch
  that can only be set far above the current of its motor is an error.
- **Conductors in parallel** between the same connection points count together where they are alike, otherwise
  they are not verified. A cable to a load without a rated current is reported.
- **Load calculation:** the message and the report name the diversity factor the current of a protective
  device is reduced by.
- **A current entered at an adjustable protective device** is limited to the setting range of its part, with a
  warning. Where the part states only one current that may be the top of a setting range, a lower value is
  *Not verified*: enter the setting range at the part.
- **What the checks could not follow is named:** a protective device beside the load of a cable, a motor
  without a designation, one behind a soft starter or a frequency converter, and an overload relay without a
  motor. A relay whose range ends below the current of its motor is a warning.
- **Example values:** a short circuit or safety result that rests on an invented part (`GEN.*`) names it.
- **Several loads on one cable are added:** until now a cable was checked with the largest load alone, so two
  heaters of 10 A passed as 10 A. The loads count per conductor, taken as running together, also behind
  terminals, further cables and contacts; an information names them. Socket outlets count once. Cables that
  looked fine before may show errors now. A device behind a cable that cannot be judged is named as *Not
  verified* instead of being left out. A heater on three phases counts with the current of three phases.
- **What a PLC card or another device feeds is added:** a cable to a card of 50 mA with eight valves of 2 A on its
  outputs now counts 16 A; before, only the 50 mA. Where the card has a second supply over another cable it is *Not
  verified*. Behind a soft starter the current of the motor
  counts, its own rating is only a limit.
- **The voltage of a load** is what lies between its own connection points: phase and neutral, two phases, plus and
  minus, the secondary of a transformer. With the voltage its data state the lower one counts. A load with only a
  power that is connected to more than its rated voltage is *Not verified* and the message names both; so is one whose
  voltage nothing tells. The voltage field of a contactor may be that of its contacts and is not taken for its coil.
- **No cable without a word:** where no current flows, the cable report says why (*Protective conductor only*,
  *Signals only*, *Nothing connected*). A cable with return conductors only is *Not verified*.
- **The poles of two-pole switches** are followed apart: their loads are no longer added on one conductor. The output
  of a power supply counts as a feed without a potential symbol.
- **Protective devices with the designations `1/L1` / `2/T1` or `L1` / `T1`**, as many real parts have them, are
  checked now. Before, the wires and the short circuit behind them were not looked at, without a message. One
  whose designations tell no line side is *Not verified*.
- **Star-delta starters:** an overload relay in the windings is compared with the motor current divided by
  1.73; before, one set 1.73 times too high passed there.
- **Devices fed at their even connection points** (2, 4, 6) are followed in every calculation, the loads of
  cables included.
