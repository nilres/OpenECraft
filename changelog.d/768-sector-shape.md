- **Sector shape:** *Insert › Graphics › Sector* draws the pie of a circle from its
  centre, start point and end point, closed by the two radii. It can be filled, its
  grips move the start and the end, its radius and angle are typed in its properties
  (arcs take a typed radius too), and it looks the same on screen and in the PDF, SVG
  and DXF export (filled as triangles in DXF). A sector is stored as an arc: versions
  before this one show it as its arc and turn it into an arc for good when they save.
  Shapes now keep fields of newer versions when they are saved (#768).
- **Mirrored arcs:** arcs in a macro placed mirrored now run the mirrored way round;
  they were drawn on the wrong side before (#768).
