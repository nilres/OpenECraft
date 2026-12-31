# Wiring and mounting assistants

The panel layout as a checklist for the workshop, on a desktop or a tablet.

![The wiring assistant with the checklist, the current wire with its data and the wire highlighted in 3D](../images/wiring-assistant.png)

## Wiring assistant

**Wiring assistant** (in the spirit of EPLAN Smart Wiring): the *Wiring* workspace
turns the routed wires of the panel layout into a touch-friendly checklist for the
workshop – ordered by device, position, cross-section or wire number – with the
current wire highlighted in 3D, its colour, cross-section, length, stripping length
and the ferrule or terminal of each end (two wires sharing a twin ferrule one after
the other, *crimp together with the wire to …*), and the progress in wires and metres. Wires are marked as wired or as a
problem (with a note); marks are stored in the project, so wires changed in the
schematic after they were wired are flagged by the check. The web build opens the
assistant directly with `…/#wiring` (desktop: `--wiring`), which makes a tablet in
the workshop a cheap wiring station; checklist with state as CSV.

A wire can also be connected **one end after the other**: the buttons with the two
connection points mark one end, the second one makes the wire wired; until then it counts
half in the progress. *Lock* keeps a wire from being wired for now, with the reason in the
note; a locked wire is passed over and only *Reset* opens it again. The filter *Changed*
shows the wires changed since they were wired and those no longer in the project. The
command is `mark_wire` with the state `from`, `to` or `locked`.

**Check:** the tab *Check* walks the wired wires: *Correct* or *Wrong* (with what is to be
corrected in the note), filtered by *To be checked*, *Checked* and *Correction required*. Who
checked a wire and when is kept with it. A wrong wire is to do again in *Wiring* and a finding
of the project check; wired once more, or changed in the schematic, it is to be checked again.
Programs and AI agents may check too, always under their own name (`check_wire`), unless
*Check settings › Programs and AI agents* leaves it to a person.

## Mounting assistant

**Mounting assistant** (in the spirit of EPLAN Smart Mounting): the *Mounting* switch
of the *Wiring* workspace lists the items of the panel layout in mounting order –
cutouts, rails, ducts and busbars, devices, accessories, then door and walls – with
the current item highlighted in 3D, its place, size and part, and the progress.
Items are marked as mounted or as a problem (with a note); items moved or given
another part after they were mounted are flagged by the check. Commands
`mounting_list`, `mark_mounted` and `remove_old_mounting_marks`; checklist with state as CSV.

A wire or item clicked in the 2D or 3D view is scrolled into view in its checklist;
Settings › Appearance › *Scroll to the selected wire or component* turns this off.

## The 3D view of the assistants

The view turns to every wire or item that becomes the current one; *Hold the view* keeps its angle,
zoom and place instead, and *Fit* frames the current one again. The equipment is solid, see-through or
hidden: the current item, or the devices at both ends of the current wire, always stay solid. The
current wire is drawn in the colour of the selection along its whole way, whatever its own colour is.

## Find by a scanned code

Both assistants have a field for a **scanned or typed code**. A barcode or QR scanner that works as
a keyboard types the code and sends Enter, and the field is ready for the next one. In the wiring
assistant a code is the ID of a wire in the lists for wire machines, a wire number, a connection
point (`-K1:A1`) or a device (`-K1`); in the mounting assistant a device tag or a part number. A tag
is also found without its structure. Of several matches the first that still needs work comes first,
and Enter or the same code again goes on with the next one. The command is `find_by_code`.
