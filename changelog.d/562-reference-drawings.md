- **Reference drawings:** the DXF or DWG of another trade – the architect's floor plan,
  the HVAC layout – lies faintly under a page or a building level (*Insert › Reference
  drawing…*), linked to its file and kept as an embedded copy, placed by its origin at
  the page's scale; its layers are shown, hidden and printed on their own. The editor
  notes when the file changed, *Reload* reads the new revision and keeps the placement.
  The DXF / DWG export writes a page in the coordinates of its reference drawing for the
  other trade (option `reference`, with the drawing itself: `with_reference`); the
  command line and MCP server have `add_reference_drawing`, `reload_reference_drawings`
  and the commands of the Sheets plugin (#562).
