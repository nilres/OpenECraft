- **Undo in the electrical pane:** every change in the pane Electrical calculations is one
  undo step: typing or dragging in a field until the end of the gesture, and each
  action (an entry of a coordination table, a safety function or subsystem, a rule
  library or customer rule set switched on or off, a customer rule set, a check or
  condition of it, an import of rule sets) with the name of the command that does the
  same. A blank typed in the device lists of a subsystem now stays while typing, and
  showing a rule set no longer clears a limit an imported rule set switched off
  ([#556](https://github.com/nilres/OpenECraft/issues/556)).
- **Undo of a value still being typed:** in a project with no undo step yet, Undo is
  now offered while a value is being typed or dragged and takes it back;
  before, it stayed greyed out and the value was kept.
