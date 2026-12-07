- **EPLAN project export import (.epj):** *File › Import › Import project of another program…*
  (in the editor also *File › Open*) and `import_project` read a project export of EPLAN as a
  project of its own: its schematic pages in order, each on the sheet of its form and scale,
  with the devices drawn with the symbols the export defines, the drawn lines, circles and
  texts, and the automatic wires. Devices are tagged by their designation, with the `=` and
  `+` texts of the structure box they lie in. The page structure is not imported, as the
  export does not link its numbers to the structure texts: the same tag under the same page
  structure is one device (its first function the main function, the others auxiliary), a
  tag reused under another structure is left untagged and counted.
  One broken page does not stop the import; what is left out is named (#403).
