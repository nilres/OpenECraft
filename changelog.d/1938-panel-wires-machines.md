- **Cabinet wires for wire machines (roadmap F26.9, #1938):** the processing list and the files for Komax, Schleuniger
  and Rittal Wire Terminal take the single wires of the panel layout too, of all cabinets or one, with their routed
  length, stripping lengths and ferrules (`--source panel`, `--enclosure +CAB1`; `all` for harnesses and cabinets). A
  project without harnesses exports its cabinet wires instead of an error.
