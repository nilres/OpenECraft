- **Grid size per page:** a schematic, overview or graphics page can keep a grid size of its
  own (1, 2, 4, 8 or 16 mm), as in EPLAN: *Grid size* › *Keep on this page* or the *Grid* row
  of the page properties stores it, the editor snaps to it on that page and goes back to your
  grid size on the others, and page templates keep it. On such a page the *Grid size* menu
  changes the page's size: an edit that *Undo* takes back and that a released page refuses. Command: `set_page --grid` (0 takes it
  away); `list_pages` shows it. Projects saved before have no grid size on their pages
  ([#740](https://github.com/nilres/OpenECraft/issues/740)).
