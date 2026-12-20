- **Siemens ET 200SP and S7-1500 macros:** the L+, M and SH connection points that these
  EPLAN macros draw with symbols of the IEC library become pins at their insertion
  point, and the main function of a PLC box (SPECIAL 14), which has no connection point,
  is no longer reported as a missing connection. A PLC box drawn with its channel points
  (the I/O modules of ET 200SP) becomes a PLC module with its input and output channels,
  shown in the PLC navigator.
- **Festo servo drive macros:** the two-sided plug contacts of the IEC library (sockets
  and pins designated `2:1` and `2:1i`) become a pin for their outer side instead of
  missing connections of the import. A plug designation that a macro places at every
  connection point of the plug is shown once, at its first point, and the designations of
  the points sit on the side the macro gives them, so they no longer overlap.
- **Festo valve macros:** angles of the macros (SPECIAL 70) connect without an EPLAN
  symbol library, the two-sided connection points 393 get both of their pins, and a
  sensor drawn as a black box with open connection points is no longer reported as a
  missing connection. The coil of the IEC library still needs its definition.
- **SINAMICS G120C macros:** a connection point that the macro designates with a dot
  is named by its plug (`X21`) instead of `X21..`. The descriptions of the terminals
  (`+24V IN`, `DI 0`) are written where and as turned as the macro places them,
  vertically below the terminals, instead of horizontally on top of each other.
- EPLAN symbol definitions are also read from the export of a single symbol library
  (`.esl`, Master data › Symbols › Export), and the T-node SPECIAL 66 (up, down, right)
  becomes a T-junction like the other T-nodes.
