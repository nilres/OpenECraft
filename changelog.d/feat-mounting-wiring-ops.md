- **Undo in the mounting and wiring assistants:** each click that changes the project
  is one undo step. Marking an item as mounted, as a problem or as open again runs the
  command `mark_mounted`, and *Remove old marks* of the mounting assistant runs the new
  command `remove_old_mounting_marks` (also on the command line and for AI agents).
  Marking a wire as wired, as a problem or as open again is the step `set_wire_mark`,
  and *Remove old marks* of the wiring assistant the step `remove_stale_wire_marks`;
  they use the wires the editor already shows, so a click stays instant. An item or
  wire that is gone by the time the click is run is refused with a message instead of
  being marked, and the assistant goes on with the next item or wire only after the
  mark was made. `mark_wire` now also finds a wire whose ends have blanks around them
  ([#733](https://github.com/nilres/OpenECraft/issues/733)).
