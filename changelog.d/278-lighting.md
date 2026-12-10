- **Light distributions of luminaires:** a part takes the light distribution its
  manufacturer publishes (EULUMDAT `.ldt`, IESNA LM-63 `.ies`) in the tab *Graphics*
  of the part editor and shows it as a polar diagram with its luminous flux. It is
  stored with the part in the project and on the parts server, which also takes such
  files as attachments of their own kind; the generic lamps of the catalog have one.
- **Lighting of rooms, the inputs:** a room has a use (office, corridor, living room,
  …) with the illuminance it asks for, a working plane, reflectances and a
  maintenance factor; a luminaire on the ceiling can hang below it and turn. They are
  set and listed from the command line, the MCP server and the Plugins tab
  (`list_lighting`, `list_lighting_uses`, `set_room_lighting`, `set_luminaire`,
  `set_part_photometry`, and `import_photometry` for an LDT or IES file). Once a room
  is set up, the check *Lighting: rooms and luminaires* names luminaires without a
  light distribution or outside their room.
- **Lighting of rooms, the calculation:** `calculate_lighting` gives the maintained
  illuminance on the working plane of a room – on average, at the darkest and at the
  brightest point – with its uniformity, whether the room reaches what its use asks
  for, the power per area and, if asked, the value at every point of the grid. The
  light of each luminaire is calculated point by point from its light distribution,
  walls shade it; the reflected light is one average value for the room so far.
